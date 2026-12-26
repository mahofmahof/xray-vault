# XRayVault

<img src="docs/logo.jpg" alt="XRayVault logo" width="120" height="120" align="right">

**Confidential payment splits for on-chain agents, with selective auditor designation.** A Stellar Testnet prototype built for **Stellar Hacks: Full Orbit**.

[![Verification](https://github.com/mahofmahof/xray-vault/actions/workflows/ci.yml/badge.svg)](https://github.com/mahofmahof/xray-vault/actions/workflows/ci.yml)
![Soroban tests: 18](https://img.shields.io/badge/Soroban_tests-18-4977C1)
![Lean proofs: 8](https://img.shields.io/badge/Lean_4_proofs-8-4977C1)
![License: MIT](https://img.shields.io/badge/license-MIT-4977C1)

**[Open the live dashboard →](https://mahofmahof.github.io/xray-vault/)** Click **Run 15s Judge Demo** for a local replay of 10 XLM → 3 XLM payment + 7 XLM change, a fixed-blinding unbalanced split rejected with `Error(Contract, #9)`, and an auditor disclosure preview. No wallet or signing needed. The separate Testnet panel reads real network and contract data; replay actions are not submitted.

## Testnet deployment

| Evidence | Stellar Expert |
| --- | --- |
| Vault contract | [`CBE7YSQPAMU66Q5GWUSHX6DJGYLMSR4GGOZAQ7IROY5UKNZYISY6V2FZ`](https://stellar.expert/explorer/testnet/contract/CBE7YSQPAMU66Q5GWUSHX6DJGYLMSR4GGOZAQ7IROY5UKNZYISY6V2FZ) |
| Native XLM SAC | [`CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`](https://stellar.expert/explorer/testnet/contract/CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC) |
| Deploy | [`b4815c10963b6b69b969d83335abbf11bc29b834d647d800cee0d16aee27dd59`](https://stellar.expert/explorer/testnet/tx/b4815c10963b6b69b969d83335abbf11bc29b834d647d800cee0d16aee27dd59) |
| Initialize | [`8019961f56584eacdb1249fd1900feee4b0d7ec33c641416d215af88923e5fcf`](https://stellar.expert/explorer/testnet/tx/8019961f56584eacdb1249fd1900feee4b0d7ec33c641416d215af88923e5fcf) |
| Deposit 10 XLM | [`5862c504d4ede156238f218fb5004744c778d0544a9964216cbb2731ea728ac2`](https://stellar.expert/explorer/testnet/tx/5862c504d4ede156238f218fb5004744c778d0544a9964216cbb2731ea728ac2) |

RPC can return stored note data even if historical transaction hashes are outside its retention window. The verification upgrade did not redeploy or mutate the contract.

## Architecture

```mermaid
flowchart LR
    X[XLM SAC transfer] --> C[CAP-0074 · BN254 Pedersen commitment]
    T[CAP-0075 · Poseidon2 tag] --> N[(Persistent note)]
    C --> N
    N --> S[Owner + spent flag + nullifier guard]
    S --> E[Check output point sum equals input]
    E --> O[Payment note + change note]
    O --> W[Withdraw with opening check]
    N --> A[Owner grants auditor metadata]
    A -. separate off-chain channel .-> D[Optional opening disclosure]
    N --> R[Read-only SDK and dashboard]
```

Protocol 25 “X-Ray” provides the BN254 and Poseidon2 host primitives; this Testnet vault uses Soroban SDK 30. The spend call carries points, not plaintext amounts. It records a caller-supplied nullifier, not a mandatory Poseidon2-derived nullifier. `verify_zk_pairing` exposes the native pairing host function independently of spend.

**Testnet v1 only.** Deposits and withdrawals expose plaintext inputs. An auditor grant is metadata, not a decryption service or a restriction on public reads. The compact four-round Poseidon2 parameters are demo-only. Mainnet requires audited parameters and generator setup, integrated range/opening proofs, and a complete privacy and key-management design. See [SECURITY.md](SECURITY.md).

## Verification

**Soroban: 18 passed, 0 failed** with `cargo test --locked`. The original three tests remain intact. The extended suite covers all ten `VaultError` variants, initialization, amount and curve guards, replay and double-spend checks, ownership, auditor inheritance, sequential splits and exact SAC balances on redemption, counters, and the native pairing host path.

**Lean 4: eight kernel-checked theorems** with no admitted proofs or custom axioms. Run `cd lean && lean XRayVaultProofs.lean` using the pinned toolchain. See the [model and assumptions](lean/README.md).

| Theorem | Scope |
| --- | --- |
| `homomorphic_spend_conservation` | Exact amount equality under the stated local binding premise |
| `inflation_impossible` | Strictly larger outputs contradict that conditional equality |
| `nullifier_prevents_replay` | A recorded key rejects a repeated spend and preserves state |
| `spent_note_immutable` | Spent input rejects a retry with a fresh key |
| `owner_only_spend_and_auditor` | Non-owner cannot spend or grant auditor metadata |
| `note_count_strictly_increasing` | Accepted deposit increments both counters once |
| `audit_grant_preserves_commitment_and_spent` | Only the auditor field changes on the target note |
| `spend_records_nullifier_and_counters` | Accepted spend records the key, creates two note IDs, and counts one operation |

## Agent SDK quickstart

```sh
cd sdk
npm ci && npm run typecheck && npm run build && npm test
npm run live
```

```js
// Run from sdk/ after building. This package is available from source.
import { XRayVaultClient, contractExplorerUrl } from '@xrayvault/sdk';
const vault = new XRayVaultClient();
console.log(await vault.checkLive(), contractExplorerUrl());
console.log(await vault.getNote(1n));
```

The [SDK](sdk/README.md) targets Node 20+ and has no runtime dependencies. It reads notes and replay keys using native `fetch`, with no transaction signing or opening disclosure. The dashboard is a static GitHub Pages site served from `docs/`.
