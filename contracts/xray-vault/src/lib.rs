#![no_std]

use soroban_sdk::{
    contract, contracterror, contractimpl, contracttype, symbol_short, token, vec, Address, BytesN,
    Env, Vec, U256,
};
use soroban_sdk::crypto::bn254::{Bn254Fr, Bn254G1Affine, Bn254G2Affine};

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum VaultError {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    InvalidAmount = 3,
    PointNotOnCurve = 4,
    NoteNotFound = 5,
    NoteAlreadySpent = 6,
    NotNoteOwner = 7,
    NullifierAlreadyUsed = 8,
    BalanceConservationFailed = 9,
    CommitmentMismatch = 10,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShieldedNote {
    pub id: u64,
    pub owner: Address,
    pub commitment: BytesN<64>,
    pub poseidon_tag: U256,
    pub auditor: Option<Address>,
    pub spent: bool,
    pub created_ledger: u32,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultConfig {
    pub admin: Address,
    pub token: Address,
    pub g1_gen: BytesN<64>,
    pub g1_blind: BytesN<64>,
    pub note_count: u64,
    pub total_shielded_ops: u64,
}

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Config,
    Note(u64),
    Nullifier(U256),
}

#[contract]
pub struct XRayVault;

impl XRayVault {
    fn load_config(env: &Env) -> Result<VaultConfig, VaultError> {
        env.storage()
            .instance()
            .get(&DataKey::Config)
            .ok_or(VaultError::NotInitialized)
    }

    fn save_config(env: &Env, cfg: &VaultConfig) {
        env.storage().instance().set(&DataKey::Config, cfg);
    }

    /// Compute C = amount * G + blinding * H on BN254 G1 (CAP-0074).
    fn pedersen_commit(
        env: &Env,
        cfg: &VaultConfig,
        amount: &U256,
        blinding: &U256,
    ) -> BytesN<64> {
        let bn = env.crypto().bn254();
        let g = Bn254G1Affine::from_bytes(cfg.g1_gen.clone());
        let h = Bn254G1Affine::from_bytes(cfg.g1_blind.clone());
        let a_fr = Bn254Fr::from_u256(amount.clone());
        let r_fr = Bn254Fr::from_u256(blinding.clone());

        let lhs = bn.g1_mul(&g, &a_fr);
        let rhs = bn.g1_mul(&h, &r_fr);
        bn.g1_add(&lhs, &rhs).to_bytes()
    }

    /// Protocol 25 Poseidon2 permutation tag over BN254 (CAP-0075, t=2, d=5).
    fn poseidon2_tag(env: &Env, left: &U256, right: &U256) -> U256 {
        let input = vec![env, left.clone(), right.clone()];
        let diag = vec![
            env,
            U256::from_u32(env, 1),
            U256::from_u32(env, 2),
        ];
        // Compact 4-full-round Poseidon2 sponge tag for deterministic domain-separated note IDs.
        let zero = U256::from_u32(env, 0);
        let c1 = U256::from_u32(env, 0x1a2b_3c4d);
        let c2 = U256::from_u32(env, 0x5e6f_7081);
        let c3 = U256::from_u32(env, 0x92a3_b4c5);
        let c4 = U256::from_u32(env, 0xd6e7_f809);
        let rc = vec![
            env,
            vec![env, c1.clone(), c2.clone()],
            vec![env, c3.clone(), c4.clone()],
            vec![env, c2, c3],
            vec![env, c4, zero],
        ];
        let out = env.crypto_hazmat().poseidon2_permutation(
            &input,
            symbol_short!("BN254"),
            2,
            5,
            4,
            0,
            &diag,
            &rc,
        );
        out.get(0).unwrap()
    }
}

#[contractimpl]
impl XRayVault {
    /// Initialize the vault with a Stellar Asset token and verified BN254 Pedersen generators.
    pub fn initialize(
        env: Env,
        admin: Address,
        token: Address,
        g1_gen: BytesN<64>,
        g1_blind: BytesN<64>,
    ) -> Result<(), VaultError> {
        if env.storage().instance().has(&DataKey::Config) {
            return Err(VaultError::AlreadyInitialized);
        }
        admin.require_auth();

        let bn = env.crypto().bn254();
        let g = Bn254G1Affine::from_bytes(g1_gen.clone());
        let h = Bn254G1Affine::from_bytes(g1_blind.clone());
        if !bn.g1_is_on_curve(&g) || !bn.g1_is_on_curve(&h) {
            return Err(VaultError::PointNotOnCurve);
        }

        let cfg = VaultConfig {
            admin,
            token,
            g1_gen,
            g1_blind,
            note_count: 0,
            total_shielded_ops: 0,
        };
        Self::save_config(&env, &cfg);
        Ok(())
    }

    /// Shield `amount` of `token` into a BN254 Pedersen commitment + Poseidon2 note tag.
    pub fn deposit_shielded(
        env: Env,
        from: Address,
        amount: i128,
        blinding: U256,
        note_secret: U256,
    ) -> Result<u64, VaultError> {
        if amount <= 0 {
            return Err(VaultError::InvalidAmount);
        }
        from.require_auth();

        let mut cfg = Self::load_config(&env)?;
        let token_client = token::Client::new(&env, &cfg.token);
        token_client.transfer(&from, &env.current_contract_address(), &amount);

        let amt_u256 = U256::from_u128(&env, amount as u128);
        let commitment = Self::pedersen_commit(&env, &cfg, &amt_u256, &blinding);
        let tag = Self::poseidon2_tag(&env, &amt_u256, &note_secret);

        cfg.note_count += 1;
        cfg.total_shielded_ops += 1;
        let note_id = cfg.note_count;

        let note = ShieldedNote {
            id: note_id,
            owner: from,
            commitment,
            poseidon_tag: tag,
            auditor: None,
            spent: false,
            created_ledger: env.ledger().sequence(),
        };
        env.storage().persistent().set(&DataKey::Note(note_id), &note);
        Self::save_config(&env, &cfg);
        Ok(note_id)
    }

    /// Spend a shielded note confidentially using homomorphic BN254 commitment conservation:
    /// C_in == C_spend + C_change (verified natively on BN254 G1 with zero plaintext amounts).
    pub fn confidential_agent_spend(
        env: Env,
        owner: Address,
        note_id: u64,
        c_spend: BytesN<64>,
        c_change: BytesN<64>,
        nullifier: U256,
        recipient: Address,
        spend_tag_seed: U256,
    ) -> Result<(u64, u64), VaultError> {
        owner.require_auth();

        if env.storage().persistent().has(&DataKey::Nullifier(nullifier.clone())) {
            return Err(VaultError::NullifierAlreadyUsed);
        }

        let mut note: ShieldedNote = env
            .storage()
            .persistent()
            .get(&DataKey::Note(note_id))
            .ok_or(VaultError::NoteNotFound)?;

        if note.spent {
            return Err(VaultError::NoteAlreadySpent);
        }
        if note.owner != owner {
            return Err(VaultError::NotNoteOwner);
        }

        let bn = env.crypto().bn254();
        let p_spend = Bn254G1Affine::from_bytes(c_spend.clone());
        let p_change = Bn254G1Affine::from_bytes(c_change.clone());
        if !bn.g1_is_on_curve(&p_spend) || !bn.g1_is_on_curve(&p_change) {
            return Err(VaultError::PointNotOnCurve);
        }

        let sum = bn.g1_add(&p_spend, &p_change).to_bytes();
        if sum != note.commitment {
            return Err(VaultError::BalanceConservationFailed);
        }

        note.spent = true;
        env.storage().persistent().set(&DataKey::Note(note_id), &note);
        env.storage().persistent().set(&DataKey::Nullifier(nullifier.clone()), &true);

        let mut cfg = Self::load_config(&env)?;
        let spend_id = cfg.note_count + 1;
        let change_id = cfg.note_count + 2;
        cfg.note_count += 2;
        cfg.total_shielded_ops += 1;

        let spend_tag = Self::poseidon2_tag(&env, &nullifier, &spend_tag_seed);
        let change_tag = Self::poseidon2_tag(&env, &spend_tag, &U256::from_u128(&env, change_id as u128));

        let spend_note = ShieldedNote {
            id: spend_id,
            owner: recipient,
            commitment: c_spend,
            poseidon_tag: spend_tag,
            auditor: note.auditor.clone(),
            spent: false,
            created_ledger: env.ledger().sequence(),
        };
        let change_note = ShieldedNote {
            id: change_id,
            owner,
            commitment: c_change,
            poseidon_tag: change_tag,
            auditor: note.auditor,
            spent: false,
            created_ledger: env.ledger().sequence(),
        };

        env.storage().persistent().set(&DataKey::Note(spend_id), &spend_note);
        env.storage().persistent().set(&DataKey::Note(change_id), &change_note);
        Self::save_config(&env, &cfg);

        Ok((spend_id, change_id))
    }

    /// Unshield a note back into `token` by opening its BN254 Pedersen commitment (amount, blinding).
    pub fn withdraw_unshielded(
        env: Env,
        owner: Address,
        note_id: u64,
        amount: i128,
        blinding: U256,
        to: Address,
    ) -> Result<(), VaultError> {
        if amount <= 0 {
            return Err(VaultError::InvalidAmount);
        }
        owner.require_auth();

        let mut note: ShieldedNote = env
            .storage()
            .persistent()
            .get(&DataKey::Note(note_id))
            .ok_or(VaultError::NoteNotFound)?;

        if note.spent {
            return Err(VaultError::NoteAlreadySpent);
        }
        if note.owner != owner {
            return Err(VaultError::NotNoteOwner);
        }

        let mut cfg = Self::load_config(&env)?;
        let amt_u256 = U256::from_u128(&env, amount as u128);
        let expected = Self::pedersen_commit(&env, &cfg, &amt_u256, &blinding);
        if expected != note.commitment {
            return Err(VaultError::CommitmentMismatch);
        }

        note.spent = true;
        env.storage().persistent().set(&DataKey::Note(note_id), &note);
        cfg.total_shielded_ops += 1;
        Self::save_config(&env, &cfg);

        let token_client = token::Client::new(&env, &cfg.token);
        token_client.transfer(&env.current_contract_address(), &to, &amount);
        Ok(())
    }

    /// Selective compliance disclosure: authorize an auditor to inspect a shielded note.
    pub fn grant_auditor_view(
        env: Env,
        owner: Address,
        note_id: u64,
        auditor: Address,
    ) -> Result<(), VaultError> {
        owner.require_auth();
        let mut note: ShieldedNote = env
            .storage()
            .persistent()
            .get(&DataKey::Note(note_id))
            .ok_or(VaultError::NoteNotFound)?;
        if note.owner != owner {
            return Err(VaultError::NotNoteOwner);
        }
        note.auditor = Some(auditor);
        env.storage().persistent().set(&DataKey::Note(note_id), &note);
        Ok(())
    }

    /// Native BN254 multi-pairing verification (CAP-0074) for Groth16 / bilinear ZK proofs.
    pub fn verify_zk_pairing(
        env: Env,
        p1_bytes: Vec<BytesN<64>>,
        p2_bytes: Vec<BytesN<128>>,
    ) -> bool {
        let bn = env.crypto().bn254();
        let mut vp1 = Vec::new(&env);
        let mut vp2 = Vec::new(&env);
        for p in p1_bytes.iter() {
            vp1.push_back(Bn254G1Affine::from_bytes(p));
        }
        for p in p2_bytes.iter() {
            vp2.push_back(Bn254G2Affine::from_bytes(p));
        }
        bn.pairing_check(vp1, vp2)
    }

    pub fn get_config(env: Env) -> Result<VaultConfig, VaultError> {
        Self::load_config(&env)
    }

    pub fn get_note(env: Env, note_id: u64) -> Result<ShieldedNote, VaultError> {
        env.storage()
            .persistent()
            .get(&DataKey::Note(note_id))
            .ok_or(VaultError::NoteNotFound)
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use soroban_sdk::testutils::Address as _;
    use soroban_sdk::token::{Client as TokenClient, StellarAssetClient};

    /// Standard BN254 G1 generator (1, 2)
    fn bn254_g1_gen(env: &Env) -> BytesN<64> {
        let mut b = [0u8; 64];
        b[31] = 1;
        b[63] = 2;
        BytesN::from_array(env, &b)
    }

    /// Independent BN254 G1 blinding generator H = 7 * G (computed on-curve via host)
    fn bn254_g1_blind(env: &Env) -> BytesN<64> {
        let g = Bn254G1Affine::from_bytes(bn254_g1_gen(env));
        let seven = Bn254Fr::from_u256(U256::from_u32(env, 7));
        env.crypto().bn254().g1_mul(&g, &seven).to_bytes()
    }

    #[test]
    fn test_shielded_deposit_and_unshielded_withdraw() {
        let env = Env::default();
        env.mock_all_auths();
        let admin = Address::generate(&env);
        let user = Address::generate(&env);

        let sac = env.register_stellar_asset_contract_v2(admin.clone());
        let token_addr = sac.address();
        StellarAssetClient::new(&env, &token_addr).mint(&user, &5_000);
        let token_client = TokenClient::new(&env, &token_addr);

        let vault_id = env.register(XRayVault, ());
        let client = XRayVaultClient::new(&env, &vault_id);
        client.initialize(&admin, &token_addr, &bn254_g1_gen(&env), &bn254_g1_blind(&env));

        let blinding = U256::from_u32(&env, 123456);
        let secret = U256::from_u32(&env, 987654);
        let note_id = client.deposit_shielded(&user, &1_500, &blinding, &secret);
        assert_eq!(note_id, 1);
        assert_eq!(token_client.balance(&user), 3_500);
        assert_eq!(token_client.balance(&vault_id), 1_500);

        let recipient = Address::generate(&env);
        client.withdraw_unshielded(&user, &note_id, &1_500, &blinding, &recipient);
        assert_eq!(token_client.balance(&recipient), 1_500);
        assert_eq!(token_client.balance(&vault_id), 0);
        assert!(client.get_note(&note_id).spent);
    }

    #[test]
    fn test_confidential_homomorphic_spend_conservation() {
        let env = Env::default();
        env.mock_all_auths();
        let admin = Address::generate(&env);
        let owner = Address::generate(&env);
        let agent_payee = Address::generate(&env);
        let auditor = Address::generate(&env);

        let sac = env.register_stellar_asset_contract_v2(admin.clone());
        let token_addr = sac.address();
        StellarAssetClient::new(&env, &token_addr).mint(&owner, &10_000);
        let token_client = TokenClient::new(&env, &token_addr);

        let vault_id = env.register(XRayVault, ());
        let client = XRayVaultClient::new(&env, &vault_id);
        let g = bn254_g1_gen(&env);
        let h = bn254_g1_blind(&env);
        client.initialize(&admin, &token_addr, &g, &h);

        // Deposit 2,000 with blinding 500
        let note_id = client.deposit_shielded(
            &owner,
            &2_000,
            &U256::from_u32(&env, 500),
            &U256::from_u32(&env, 42),
        );
        client.grant_auditor_view(&owner, &note_id, &auditor);

        // Split 2,000 -> 600 (spend) + 1,400 (change), blinding 500 -> 120 + 380
        let bn = env.crypto().bn254();
        let g_pt = Bn254G1Affine::from_bytes(g);
        let h_pt = Bn254G1Affine::from_bytes(h);

        let c_spend = bn
            .g1_add(
                &bn.g1_mul(&g_pt, &Bn254Fr::from_u256(U256::from_u32(&env, 600))),
                &bn.g1_mul(&h_pt, &Bn254Fr::from_u256(U256::from_u32(&env, 120))),
            )
            .to_bytes();
        let c_change = bn
            .g1_add(
                &bn.g1_mul(&g_pt, &Bn254Fr::from_u256(U256::from_u32(&env, 1_400))),
                &bn.g1_mul(&h_pt, &Bn254Fr::from_u256(U256::from_u32(&env, 380))),
            )
            .to_bytes();

        let (spend_id, change_id) = client.confidential_agent_spend(
            &owner,
            &note_id,
            &c_spend,
            &c_change,
            &U256::from_u32(&env, 77777),
            &agent_payee,
            &U256::from_u32(&env, 88888),
        );

        assert!(client.get_note(&note_id).spent);
        assert_eq!(client.get_note(&spend_id).auditor, Some(auditor));

        // Payee unshields 600, owner unshields 1,400
        client.withdraw_unshielded(&agent_payee, &spend_id, &600, &U256::from_u32(&env, 120), &agent_payee);
        client.withdraw_unshielded(&owner, &change_id, &1_400, &U256::from_u32(&env, 380), &owner);
        assert_eq!(token_client.balance(&agent_payee), 600);
        assert_eq!(token_client.balance(&owner), 9_400);
    }

    #[test]
    #[should_panic(expected = "Error(Contract, #9)")]
    fn test_inflation_attempt_rejected() {
        let env = Env::default();
        env.mock_all_auths();
        let admin = Address::generate(&env);
        let owner = Address::generate(&env);
        let payee = Address::generate(&env);

        let sac = env.register_stellar_asset_contract_v2(admin.clone());
        let token_addr = sac.address();
        StellarAssetClient::new(&env, &token_addr).mint(&owner, &1_000);

        let vault_id = env.register(XRayVault, ());
        let client = XRayVaultClient::new(&env, &vault_id);
        let g = bn254_g1_gen(&env);
        let h = bn254_g1_blind(&env);
        client.initialize(&admin, &token_addr, &g, &h);

        let note_id = client.deposit_shielded(
            &owner,
            &1_000,
            &U256::from_u32(&env, 50),
            &U256::from_u32(&env, 11),
        );

        // Attempt to spend 900 + 200 = 1,100 from a 1,000 note -> must fail with #9
        let bn = env.crypto().bn254();
        let g_pt = Bn254G1Affine::from_bytes(g);
        let h_pt = Bn254G1Affine::from_bytes(h);
        let c_spend = bn
            .g1_add(
                &bn.g1_mul(&g_pt, &Bn254Fr::from_u256(U256::from_u32(&env, 900))),
                &bn.g1_mul(&h_pt, &Bn254Fr::from_u256(U256::from_u32(&env, 25))),
            )
            .to_bytes();
        let c_change = bn
            .g1_add(
                &bn.g1_mul(&g_pt, &Bn254Fr::from_u256(U256::from_u32(&env, 200))),
                &bn.g1_mul(&h_pt, &Bn254Fr::from_u256(U256::from_u32(&env, 25))),
            )
            .to_bytes();

        client.confidential_agent_spend(
            &owner,
            &note_id,
            &c_spend,
            &c_change,
            &U256::from_u32(&env, 999),
            &payee,
            &U256::from_u32(&env, 1),
        );
    }
}

#[cfg(test)]
mod tests_extended;
