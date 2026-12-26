# Security policy

**Testnet prototype only. Do not use with production funds or sensitive openings.** The deployed contract has not been changed by the verification and UI upgrade.

| Boundary | What Testnet v1 does | What it does not guarantee |
| --- | --- | --- |
| BN254 Pedersen commitments | Checks generator/output curve membership and checks point addition at spend time. | Binding assumes a generator setup with no known discrete-log relation and well-defined scalar openings; hiding assumes a fresh, uniformly random blinding and no leakage from other channels. On-curve validation alone is not a trusted setup. The Rust test generators are deterministic fixtures, not a production ceremony. |
| Integer conservation | Rejects an unbalanced **commitment** sum, including the covered `4 + 7` fixture. Withdrawals check the supplied opening. | No integrated proof of knowledge or nonnegative, nonwrapping output ranges. Point equality alone is not an integer-solvency guarantee. `verify_zk_pairing` is a separate host hook, not a spend gate. |
| Poseidon2 | Uses CAP-0075 with compact four-full-round testnet constants. | No claim of production Poseidon2 security. Replace with a full, audited parameter set, explicit domains and independent test vectors before mainnet. |
| Replay | Checks the persistent set of caller-supplied nullifiers and a separate per-note spent flag. Marks the input spent and records the key on success. | No mandatory derived-nullifier proof. Plan for persistence, TTL/restore and history handling; an RPC miss is not evidence of freshness. |
| Privacy and auditor | The spend call has no amount arguments. The owner can assign auditor metadata, inherited by output notes. | Owners, recipients, points, tags and auditor metadata are public. Deposits and withdrawals transmit plaintext openings/inputs; transparent token movements and linkage can leak information. The contract does not encrypt, decrypt, or deliver openings, and grants do not restrict public reads. |

Before any production deployment, validate the generator setup, integrate a reviewed range/opening proof (e.g. a Bulletproof-style range proof or an appropriate circuit) with a proof-to-note binding and explicit nullifier derivation, define off-chain encrypted disclosure and key handling, and obtain an independent audit. Lean checks a state-machine abstraction and conditional algebra; it does not verify the Wasm or remove these assumptions.

## Private disclosure

Use **Report a vulnerability** in this repository's GitHub Security tab if enabled. Otherwise contact the maintainer privately to arrange a secure channel before sharing details. Do not post reproduction details or credentials in public issues. Please include the affected version, impact and a safe Testnet reproduction, and coordinate disclosure with the maintainer.
