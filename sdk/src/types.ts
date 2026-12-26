export interface ClientOptions {
  rpcUrl?: string;
  contractId?: string;
  fetch?: typeof globalThis.fetch;
  timeoutMs?: number;
}
export interface LedgerStatus { sequence: number; protocolVersion: number; closeTime: string | null }
export interface HealthStatus { status: string; latestLedger: number }
export interface LedgerSnapshot { latestLedger: number }
export interface EntryMetadata { lastModifiedLedger: number; liveUntilLedger: number | null }
export interface Note {
  id: bigint;
  owner: string;
  commitmentHex: string;
  poseidonTag: bigint;
  auditor: string | null;
  spent: boolean;
  createdLedger: number;
}
export type NoteStatus = LedgerSnapshot & (
  | { status: 'found'; note: Note; entry: EntryMetadata }
  | { status: 'not-returned'; id: bigint }
);
export type NullifierStatus = LedgerSnapshot & (
  | { status: 'recorded'; nullifier: bigint; entry: EntryMetadata }
  | { status: 'not-returned'; nullifier: bigint }
);
