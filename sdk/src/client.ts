import { TESTNET } from './constants.js';
import type { ClientOptions, EntryMetadata, HealthStatus, LedgerStatus, NoteStatus, NullifierStatus } from './types.js';

export class RpcError extends Error {
  constructor(message: string, readonly code?: number) { super(message); this.name = 'RpcError'; }
}

const alphabet = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567';
function contractBytes(id: string): Buffer {
  if (!/^C[A-Z2-7]{55}$/.test(id)) throw new TypeError('Expected a contract StrKey');
  let bits = 0;
  let acc = 0;
  const bytes: number[] = [];
  for (const char of id) {
    acc = (acc << 5) | alphabet.indexOf(char);
    bits += 5;
    if (bits >= 8) { bits -= 8; bytes.push((acc >> bits) & 255); }
  }
  const raw = Buffer.from(bytes);
  let crc = 0;
  for (const byte of raw.subarray(0, 33)) {
    crc ^= byte << 8;
    for (let bit = 0; bit < 8; bit++) crc = ((crc << 1) ^ ((crc & 0x8000) ? 0x1021 : 0)) & 0xffff;
  }
  if (raw[0] !== 16 || raw.readUInt16LE(33) !== crc) throw new TypeError('Invalid contract StrKey checksum');
  return raw.subarray(1, 33);
}

const words = (...values: number[]) => {
  const out = Buffer.alloc(4 * values.length);
  values.forEach((value, index) => out.writeUInt32BE(value, index * 4));
  return out;
};

function unsignedBytes(value: bigint, bytes: number): Buffer {
  if (typeof value !== 'bigint' || value < 0n || value >= 1n << BigInt(bytes * 8)) throw new RangeError(`Expected an unsigned ${bytes * 8}-bit bigint`);
  return Buffer.from(value.toString(16).padStart(bytes * 2, '0'), 'hex');
}

// DataKey enum is encoded as SCVec [SCSymbol(variant), SCVal(argument)].
function storageKey(variant: 'Note' | 'Nullifier', arg: bigint): Buffer {
  const name = Buffer.from(variant);
  return Buffer.concat([words(16, 1, 2, 15, name.length), name, Buffer.alloc((4 - name.length % 4) % 4),
    words(variant === 'Note' ? 5 : 11), unsignedBytes(arg, variant === 'Note' ? 8 : 32)]);
}

function object(value: unknown): Record<string, unknown> {
  if (!value || typeof value !== 'object' || Array.isArray(value)) throw new RpcError('Malformed RPC object');
  return value as Record<string, unknown>;
}
function text(value: unknown): string {
  if (typeof value !== 'string') throw new RpcError('Malformed RPC string');
  return value;
}
function uint(value: unknown): number {
  if (typeof value !== 'number' || !Number.isSafeInteger(value) || value < 0) throw new RpcError('Malformed RPC integer');
  return value;
}
function scalar(value: unknown): bigint {
  const decimal = text(value);
  if (!/^\d+$/.test(decimal)) throw new RpcError('Malformed RPC scalar');
  return BigInt(decimal);
}

export function contractExplorerUrl(id: string = TESTNET.contractId): string {
  contractBytes(id);
  return `${TESTNET.explorerUrl}/contract/${id}`;
}
export function transactionExplorerUrl(hash: string): string {
  if (!/^[a-fA-F0-9]{64}$/.test(hash)) throw new TypeError('Expected a 32-byte transaction hash');
  return `${TESTNET.explorerUrl}/tx/${hash.toLowerCase()}`;
}

export class XRayVaultClient {
  readonly contractId: string;
  readonly nativeXlmSac = TESTNET.nativeXlmSac;
  readonly rpcUrl: string;
  readonly #contract: Buffer;
  readonly #fetch: typeof globalThis.fetch;
  readonly #timeout: number;
  #id = 0;

  constructor(options: ClientOptions = {}) {
    this.contractId = options.contractId ?? TESTNET.contractId;
    this.rpcUrl = options.rpcUrl ?? TESTNET.rpcUrl;
    this.#contract = contractBytes(this.contractId);
    this.#fetch = options.fetch ?? globalThis.fetch;
    this.#timeout = options.timeoutMs ?? 8_000;
  }

  async #rpc(method: string, params?: object): Promise<Record<string, unknown>> {
    const id = ++this.#id;
    const response = await this.#fetch(this.rpcUrl, {
      method: 'POST', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ jsonrpc: '2.0', id, method, params }),
      signal: AbortSignal.timeout(this.#timeout),
    });
    if (!response.ok) throw new RpcError(`RPC HTTP ${response.status}`);
    const payload = object(await response.json());
    if (payload.id !== id || payload.jsonrpc !== '2.0') throw new RpcError('Mismatched RPC response');
    if (payload.error !== undefined) {
      const error = object(payload.error);
      throw new RpcError(text(error.message), typeof error.code === 'number' ? error.code : undefined);
    }
    return object(payload.result);
  }

  async getLatestLedger(): Promise<LedgerStatus> {
    const result = await this.#rpc('getLatestLedger');
    return { sequence: uint(result.sequence), protocolVersion: uint(result.protocolVersion), closeTime: result.closeTime == null ? null : text(result.closeTime) };
  }

  async getHealth(): Promise<HealthStatus> {
    const result = await this.#rpc('getHealth');
    return { status: text(result.status), latestLedger: uint(result.latestLedger) };
  }

  async checkLive(): Promise<{ health: HealthStatus; ledger: LedgerStatus }> {
    const [health, ledger] = await Promise.all([this.getHealth(), this.getLatestLedger()]);
    return { health, ledger };
  }

  // RPC exposes contract data via getLedgerEntries, not a standalone JSON-RPC method.
  async #getContractData(variant: 'Note' | 'Nullifier', arg: bigint) {
    const key = Buffer.concat([words(6, 1), this.#contract, storageKey(variant, arg), words(1)]).toString('base64');
    const result = await this.#rpc('getLedgerEntries', { keys: [key], xdrFormat: 'json' });
    const latestLedger = uint(result.latestLedger);
    if (!Array.isArray(result.entries) || result.entries.length > 1) throw new RpcError('Malformed ledger entries');
    if (!result.entries.length) return { latestLedger, found: false } as const;
    const raw = object(result.entries[0]);
    const data = object(object(raw.dataJson).contract_data);
    const vec = object(data.key).vec;
    if (data.contract !== this.contractId || data.durability !== 'persistent' || !Array.isArray(vec) || vec.length !== 2 ||
        object(vec[0]).symbol !== variant || scalar(object(vec[1])[variant === 'Note' ? 'u64' : 'u256']) !== arg) {
      throw new RpcError('Unexpected contract-data entry');
    }
    const ttl = raw.liveUntilLedgerSeq == null ? 0 : uint(raw.liveUntilLedgerSeq);
    const entry: EntryMetadata = { lastModifiedLedger: uint(raw.lastModifiedLedgerSeq), liveUntilLedger: ttl || null };
    return { latestLedger, found: true, entry, value: data.val } as const;
  }

  async getNote(id: bigint): Promise<NoteStatus> {
    const read = await this.#getContractData('Note', id);
    const { latestLedger } = read;
    if (!read.found) return { status: 'not-returned', id, latestLedger };
    const fields = object(read.value).map;
    if (!Array.isArray(fields)) throw new RpcError('Malformed note map');
    const values = new Map(fields.map((item: unknown) => {
      const pair = object(item);
      return [text(object(pair.key).symbol), pair.val] as const;
    }));
    const get = (field: string, type: string) => object(values.get(field))[type];
    const spent = get('spent', 'bool');
    const commitmentHex = text(get('commitment', 'bytes'));
    if (scalar(get('id', 'u64')) !== id || typeof spent !== 'boolean' || !/^[a-f0-9]{128}$/i.test(commitmentHex)) throw new RpcError('Malformed note fields');
    return { status: 'found', latestLedger, entry: read.entry, note: {
      id, spent, commitmentHex, owner: text(get('owner', 'address')),
      poseidonTag: scalar(get('poseidon_tag', 'u256')),
      auditor: values.get('auditor') === 'void' ? null : text(get('auditor', 'address')),
      createdLedger: uint(get('created_ledger', 'u32')),
    } };
  }

  async getNullifier(nullifier: bigint): Promise<NullifierStatus> {
    const read = await this.#getContractData('Nullifier', nullifier);
    const { latestLedger } = read;
    if (!read.found) return { status: 'not-returned', nullifier, latestLedger };
    if (object(read.value).bool !== true) throw new RpcError('Malformed nullifier entry');
    return { status: 'recorded', nullifier, latestLedger, entry: read.entry };
  }
}
