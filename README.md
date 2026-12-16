# XRayVault — Confidential ZK Agent Treasury & Selective Compliance on Stellar

> Built for **Stellar Hacks: Full Orbit (2026 Year in Review)** using **Protocol 25 ("X-Ray") / Protocol 30** native cryptographic host functions on **Stellar Testnet**.

- **Live Web Inspector & Demo:** https://mahofmahof.github.io/xray-vault/
- **Deployed Contract ID (Stellar Testnet):** [`CBE7YSQPAMU66Q5GWUSHX6DJGYLMSR4GGOZAQ7IROY5UKNZYISY6V2FZ`](https://stellar.expert/explorer/testnet/contract/CBE7YSQPAMU66Q5GWUSHX6DJGYLMSR4GGOZAQ7IROY5UKNZYISY6V2FZ)
- **Backing Asset (Native XLM SAC):** [`CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`](https://stellar.expert/explorer/testnet/contract/CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC)
- **Verified Live Testnet Transactions:**
  - Deploy: [`b4815c10963b6b69b969d83335abbf11bc29b834d647d800cee0d16aee27dd59`](https://stellar.expert/explorer/testnet/tx/b4815c10963b6b69b969d83335abbf11bc29b834d647d800cee0d16aee27dd59)
  - `initialize` (BN254 generators `G`, `H` verified on-curve): [`8019961f56584eacdb1249fd1900feee4b0d7ec33c641416d215af88923e5fcf`](https://stellar.expert/explorer/testnet/tx/8019961f56584eacdb1249fd1900feee4b0d7ec33c641416d215af88923e5fcf)
  - `deposit_shielded` (10 XLM shielded into BN254 Pedersen commitment + Poseidon2 tag): [`5862c504d4ede156238f218fb5004744c778d0544a9964216cbb2731ea728ac2`](https://stellar.expert/explorer/testnet/tx/5862c504d4ede156238f218fb5004744c778d0544a9964216cbb2731ea728ac2)

---

## Architecture (Native Protocol 25/30 Cryptography)

`XRayVault` (`contracts/xray-vault/src/lib.rs`) uses Stellar's native **BN254 (`CAP-0074`)** and **Poseidon2 (`CAP-0075`)** host functions (`soroban-sdk 30.0.0`):

1. **BN254 Pedersen Commitments (`deposit_shielded`):**
   - Computes `C = amount * G + blinding * H` on BN254 `G1` using `env.crypto().bn254().g1_mul` and `g1_add`.
   - Stores only the 64-byte `G1` point and a `Poseidon2` note tag on-chain (`poseidon2_permutation` over `"BN254"`, `t=2, d=5`).
2. **Homomorphic Agent Spend (`confidential_agent_spend`):**
   - Verifies both output points (`c_spend`, `c_change`) lie on BN254 (`g1_is_on_curve`).
   - Enforces additive homomorphic conservation on-chain: `c_spend + c_change == note.commitment` — **zero plaintext amounts appear on-chain**.
   - Records a `Poseidon2` nullifier to prevent replay/double-spending.
3. **Selective Compliance Disclosure (`grant_auditor_view`):**
   - Note owners can authorize an auditor address to inspect specific shielded notes.
4. **Native Groth16 / Bilinear Pairing Verifier (`verify_zk_pairing`):**
   - Exposes `env.crypto().bn254().pairing_check` for on-chain bilinear ZK proof verification.

---

## Quick Start & Verification

### 1. Run Soroban Unit Tests (3/3 PASS)
```bash
cargo test -- --nocapture
```
Verified tests:
- `test_shielded_deposit_and_unshielded_withdraw` (`ok`)
- `test_confidential_homomorphic_spend_conservation` (`ok`)
- `test_inflation_attempt_rejected` (`ok`, panics with `Error(Contract, #9)`)

### 2. Build Contract Wasm
```bash
stellar contract build
# or: STELLAR_CLI_VERSION=30.1.0 cargo build --target wasm32v1-none --release
```

### 3. Deploy & Invoke on Stellar Testnet
```bash
stellar keys generate xray-deployer --network testnet --fund
stellar contract deploy \
  --wasm target/wasm32v1-none/release/xray_vault.wasm \
  --source xray-deployer \
  --network testnet
```
