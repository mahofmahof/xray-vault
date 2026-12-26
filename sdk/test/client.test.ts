import assert from 'node:assert/strict';
import test from 'node:test';
import { XRayVaultClient, TESTNET, TESTNET_TRANSACTIONS, contractExplorerUrl, transactionExplorerUrl, RpcError } from '../src/index.js';

type Request = { id: number; method: string; params?: { keys: string[]; xdrFormat: string } };
const mock = (run: (request: Request) => unknown): typeof fetch => async (url, init) => {
  assert.equal(url, TESTNET.rpcUrl);
  assert.equal(init?.method, 'POST');
  assert.ok(init.signal);
  const request = JSON.parse(String(init.body)) as Request & { jsonrpc: string };
  assert.equal(request.jsonrpc, '2.0');
  return Response.json({ jsonrpc: '2.0', id: request.id, result: run(request) });
};

function entry(key: unknown, val: unknown) {
  return { latestLedger: 102, entries: [{ lastModifiedLedgerSeq: 100, liveUntilLedgerSeq: 0,
    dataJson: { contract_data: { contract: TESTNET.contractId, durability: 'persistent', key, val } } }] };
}

test('checks health and current protocol using native RPC envelope', async () => {
  const client = new XRayVaultClient({ fetch: mock(({ method }) => {
    if (method === 'getHealth') return { status: 'healthy', latestLedger: 100 };
    assert.equal(method, 'getLatestLedger');
    return { sequence: 101, protocolVersion: 30, closeTime: '1798292520', metadataXdr: 'ignored' };
  }) });
  assert.deepEqual(await client.checkLive(), { health: { status: 'healthy', latestLedger: 100 },
    ledger: { sequence: 101, protocolVersion: 30, closeTime: '1798292520' } });
});

test('reads a typed note using the persistent LedgerKey XDR', async () => {
  const commitment = 'ab'.repeat(64);
  const tag = 18446744073709551619n;
  const client = new XRayVaultClient({ fetch: mock(({ method, params }) => {
    assert.equal(method, 'getLedgerEntries');
    assert.equal(params?.xdrFormat, 'json');
    assert.equal(params?.keys[0], 'AAAABgAAAAFJ/EoPAynvQ6a1JHv4aTYWyUeGM7IIfRF2O0U3OESx6gAAABAAAAABAAAAAgAAAA8AAAAETm90ZQAAAAUAAAAAAAAAAQAAAAE=');
    const fields = { auditor: 'void', commitment: { bytes: commitment }, created_ledger: { u32: 99 },
      id: { u64: '1' }, owner: { address: 'test-owner' }, poseidon_tag: { u256: String(tag) }, spent: { bool: false } };
    return entry({ vec: [{ symbol: 'Note' }, { u64: '1' }] }, { map: Object.entries(fields).map(([symbol, val]) => ({ key: { symbol }, val })) });
  }) });
  assert.deepEqual(await client.getNote(1n), { status: 'found', latestLedger: 102,
    entry: { lastModifiedLedger: 100, liveUntilLedger: null },
    note: { id: 1n, spent: false, commitmentHex: commitment, owner: 'test-owner', poseidonTag: tag, auditor: null, createdLedger: 99 } });
});

test('reads a recorded u256 replay key', async () => {
  const nf = (1n << 255n) + 42n;
  const client = new XRayVaultClient({ fetch: mock(({ params }) => {
    assert.ok(params?.keys[0]);
    const bytes = Buffer.from(params.keys[0], 'base64');
    assert.equal(bytes.subarray(60, 69).toString(), 'Nullifier');
    assert.equal(bytes.subarray(-36, -4).toString('hex'), `80${'00'.repeat(30)}2a`);
    return entry({ vec: [{ symbol: 'Nullifier' }, { u256: String(nf) }] }, { bool: true });
  }) });
  assert.equal((await client.getNullifier(nf)).status, 'recorded');
});

test('missing entries are not proof of freshness', async () => {
  const client = new XRayVaultClient({ fetch: mock(() => ({ entries: [], latestLedger: 102 })) });
  assert.deepEqual(await client.getNote(3n), { status: 'not-returned', id: 3n, latestLedger: 102 });
  assert.deepEqual(await client.getNullifier(9n), { status: 'not-returned', nullifier: 9n, latestLedger: 102 });
  await assert.rejects(client.getNote(-1n), RangeError);
  await assert.rejects(client.getNullifier(1n << 256n), RangeError);
});

test('propagates RPC and HTTP errors instead of reporting absence', async () => {
  const client = new XRayVaultClient({ fetch: async (_url, init) => Response.json({ jsonrpc: '2.0',
    id: JSON.parse(String(init?.body)).id, error: { code: -32602, message: 'invalid params' } }) });
  await assert.rejects(client.getNote(1n), (err) => err instanceof RpcError && err.code === -32602);
  const offline = new XRayVaultClient({ fetch: async () => new Response(null, { status: 503 }) });
  await assert.rejects(offline.getHealth(), /HTTP 503/);
});

test('rejects a response for a different storage key', async () => {
  const client = new XRayVaultClient({ fetch: mock(() => entry({ vec: [{ symbol: 'Nullifier' }, { u256: '22' }] }, { bool: true })) });
  await assert.rejects(client.getNullifier(21n), /Unexpected contract-data entry/);
});

test('builds Testnet explorer links and rejects malformed inputs', () => {
  assert.equal(contractExplorerUrl(), `${TESTNET.explorerUrl}/contract/${TESTNET.contractId}`);
  assert.equal(transactionExplorerUrl(TESTNET_TRANSACTIONS.deposit), `${TESTNET.explorerUrl}/tx/${TESTNET_TRANSACTIONS.deposit}`);
  assert.throws(() => transactionExplorerUrl('../not-a-hash'));
  assert.throws(() => new XRayVaultClient({ contractId: `${TESTNET.contractId.slice(0, -1)}A` }), /checksum/);
});
