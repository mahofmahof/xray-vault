'use strict';

const $ = (id) => document.getElementById(id);
const steps = [...$('steps').children];
const lenses = [...document.querySelectorAll('input[name="lens"]')];
const motion = matchMedia('(prefers-reduced-motion: reduce)');
const duration = 15_000;
const offsets = [0, 3_800, 7_600, 11_400];
const messages = [
  'Deposit accepted in fixture · Note #1 now holds a G1 commitment and Poseidon2 tag.',
  'Point equality passes in fixture · The input note is spent; payment and change notes are created.',
  'Rejected in fixture · Error(Contract, #9). The unbalanced output points did not change the notes.',
  'Auditor designated in fixture · The authorized lens now displays the off-chain opening preview.',
];
const fixture = [
  { id: 1, name: 'Input', amount: 10, tag: 'input' },
  { id: 2, name: 'Agent payment', amount: 3, tag: 'payment' },
  { id: 3, name: 'Treasury change', amount: 7, tag: 'change' },
];
let stage = -1;
let timers = [];
let progress;

function renderNotes() {
  const authorized = lenses[1].checked;
  const visible = stage < 0 ? [] : stage === 0 ? fixture.slice(0, 1) : fixture;
  const active = visible.filter(({ id }) => !(id === 1 && stage >= 1));
  $('balance').textContent = !active.length ? 'No notes' : authorized
    ? `${active.reduce((total, { amount }) => total + amount, 0)} XLM` : 'Commitments only';
  $('notes').replaceChildren(...visible.map(({ id, name, amount, tag }) => {
    const row = document.createElement('li');
    const label = document.createElement('span');
    label.textContent = `#${id} · ${name} · ${active.some((note) => note.id === id) ? 'Unspent' : 'Spent'}${stage === 3 && id === 2 ? ' · Auditor tagged' : ''}`;
    const value = document.createElement('strong');
    value.textContent = authorized ? `${amount} XLM` : `G1 C${id} · Poseidon2(${tag})`;
    row.append(label, value);
    return row;
  }));
}

function setStep(index) {
  stage = index;
  steps.forEach((step, i) => {
    if (i === stage) step.setAttribute('aria-current', 'step');
    else step.removeAttribute('aria-current');
    step.classList.toggle('done', i < stage);
  });
  if (stage === 3) lenses[1].checked = true;
  $('banner').textContent = messages[stage];
  $('banner').classList.toggle('rejected', stage === 2);
  renderNotes();
}

function finish(stopped) {
  timers.forEach(clearTimeout);
  timers = [];
  if (stopped) progress?.pause();
  else $('progress-fill').style.width = '100%';
  $('run').disabled = false;
  $('run').textContent = '↻ Replay 15s demo';
  $('stop').disabled = true;
  $('banner').classList.remove('rejected');
  $('banner').textContent = stopped ? 'Replay stopped · Run it again from the beginning.' : 'Replay complete · Compare the privacy lenses, then inspect the live Testnet evidence.';
  if (document.activeElement === document.body) $('run').focus({ preventScroll: true });
}

function run() {
  if (timers.length) return;
  $('run').disabled = true;
  $('stop').disabled = false;
  lenses[0].checked = true;
  setStep(0);
  progress?.cancel();
  $('progress-fill').style.width = '0%';
  progress = motion.matches ? undefined : $('progress-fill').animate([{ width: '0%' }, { width: '100%' }], { duration, fill: 'forwards' });
  timers = offsets.slice(1).map((offset, i) => setTimeout(() => setStep(i + 1), offset));
  timers.push(setTimeout(() => finish(false), duration));
}

lenses.forEach((input) => input.addEventListener('change', renderNotes));
$('run').addEventListener('click', run);
$('stop').addEventListener('click', () => { finish(true); $('run').focus(); });
$('hero-demo').addEventListener('click', () => { run(); $('stop').focus({ preventScroll: true }); });

const rpcUrl = 'https://soroban-testnet.stellar.org';
const vault = 'CBE7YSQPAMU66Q5GWUSHX6DJGYLMSR4GGOZAQ7IROY5UKNZYISY6V2FZ';
// LedgerKey::ContractData with this vault, DataKey::Note(1), persistent durability.
const noteKey = 'AAAABgAAAAFJ/EoPAynvQ6a1JHv4aTYWyUeGM7IIfRF2O0U3OESx6gAAABAAAAABAAAAAgAAAA8AAAAETm90ZQAAAAUAAAAAAAAAAQAAAAE=';
async function rpc(method, params) {
  const response = await fetch(rpcUrl, {
    method: 'POST', headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ jsonrpc: '2.0', id: method, method, params }), signal: AbortSignal.timeout(7000),
  });
  if (!response.ok) throw new Error('RPC unavailable');
  const reply = await response.json();
  if (reply.error || reply.id !== method || !reply.result) throw new Error('RPC error');
  return reply.result;
}

async function refresh() {
  $('refresh').disabled = true;
  $('rpc-status').textContent = 'Checking Soroban RPC…';
  $('live-note-status').textContent = 'Reading persistent contract data…';
  $('live-note').hidden = true;
  const [health, ledger, note] = await Promise.allSettled([
    rpc('getHealth'), rpc('getLatestLedger'), rpc('getLedgerEntries', { keys: [noteKey], xdrFormat: 'json' }),
  ]);
  const seq = ledger.value?.sequence ?? health.value?.latestLedger;
  $('ledger').textContent = Number.isSafeInteger(seq) ? seq.toLocaleString('en-US') : '—';
  $('protocol').textContent = ledger.value?.protocolVersion ?? '—';
  const healthy = health.value?.status === 'healthy';
  $('rpc-status').textContent = healthy && ledger.status === 'fulfilled' ? 'Live · Soroban RPC healthy'
    : (health.status === 'fulfilled' || ledger.status === 'fulfilled') ? 'Partial response · Testnet checks incomplete'
      : 'RPC unavailable · The local demo and explorer links still work.';
  const data = note.value?.entries?.[0]?.dataJson?.contract_data;
  const pairs = data?.val?.map;
  const val = (key) => Array.isArray(pairs) ? pairs.find((pair) => pair?.key?.symbol === key)?.val : undefined;
  const point = val('commitment')?.bytes;
  const tag = val('poseidon_tag')?.u256;
  if (data?.contract === vault && val('id')?.u64 === '1' && /^[a-f0-9]{128}$/i.test(point ?? '') && /^\d+$/.test(tag ?? '')) {
    $('live-note-status').textContent = `Returned at ledger ${Number(note.value.latestLedger).toLocaleString('en-US')} · ${val('spent')?.bool === true ? 'Spent' : 'Unspent'}`;
    $('live-commit').textContent = point;
    $('live-tag').textContent = tag;
    $('live-note').hidden = false;
  } else {
    $('live-note-status').textContent = 'Note #1 not returned or could not be read. This does not prove the entry does not exist.';
  }
  $('refresh').disabled = false;
}
$('refresh').addEventListener('click', refresh);
void refresh();
