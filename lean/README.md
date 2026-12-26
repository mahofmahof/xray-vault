# XRayVault · Lean 4 model

```sh
cd lean
elan toolchain install "$(cat lean-toolchain)"
lean XRayVaultProofs.lean
```

Eight theorems are checked by the Lean 4 kernel. The file prints each theorem's axiom dependencies: none for the two algebraic theorems, and only Lean standard `propext` and/or `Quot.sound` for the transition theorems. There are no admitted proofs or project-defined axioms.

`Vault` models the note table, nullifier set, initialized flag and counters. The transitions mirror the contract's guards, including nullifier-before-lookup on spend, owner-only auditor metadata updates (even after spend), and no state changes on rejected calls. Successful spends conserve a commitment point, consume one input, store two outputs with inherited auditor metadata, and mark the replay key. `withdraw` abstracts token settlement after the opening check.

The abstraction assumes authenticated calls and successful host operations; it does not model token balances, ledger TTL, Wasm, authentication signatures, curve subgroup/encoding checks, or checked machine-integer overflow. The model receives the curve check and tag computation as inputs and models a well-formed note table whose stored ID matches its lookup key. The Rust tests cover concrete host integration.

`CommitmentGroup` supplies the additive law for `aG + rH`. `AmountBinding` is a **local theorem premise** for the compared openings, not global injectivity of BN254 or a new Lean axiom. To interpret equality as exact integer conservation, a production system must establish valid, bounded, nonwrapping openings and the binding assumptions. The live spend path checks point equality but does not enforce these proof obligations. The two amount theorems are conditional; the remaining state-transition theorems are about this abstraction.
