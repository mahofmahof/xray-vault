# @xrayvault/sdk

Read-only Node.js 20+ TypeScript/ESM client for the XRayVault Testnet contract. It has **zero runtime dependencies** and needs no wallet or signing key.

```sh
cd sdk
npm ci
npm run typecheck
npm run build
npm test
npm run live    # opt-in: real Testnet health, ledger and note #1
```

From the SDK directory after building:

```js
import { XRayVaultClient, contractExplorerUrl, TESTNET } from '@xrayvault/sdk';

const client = new XRayVaultClient();
const { health, ledger } = await client.checkLive();
const read = await client.getNote(1n);
console.log(health.status, ledger.sequence, contractExplorerUrl(TESTNET.contractId));
if (read.status === 'found') console.log(read.note.spent, read.note.commitmentHex);
const replay = await client.getNullifier(123n);
console.log(replay.status);
```

`getNote(bigint)` and `getNullifier(bigint)` encode Soroban persistent `LedgerKey` XDR and call `getLedgerEntries` with `xdrFormat: "json"`. `getContractData` is a client-side concept built on that method; the public Testnet server does not expose it as a standalone JSON-RPC method. Ledger and health reads use `getLatestLedger` and `getHealth`. Inputs and decoded note IDs, tags and nullifiers use `bigint`. `not-returned` is not proof of freshness or absence; errors are distinct from empty RPC reads. A null `liveUntilLedger` means the RPC did not report a positive TTL, not that storage never expires.

Override `rpcUrl`, `contractId`, `timeoutMs` or `fetch` through the constructor. Explorer helpers always target Testnet. This SDK is distributed in this repository; no npm publication is asserted. It never signs, submits transactions, reads note openings, or grants auditor access.
