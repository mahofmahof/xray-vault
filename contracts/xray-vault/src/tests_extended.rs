use super::*;
use soroban_sdk::testutils::Address as _;

struct Fixture {
    env: Env,
    id: Address,
    owner: Address,
    other: Address,
    auditor: Address,
    sac: Address,
    g: BytesN<64>,
    h: BytesN<64>,
}

impl Fixture {
    fn new(initialized: bool) -> Self {
        let env = Env::new_with_config(soroban_sdk::testutils::EnvTestConfig {
            capture_snapshot_at_drop: false,
        });
        env.mock_all_auths(); // Exercise contract guards, not transaction signature validation.
        let owner = Address::generate(&env);
        let other = Address::generate(&env);
        let auditor = Address::generate(&env);
        let sac = env
            .register_stellar_asset_contract_v2(owner.clone())
            .address();
        token::StellarAssetClient::new(&env, &sac).mint(&owner, &100);
        let id = env.register(XRayVault, ());
        let mut point = [0; 64];
        point[31] = 1;
        point[63] = 2;
        let g = BytesN::from_array(&env, &point);
        // Deterministic fixture only; not a production generator setup.
        let h = env
            .crypto()
            .bn254()
            .g1_mul(
                &Bn254G1Affine::from_bytes(g.clone()),
                &Bn254Fr::from_u256(U256::from_u32(&env, 7)),
            )
            .to_bytes();
        let f = Self {
            env,
            id,
            owner,
            other,
            auditor,
            sac,
            g,
            h,
        };
        if initialized {
            f.client().initialize(&f.owner, &f.sac, &f.g, &f.h);
        }
        f
    }

    fn client(&self) -> XRayVaultClient<'_> {
        XRayVaultClient::new(&self.env, &self.id)
    }
    fn u(&self, v: u32) -> U256 {
        U256::from_u32(&self.env, v)
    }
    fn deposit(&self) -> u64 {
        self.client()
            .deposit_shielded(&self.owner, &10, &self.u(20), &self.u(42))
    }
    fn commit(&self, a: u32, r: u32) -> BytesN<64> {
        XRayVault::pedersen_commit(
            &self.env,
            &self.client().get_config(),
            &self.u(a),
            &self.u(r),
        )
    }
    fn split(&self, id: u64, nf: u32) -> (u64, u64) {
        self.client().confidential_agent_spend(
            &self.owner,
            &id,
            &self.commit(3, 8),
            &self.commit(7, 12),
            &self.u(nf),
            &self.other,
            &self.u(11),
        )
    }
    fn used(&self, nf: u32) -> bool {
        self.env.as_contract(&self.id, || {
            self.env
                .storage()
                .persistent()
                .has(&DataKey::Nullifier(self.u(nf)))
        })
    }
    fn bad_point(&self) -> BytesN<64> {
        let mut point = [0; 64];
        point[31] = 1;
        point[63] = 3;
        BytesN::from_array(&self.env, &point)
    }
    fn counters(&self) -> (u64, u64) {
        let cfg = self.client().get_config();
        (cfg.note_count, cfg.total_shielded_ops)
    }
}

#[test]
fn double_initialize_preserves_config() {
    let f = Fixture::new(true);
    let c = f.client();
    let before = c.get_config();
    assert_eq!(
        c.try_initialize(&f.other, &f.sac, &f.g, &f.h),
        Err(Ok(VaultError::AlreadyInitialized))
    );
    assert_eq!(c.get_config(), before);
}

#[test]
fn uninitialized_paths_follow_guard_order() {
    let f = Fixture::new(false);
    let c = f.client();
    assert_eq!(c.try_get_config(), Err(Ok(VaultError::NotInitialized)));
    assert_eq!(
        c.try_deposit_shielded(&f.owner, &10, &f.u(20), &f.u(42)),
        Err(Ok(VaultError::NotInitialized))
    );
    assert_eq!(
        c.try_withdraw_unshielded(&f.owner, &1, &10, &f.u(20), &f.other),
        Err(Ok(VaultError::NoteNotFound))
    );
    assert_eq!(
        c.try_grant_auditor_view(&f.owner, &1, &f.auditor),
        Err(Ok(VaultError::NoteNotFound))
    );
    assert_eq!(
        c.try_confidential_agent_spend(&f.owner, &1, &f.g, &f.h, &f.u(1), &f.other, &f.u(11)),
        Err(Ok(VaultError::NoteNotFound))
    );
}

#[test]
fn zero_and_negative_amounts_rejected() {
    let f = Fixture::new(true);
    let id = f.deposit();
    let c = f.client();
    for amount in [0, -1] {
        assert_eq!(
            c.try_deposit_shielded(&f.owner, &amount, &f.u(20), &f.u(42)),
            Err(Ok(VaultError::InvalidAmount))
        );
        assert_eq!(
            c.try_withdraw_unshielded(&f.owner, &id, &amount, &f.u(20), &f.other),
            Err(Ok(VaultError::InvalidAmount))
        );
    }
    assert_eq!(f.counters(), (1, 1));
    assert!(!c.get_note(&id).spent);
}

#[test]
fn off_curve_generators_rejected() {
    let f = Fixture::new(false);
    let c = f.client();
    let bad = f.bad_point();
    for (g, h) in [(&bad, &f.h), (&f.g, &bad)] {
        assert_eq!(
            c.try_initialize(&f.owner, &f.sac, g, h),
            Err(Ok(VaultError::PointNotOnCurve))
        );
        assert_eq!(c.try_get_config(), Err(Ok(VaultError::NotInitialized)));
    }
}

#[test]
fn off_curve_spend_output_is_atomic() {
    let f = Fixture::new(true);
    let c = f.client();
    let id = f.deposit();
    let bad = f.bad_point();
    let before = c.get_note(&id);
    for (p, q) in [(&bad, &f.g), (&f.g, &bad)] {
        assert_eq!(
            c.try_confidential_agent_spend(&f.owner, &id, p, q, &f.u(1), &f.other, &f.u(11)),
            Err(Ok(VaultError::PointNotOnCurve))
        );
    }
    assert_eq!(c.get_note(&id), before);
    assert!(!f.used(1));
}

#[test]
fn missing_note_lookup_and_spend_rejected() {
    let f = Fixture::new(true);
    let c = f.client();
    assert_eq!(c.try_get_note(&404), Err(Ok(VaultError::NoteNotFound)));
    assert_eq!(
        c.try_confidential_agent_spend(&f.owner, &404, &f.g, &f.h, &f.u(1), &f.other, &f.u(11)),
        Err(Ok(VaultError::NoteNotFound))
    );
    assert!(!f.used(1));
}

#[test]
fn spent_note_rejected_with_fresh_nullifier() {
    let f = Fixture::new(true);
    let id = f.deposit();
    f.split(id, 1);
    let c = f.client();
    let before = c.get_note(&id);
    assert!(before.spent);
    assert_eq!(
        c.try_confidential_agent_spend(&f.owner, &id, &f.g, &f.h, &f.u(2), &f.other, &f.u(11)),
        Err(Ok(VaultError::NoteAlreadySpent))
    );
    assert_eq!(
        c.try_withdraw_unshielded(&f.owner, &id, &10, &f.u(20), &f.other),
        Err(Ok(VaultError::NoteAlreadySpent))
    );
    assert_eq!(c.get_note(&id), before);
    assert!(!f.used(2));
}

#[test]
fn nullifier_replay_across_notes_is_atomic() {
    let f = Fixture::new(true);
    let (id, second) = (f.deposit(), f.deposit());
    f.split(id, 1);
    let c = f.client();
    let before = c.get_note(&second);
    assert!(f.used(1));
    assert_eq!(
        c.try_confidential_agent_spend(
            &f.owner,
            &second,
            &f.commit(3, 8),
            &f.commit(7, 12),
            &f.u(1),
            &f.other,
            &f.u(11)
        ),
        Err(Ok(VaultError::NullifierAlreadyUsed))
    );
    assert_eq!(c.get_note(&second), before);
    assert_eq!(f.counters(), (4, 3));
}

#[test]
fn non_owner_denied_spend_withdraw_and_audit_grant() {
    let f = Fixture::new(true);
    let c = f.client();
    let id = f.deposit();
    let before = c.get_note(&id);
    assert_eq!(
        c.try_confidential_agent_spend(&f.other, &id, &f.g, &f.h, &f.u(1), &f.owner, &f.u(11)),
        Err(Ok(VaultError::NotNoteOwner))
    );
    assert_eq!(
        c.try_withdraw_unshielded(&f.other, &id, &10, &f.u(20), &f.other),
        Err(Ok(VaultError::NotNoteOwner))
    );
    assert_eq!(
        c.try_grant_auditor_view(&f.other, &id, &f.auditor),
        Err(Ok(VaultError::NotNoteOwner))
    );
    assert_eq!(c.get_note(&id), before);
    assert!(!f.used(1));
}

#[test]
fn incorrect_opening_rejected() {
    let f = Fixture::new(true);
    let c = f.client();
    let id = f.deposit();
    for (amount, blinding) in [(9, 20), (10, 19)] {
        assert_eq!(
            c.try_withdraw_unshielded(&f.owner, &id, &amount, &f.u(blinding), &f.other),
            Err(Ok(VaultError::CommitmentMismatch))
        );
    }
    assert_eq!(token::Client::new(&f.env, &f.sac).balance(&f.id), 10);
    assert!(!c.get_note(&id).spent);
    assert_eq!(f.counters(), (1, 1));
}

#[test]
fn unbalanced_split_rejected_without_consuming_note_or_nullifier() {
    let f = Fixture::new(true);
    let c = f.client();
    let id = f.deposit();
    let before = c.get_note(&id);
    assert_eq!(
        c.try_confidential_agent_spend(
            &f.owner,
            &id,
            &f.commit(4, 8),
            &f.commit(7, 12),
            &f.u(1),
            &f.other,
            &f.u(11)
        ),
        Err(Ok(VaultError::BalanceConservationFailed))
    );
    assert_eq!(c.get_note(&id), before);
    assert!(!f.used(1));
    assert_eq!(f.counters(), (1, 1));
    f.split(id, 1);
}

#[test]
fn auditor_grant_changes_only_metadata_even_after_spend() {
    let f = Fixture::new(true);
    let c = f.client();
    let id = f.deposit();
    let mut expected = c.get_note(&id);
    assert_eq!(expected.auditor, None);
    c.grant_auditor_view(&f.owner, &id, &f.auditor);
    expected.auditor = Some(f.auditor.clone());
    assert_eq!(c.get_note(&id), expected);
    let (spend, change) = f.split(id, 1);
    for child in [spend, change] {
        assert_eq!(c.get_note(&child).auditor, expected.auditor);
    }
    expected.spent = true;
    expected.auditor = Some(f.other.clone());
    c.grant_auditor_view(&f.owner, &id, &f.other);
    assert_eq!(c.get_note(&id), expected);
    assert_eq!(f.counters(), (3, 2));
}

#[test]
fn sequential_splits_and_redemption_conserve_token_balances() {
    let f = Fixture::new(true);
    let c = f.client();
    let (pay, change) = f.split(f.deposit(), 1);
    let (pay2, change2) = c.confidential_agent_spend(
        &f.owner,
        &change,
        &f.commit(2, 5),
        &f.commit(5, 7),
        &f.u(2),
        &f.other,
        &f.u(12),
    );
    assert_eq!((pay, change, pay2, change2), (2, 3, 4, 5));
    assert!(c.get_note(&change).spent);
    assert!(f.used(1) && f.used(2));
    for (id, amount, blinding, owner) in [
        (pay, 3, 8, &f.other),
        (pay2, 2, 5, &f.other),
        (change2, 5, 7, &f.owner),
    ] {
        c.withdraw_unshielded(owner, &id, &amount, &f.u(blinding), owner);
        assert!(c.get_note(&id).spent);
    }
    let token = token::Client::new(&f.env, &f.sac);
    assert_eq!(
        (
            token.balance(&f.owner),
            token.balance(&f.other),
            token.balance(&f.id)
        ),
        (95, 5, 0)
    );
    assert_eq!(f.counters(), (5, 6));
}

#[test]
fn deposit_counters_increment_once_per_note() {
    let f = Fixture::new(true);
    assert_eq!(f.counters(), (0, 0));
    for id in 1..=3 {
        assert_eq!(f.deposit(), id);
        assert_eq!(f.client().get_note(&id).id, id);
        assert_eq!(f.counters(), (id, id));
    }
}

#[test]
fn pairing_host_accepts_identity_product() {
    let f = Fixture::new(false);
    // One identity pair exercises point conversion and the native pairing host function.
    assert!(f.client().verify_zk_pairing(
        &vec![&f.env, f.g.clone()],
        &vec![&f.env, BytesN::from_array(&f.env, &[0; 128])]
    ));
}
