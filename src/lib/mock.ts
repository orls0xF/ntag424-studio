// In-memory simulation of the Tauri backend for the browser demo mode.
// It emulates a PC/SC reader holding an NTAG 424 DNA (UID 04AB374AB41790) with
// SDM enabled on the NDEF file, a key vault, and the APDU log events, so the UI
// can be developed and previewed with `pnpm dev` in a normal browser.
// Nothing here talks to real hardware. It is loaded only when not running in Tauri.

import type {
  AccessCond, AppError, ApduLogEntry, ChangeKeyRequest, ChangeKeyResult, CommMode, FileData, FileSettings,
  FileSettingsInput, KeyRef, KeyStatus, NdefInfo, NdefReadInfo, NdefRecordInput, OriginalityResult, RawApduResult,
  ReaderInfo, ReaderStatus, SessionInfo, SunTemplateInput, SunVerifyInput, TagInfo, TtStatus, VaultEntry, VaultStatus,
  VersionInfo,
} from './types';
import { FREE, NEVER, decodeFileSettings, encodeChangeFileSettings, encodeFileSettingsRaw, needsFreeChange, needsLockForever } from './fileSettings';
import { bytesToAscii, bytesToHex, hexToBytes, isHex, leBytes, normalizeHex } from './hex';
import { randomBytes } from './mockCrypto';
import { buildSunTemplate, mirrorSdm, verifySun } from './mockSun';
import { encodeNdefFile, ndefInfoFromFile, uriFile } from './ndef';

// ---------------------------------------------------------------- events

type Listener = (payload: unknown) => void;
const listeners = new Map<string, Set<Listener>>();

function emit(event: string, payload: unknown) {
  for (const l of listeners.get(event) ?? []) l(payload);
}

/** Subscribes to a simulated backend event. Returns the unsubscribe function. */
export function mockListen<T>(event: string, cb: (payload: T) => void): () => void {
  const set = listeners.get(event) ?? new Set<Listener>();
  listeners.set(event, set);
  const l = cb as Listener;
  set.add(l);
  return () => set.delete(l);
}

// ---------------------------------------------------------------- state

const PICC_READER = 'ACS ACR1252 1S CL Reader [ACR1252U] PICC 0';
const SAM_READER = 'ACS ACR1252 1S CL Reader [ACR1252U] SAM 0';
const REAL_UID = '04AB374AB41790';
const ATR = '3B8180018080';

interface MockFile {
  fileType: number;
  size: number;
  settings: FileSettingsInput;
  data: Uint8Array;
}

interface VaultKeyRow {
  id: string;
  keyNo: number;
  keyHex: string;
  version: number;
  status: KeyStatus;
  createdAt: string;
  note: string | null;
}
interface VaultRow {
  uid: string;
  label: string;
  notes: string;
  createdAt: string;
  updatedAt: string;
  keys: VaultKeyRow[];
}
interface VaultFile {
  password: string;
  entries: VaultRow[];
}

/** Simulated tag set-ups selectable in the demo (status bar, "Demo tag" menu). */
export type DemoPreset = 'secure-link' | 'blank' | 'simple-link' | 'protected' | 'locked' | 'tag-tamper' | 'tag-tamper-open';

/** Demo presets, in menu order. */
export const DEMO_PRESETS: { id: DemoPreset; label: string }[] = [
  { id: 'secure-link', label: 'SDM, factory keys' },
  { id: 'blank', label: 'Empty, factory keys' },
  { id: 'simple-link', label: 'URI, factory keys' },
  { id: 'protected', label: 'SDM, own keys' },
  { id: 'locked', label: 'Locked forever, own keys' },
  { id: 'tag-tamper', label: 'TagTamper, factory keys' },
  { id: 'tag-tamper-open', label: 'TagTamper, seal opened' },
];

/** TagTamper presets: NT4H2421Tx with a SUN link that mirrors the tamper status (`{TT}`, inside the MAC input). */
const isTagTamper = (p: DemoPreset) => p === 'tag-tamper' || p === 'tag-tamper-open';
const TT_TEMPLATE = 'https://google.it/?p={PICC}&t={TT}&c={MAC}';

const SECURE_URL = `https://google.it/?p=${'0'.repeat(32)}&c=${'0'.repeat(16)}`;
/** File 02 settings (GetFileSettings layout) for the secure link: SDM with encrypted PICCData (key 0) and a MAC (key 1). */
const SDM_SETTINGS = (access: string) => `0040${access}000100C1FE01140000370000370000`;

function ndefImage(uri: string | null): Uint8Array {
  const ndef = new Uint8Array(256);
  if (uri) ndef.set(uriFile(uri).file);
  return ndef;
}

/** File 03 content: empty on a new tag, a short private note otherwise (readable with key 2 or key 3). */
function privateData(preset: DemoPreset): Uint8Array {
  const data = new Uint8Array(128);
  if (preset !== 'blank') data.set(new TextEncoder().encode('Batch 2611-A / Serial 000427 / Owner: Demo Shop, Milan'));
  return data;
}

function initialFiles(preset: DemoPreset = 'secure-link'): Map<number, MockFile> {
  const cc = hexToBytes('001720010000FF0406E10401000000' + '0506E105008082830000');
  const ccData = new Uint8Array(32);
  ccData.set(cc);
  // AccessRights bytes, LSB first: EEE0 = read/write free, change key 0; E000 = write needs key 0; EFFF = nothing can change.
  const f2raws: Partial<Record<DemoPreset, string>> = {
    'secure-link': SDM_SETTINGS('E0EE'),
    blank: '0000E0EE000100',
    'simple-link': '0000E0EE000100',
    protected: SDM_SETTINGS('00E0'),
    locked: SDM_SETTINGS('FFEF'),
  };
  const f2raw = f2raws[preset];
  let f2 = decodeFileSettings(2, f2raw ?? SDM_SETTINGS('E0EE'));
  let uri = preset === 'blank' ? null : preset === 'simple-link' ? 'https://example.com/hello' : SECURE_URL;
  if (isTagTamper(preset)) {
    const t = buildSunTemplate({
      urlTemplate: TT_TEMPLATE, metaReadKey: 0, fileReadKey: 1, ctrRetKey: FREE, readCtrLimit: null,
      access: { read: FREE, write: FREE, readWrite: FREE, change: 0 }, commMode: 'plain',
    });
    f2 = { ...f2, ...t.settings, sdm: t.settings.sdm };
    uri = t.urlPreview;
  }
  return new Map<number, MockFile>([
    [1, { fileType: 0, size: 32, settings: { commMode: 'plain', access: { read: FREE, write: 0, readWrite: 0, change: 0 }, sdmEnabled: false, sdm: null }, data: ccData }],
    [2, { fileType: 0, size: 256, settings: { commMode: f2.commMode, access: f2.access, sdmEnabled: f2.sdmEnabled, sdm: f2.sdm }, data: ndefImage(uri) }],
    [3, { fileType: 0, size: 128, settings: { commMode: 'full', access: { read: 2, write: 3, readWrite: 3, change: 0 }, sdmEnabled: false, sdm: null }, data: privateData(preset) }],
  ]);
}

const now = () => new Date().toISOString();

const state = {
  connected: null as string | null,
  cardPresent: true,
  keys: Array.from({ length: 5 }, () => ({ key: new Uint8Array(16) as Uint8Array, version: 0 })),
  files: initialFiles(),
  sdmCounter: 6,
  session: null as SessionInfo | null,
  randomId: false,
  lrp: false,
  lrpKnown: false,
  failedCtr: { enabled: true, limit: 1000, decrement: 10 },
  /** NT4H2421Tx Tag Tamper: `on` once enabled (for good), `key` = TTStatusKey, `wireOpen` = the physical loop, `perm` = TTPermStatus. */
  tt: { on: false, key: FREE as AccessCond, wireOpen: false, perm: 'C' },
  versionFrame: 0,
  vaultFiles: new Map<string, VaultFile>([
    [
      '/Users/demo/Documents/ntag424.vault',
      {
        password: 'demo-password',
        entries: [
          {
            uid: REAL_UID,
            label: 'Demo tag',
            notes: '',
            createdAt: '2026-11-30T09:00:00.000Z',
            updatedAt: '2026-11-30T09:00:00.000Z',
            keys: [0, 1, 2, 3, 4].map((n) => ({
              id: `legacy-${n}`,
              keyNo: n,
              keyHex: '00'.repeat(16),
              version: 0,
              status: 'active' as KeyStatus,
              createdAt: '2026-11-30T09:00:00.000Z',
              note: 'factory', // FACTORY_NOTE: how the app files a factory key
            })),
          },
        ],
      },
    ],
  ]),
  vaultPath: '/Users/demo/Documents/ntag424.vault' as string | null,
  vaultOpen: null as VaultFile | null,
  autoLockMinutes: 15,
  logId: 0,
};

let currentPreset: DemoPreset = 'secure-link';

/** When the demo should lift the tag during a key change (see demoControls.liftTagDuringKeyChange). */
export type DemoLiftMoment = 'before-write' | 'after-write';
/** A one-shot simulated failure armed for the next key change of one key. */
let liftTag: { keyNo: number; moment: DemoLiftMoment } | null = null;

/** Password of the pre-made demo vault, shown in the UI in demo mode only. */
export const DEMO_VAULT_PASSWORD = 'demo-password';

// ---------------------------------------------------------------- helpers

function fail(code: AppError['code'], message: string, sw: number | null = null): never {
  const err: AppError = { code, message: sw !== null ? `${message} (SW ${sw.toString(16).toUpperCase().padStart(4, '0')})` : message, sw };
  throw err;
}

const delay = (ms: number) => new Promise((r) => setTimeout(r, ms));

function readers(): ReaderInfo[] {
  return [
    { name: PICC_READER, cardPresent: state.cardPresent, atr: state.cardPresent ? ATR : null },
    { name: SAM_READER, cardPresent: false, atr: null },
  ];
}

function status(): ReaderStatus {
  const present = state.connected === PICC_READER && state.cardPresent;
  return { readers: readers(), connected: state.connected, cardPresent: present, atr: present ? ATR : null };
}

function log(direction: 'out' | 'in', hex: string, label: string | null, sw: number | null = null, durationMs: number | null = null) {
  const e: ApduLogEntry = { id: ++state.logId, timestampMs: Date.now(), direction, hex, sw, label, durationMs };
  emit('apdu-log', e);
}

/** Logs one command/response pair. */
function exchange(cmd: string, resp: string, sw: number, label: string) {
  log('out', normalizeHex(cmd), label);
  // Same contract as the backend: response data in `hex`, status word in `sw`.
  log('in', normalizeHex(resp), label, sw, 3 + Math.random() * 12);
}

function wrap(ins: number, data: string): string {
  const d = normalizeHex(data);
  return `90${ins.toString(16).padStart(2, '0')}0000${d ? (d.length / 2).toString(16).padStart(2, '0') + d : ''}00`.toUpperCase();
}

function requireCard() {
  if (!state.connected) fail('reader', 'Not connected to a reader');
  if (!state.cardPresent) fail('reader', 'No card on the reader');
}

function requireSession(keyNo?: number): SessionInfo {
  if (!state.session) fail('input', 'This command needs an authenticated session');
  if (keyNo !== undefined && state.session.keyNo !== keyNo) {
    fail('card', `Permission denied: authenticate with key ${keyNo}`, 0x919d);
  }
  return state.session;
}

function tick() {
  if (state.session) state.session.cmdCtr += 1;
}

function uidBytes(): Uint8Array {
  return hexToBytes(REAL_UID);
}

function parseKeyHex(hex: string): Uint8Array {
  const h = normalizeHex(hex);
  if (!/^[0-9A-F]{32}$/.test(h)) fail('input', 'A key must be exactly 32 hex characters (16 bytes)');
  return hexToBytes(h);
}

function resolveKey(ref: KeyRef): Uint8Array {
  if (ref.kind === 'default') return new Uint8Array(16);
  if (ref.kind === 'hex') return parseKeyHex(ref.hex);
  return hexToBytes(vaultKey(ref.uid, ref.keyNo, ref.id).keyHex);
}

function sameKey(a: Uint8Array, b: Uint8Array) {
  return a.length === b.length && a.every((x, i) => x === b[i]);
}

function file(fileNo: number): MockFile {
  const f = state.files.get(fileNo);
  if (!f) fail('card', 'File not found', 0x91f0);
  return f;
}

function settingsOf(fileNo: number): FileSettings {
  const f = file(fileNo);
  const raw = encodeFileSettingsRaw(f.fileType, f.size, f.settings);
  return decodeFileSettings(fileNo, raw);
}

function canAccess(conds: AccessCond[]): boolean {
  if (conds.includes(FREE)) return true;
  return !!state.session && conds.includes(state.session.keyNo);
}

/** Static image with SDM mirroring applied, as a reader would see it. Bumps the counter. */
async function mirroredImage(fileNo: number): Promise<Uint8Array> {
  const f = file(fileNo);
  if (!f.settings.sdmEnabled || !f.settings.sdm) return f.data.slice();
  state.sdmCounter += 1;
  const tt = isTagTamper(currentPreset) ? ttMeasure() : null;
  return mirrorSdm(f.data, f.settings.sdm, uidBytes(), state.sdmCounter, (n) => state.keys[n]?.key ?? new Uint8Array(16), tt);
}

/** One Tag Tamper measurement (NT4H2421Tx §10.2): `TTPermStatus + TTCurrStatus` as ASCII; 'II' while the feature is off. */
function ttMeasure(): string {
  if (!state.tt.on) return 'II';
  const curr = state.tt.wireOpen ? 'O' : 'C';
  if (curr === 'O') state.tt.perm = 'O';
  return state.tt.perm + curr;
}

// ---------------------------------------------------------------- vault helpers

function requireVault(): VaultFile {
  if (!state.vaultOpen) fail('vault', 'The vault is locked');
  return state.vaultOpen;
}

function vaultStatus(): VaultStatus {
  return {
    path: state.vaultPath,
    exists: !!state.vaultPath && state.vaultFiles.has(state.vaultPath),
    unlocked: !!state.vaultOpen,
    entryCount: state.vaultOpen?.entries.length ?? 0,
    autoLockMinutes: state.autoLockMinutes,
  };
}

function toEntry(r: VaultRow): VaultEntry {
  return {
    uid: r.uid,
    label: r.label,
    notes: r.notes,
    createdAt: r.createdAt,
    updatedAt: r.updatedAt,
    keys: r.keys.map((k) => ({ id: k.id, keyNo: k.keyNo, version: k.version, status: k.status, createdAt: k.createdAt, note: k.note })),
  };
}

function vaultRow(uid: string): VaultRow {
  const v = requireVault();
  let row = v.entries.find((e) => e.uid === uid);
  if (!row) {
    row = { uid, label: '', notes: '', createdAt: now(), updatedAt: now(), keys: [] };
    v.entries.push(row);
  }
  return row;
}

function putKey(uid: string, keyNo: number, keyHex: string, version: number, status: KeyStatus, note: string | null): VaultRow {
  const row = vaultRow(uid);
  if (status === 'active') {
    for (const k of row.keys) if (k.keyNo === keyNo && k.status === 'active') k.status = 'retired';
  }
  row.keys.push({ id: bytesToHex(randomBytes(8)), keyNo, keyHex, version, status, createdAt: now(), note });
  row.updatedAt = now();
  return row;
}

/** A vault record: by id when given, else the active key, else the newest pending one. */
function vaultKey(uid: string, keyNo: number, id: string | null | undefined): VaultKeyRow {
  const v = requireVault();
  const row = v.entries.find((e) => e.uid === normalizeHex(uid));
  const keys = row?.keys.filter((k) => k.keyNo === keyNo) ?? [];
  const k = id
    ? keys.find((x) => x.id === id)
    : (keys.find((x) => x.status === 'active') ?? [...keys].reverse().find((x) => x.status === 'pending'));
  if (!k) fail('vault', id ? `Key record ${id} of key ${keyNo} is not in the vault entry for UID ${uid}` : `No active or pending key ${keyNo} stored for UID ${uid}`);
  return k;
}

// ---------------------------------------------------------------- tag pieces

function versionInfo(): VersionInfo {
  const uid = state.randomId ? null : REAL_UID;
  const raw = '04040230001105' + '04040201021105' + (uid ?? '00000000000000') + 'CF39D44982' + '2323';
  return {
    vendorId: 4,
    hwType: 4,
    hwSubType: isTagTamper(currentPreset) ? 8 : 2,
    hwMajor: 0x30,
    hwMinor: 0,
    hwStorageSize: 0x11,
    hwProtocol: 5,
    swType: 4,
    swSubType: 2,
    swMajor: 1,
    swMinor: 2,
    swStorageSize: 0x11,
    swProtocol: 5,
    uid,
    batchNo: 'CF39D44980',
    fabKey: 0x04,
    productionWeek: 23,
    productionYear: 2023,
    productName: isTagTamper(currentPreset) ? 'NTAG 424 DNA TagTamper' : 'NTAG 424 DNA',
    raw: isTagTamper(currentPreset) ? raw.slice(0, 4) + '08' + raw.slice(6) : raw,
  };
}

const ndefInfoFrom = ndefInfoFromFile;

function encodeRecords(records: NdefRecordInput[]): Uint8Array {
  try {
    return encodeNdefFile(records);
  } catch (e) {
    fail('input', e instanceof Error ? e.message : 'Invalid NDEF records');
  }
}

// ---------------------------------------------------------------- commands

type Args = Record<string, unknown>;
type Handler = (a: Args) => unknown | Promise<unknown>;

const str = (a: Args, k: string) => (typeof a[k] === 'string' ? (a[k] as string) : '');
const num = (a: Args, k: string) => (typeof a[k] === 'number' ? (a[k] as number) : NaN);

function checkFileNo(n: number) {
  if (![1, 2, 3].includes(n)) fail('input', `File ${n} does not exist on NTAG 424 DNA (files 1, 2, 3)`);
}

const handlers: Record<string, Handler> = {
  // reader
  reader_list: () => readers(),
  reader_status: () => status(),
  reader_connect: (a) => {
    const name = (a.name as string | null) ?? PICC_READER;
    if (!readers().some((r) => r.name === name)) fail('reader', `Reader not found: ${name}`);
    state.connected = name;
    state.session = null;
    const s = status();
    emit('reader-status', s);
    return s;
  },
  reader_disconnect: () => {
    state.connected = null;
    state.session = null;
    const s = status();
    emit('reader-status', s);
    return s;
  },

  // tag
  tag_info: (): TagInfo => {
    requireCard();
    const v = versionInfo();
    exchange('FFCA000000', state.randomId ? '08' + bytesToHex(randomBytes(3)) : REAL_UID, 0x9000, 'GetData UID');
    // In a session the app is selected already; GetVersion runs in MAC mode.
    if (state.session) tick();
    else exchange('00A4040007D276000085010100', '', 0x9000, 'ISOSelect NDEF app');
    exchange('9060000000', v.raw.slice(0, 14), 0x91af, 'GetVersion 1/3');
    exchange('90AF000000', v.raw.slice(14, 28), 0x91af, 'GetVersion 2/3');
    exchange('90AF000000', v.raw.slice(28), 0x9100, 'GetVersion 3/3');
    return {
      anticollisionUid: state.randomId ? '08' + bytesToHex(randomBytes(3)) : REAL_UID,
      ats: '0675778102',
      version: v,
      randomIdLikely: state.randomId,
      ndefAppSelected: true,
      cryptoMode: state.lrpKnown ? 'lrp' : null,
    };
  },
  auth: (a): SessionInfo => {
    requireCard();
    const keyNo = num(a, 'keyNo');
    if (!(keyNo >= 0 && keyNo <= 4)) fail('input', 'Key number must be between 0 and 4');
    const key = resolveKey(a.key as KeyRef);
    const k = keyNo.toString(16).padStart(2, '0');
    if (a.nonFirst) {
      const s = requireSession();
      exchange(wrap(0x77, k), bytesToHex(randomBytes(16)), 0x91af, 'AuthenticateNonFirst 1/2');
      if (!sameKey(key, state.keys[keyNo].key)) {
        state.session = null;
        exchange(wrap(0xaf, bytesToHex(randomBytes(32))), '', 0x91ae, 'AuthenticateNonFirst 2/2');
        fail('card', `Authentication with key ${keyNo} failed: wrong key`, 0x91ae);
      }
      exchange(wrap(0xaf, bytesToHex(randomBytes(32))), bytesToHex(randomBytes(16)), 0x9100, 'AuthenticateNonFirst 2/2');
      state.session = { ...s, keyNo };
      return { ...state.session };
    }
    state.session = null;
    const name = state.lrp ? 'AuthenticateLRPFirst' : 'AuthenticateEV2First';
    if (state.lrp && !state.lrpKnown) exchange(wrap(0x71, k + '00'), '', 0x919d, 'AuthenticateEV2First 1/2');
    if (state.lrp) {
      state.lrpKnown = true;
      exchange(wrap(0x71, k + '06020000000000'), '01' + bytesToHex(randomBytes(16)), 0x91af, `${name} 1/2`);
    } else exchange(wrap(0x71, k + '00'), bytesToHex(randomBytes(16)), 0x91af, `${name} 1/2`);
    if (!sameKey(key, state.keys[keyNo].key)) {
      exchange(wrap(0xaf, bytesToHex(randomBytes(32))), '', 0x91ae, `${name} 2/2`);
      fail('card', `Authentication with key ${keyNo} failed: wrong key`, 0x91ae);
    }
    exchange(wrap(0xaf, bytesToHex(randomBytes(32))), bytesToHex(randomBytes(32)), 0x9100, `${name} 2/2`);
    state.session = { keyNo, ti: bytesToHex(randomBytes(4)), cmdCtr: 0, mode: state.lrp ? 'lrp' : 'aes' };
    return { ...state.session };
  },
  auth_logout: () => {
    state.session = null;
  },
  session_info: () => (state.session ? { ...state.session } : null),
  tag_get_card_uid: () => {
    requireCard();
    requireSession();
    exchange(wrap(0x51, bytesToHex(randomBytes(8))), bytesToHex(randomBytes(24)), 0x9100, 'GetCardUID');
    tick();
    return REAL_UID;
  },
  originality_check: (): OriginalityResult => {
    requireCard();
    if (state.randomId && !state.session) {
      const sig = bytesToHex(randomBytes(56));
      exchange(wrap(0x3c, '00'), sig, 0x9100, 'Read_Sig');
      return { uid: '08' + bytesToHex(randomBytes(3)), signature: sig, valid: null, message: 'Random ID is enabled: signature read but not verified (it signs the real UID). Authenticate first to verify it.' };
    }
    const sig = bytesToHex(randomBytes(56));
    exchange(wrap(0x3c, '00'), sig, 0x9100, 'Read_Sig');
    if (state.session) tick();
    return { uid: REAL_UID, signature: sig, valid: true, message: 'Signature valid for the NXP originality key (simulated).' };
  },

  tt_get_status: (): TtStatus => {
    requireCard();
    if (!isTagTamper(currentPreset)) {
      exchange(wrap(0xf7, ''), '', 0x911c, 'GetTTStatus');
      fail('card', 'Command not supported (not a TagTamper tag)', 0x911c);
    }
    const k = state.tt.key;
    if (k === NEVER) {
      exchange(wrap(0xf7, ''), '', 0x919d, 'GetTTStatus');
      fail('card', 'Permission denied: TTStatusKey is set to no access', 0x919d);
    }
    if (k !== FREE && state.session?.keyNo !== k) {
      exchange(wrap(0xf7, ''), '', 0x91ae, 'GetTTStatus');
      fail('card', `Authentication error: GetTTStatus needs key ${k}`, 0x91ae);
    }
    const tt = ttMeasure();
    exchange(wrap(0xf7, ''), state.session ? bytesToHex(randomBytes(16)) + bytesToHex(randomBytes(8)) : bytesToHex(new TextEncoder().encode(tt)), 0x9100, 'GetTTStatus');
    if (state.session) tick();
    const st = (c: string) => (c === 'C' ? 'close' : c === 'O' ? 'open' : 'invalid') as TtStatus['perm'];
    return { perm: st(tt[0]), curr: st(tt[1]), raw: bytesToHex(new TextEncoder().encode(tt)) };
  },
  config_tag_tamper: (a) => {
    requireCard();
    const enable = !!a.enable;
    const key = num(a, 'statusKey');
    if (!(key <= 4 || key === FREE || key === NEVER)) fail('input', 'TTStatusKey must be a key 0-4, E (free) or F (no access)');
    if (enable && !((a.allow as string[] | null) ?? []).includes('tag_tamper')) fail('confirmation_required', 'Tag Tamper cannot be disabled once enabled. Not confirmed: nothing was sent.');
    requireSession(0);
    const cmd = wrap(0x5c, '07' + bytesToHex(randomBytes(16)) + bytesToHex(randomBytes(8)));
    if (!isTagTamper(currentPreset)) {
      exchange(cmd, '', 0x919e, 'SetConfiguration Tag Tamper');
      fail('card', 'Parameter error: option 07h needs an NTAG 424 DNA TagTamper', 0x919e);
    }
    exchange(cmd, bytesToHex(randomBytes(8)), 0x9100, 'SetConfiguration Tag Tamper');
    tick();
    if (enable) state.tt.on = true;
    state.tt.key = key;
  },

  // files
  file_get_settings: (a): FileSettings => {
    requireCard();
    const n = num(a, 'fileNo');
    checkFileNo(n);
    const s = settingsOf(n);
    exchange(wrap(0xf5, n.toString(16).padStart(2, '0')), s.raw, 0x9100, 'GetFileSettings');
    if (state.session) tick();
    return s;
  },
  file_read: async (a): Promise<FileData> => {
    requireCard();
    const n = num(a, 'fileNo');
    checkFileNo(n);
    const f = file(n);
    const offset = num(a, 'offset') || 0;
    let length = num(a, 'length') || 0;
    if (length === 0) length = f.size - offset;
    if (offset < 0 || offset + length > f.size) fail('card', 'Boundary error: read beyond the end of the file', 0x91be);
    const cmd = wrap(0xad, bytesToHex([n, ...leBytes(offset, 3), ...leBytes(length, 3)]));
    if (!canAccess([f.settings.access.read, f.settings.access.readWrite])) {
      exchange(cmd, '', 0x919d, 'ReadData');
      fail('card', 'Permission denied: the read access condition is not satisfied', 0x919d);
    }
    // Like the tag: SDM mirroring only outside a session (datasheet §9.3).
    const image = offset === 0 && !state.session ? await mirroredImage(n) : f.data;
    const data = image.slice(offset, offset + length);
    const free = f.settings.access.read === FREE || f.settings.access.readWrite === FREE;
    const used: CommMode = free && !state.session ? 'plain' : ((a.commMode as CommMode | null) ?? f.settings.commMode);
    exchange(cmd, bytesToHex(data), 0x9100, 'ReadData');
    if (state.session) tick();
    return { fileNo: n, offset, data: bytesToHex(data), ascii: bytesToAscii(data), commModeUsed: used };
  },
  file_write: (a) => {
    requireCard();
    const n = num(a, 'fileNo');
    checkFileNo(n);
    const f = file(n);
    const offset = num(a, 'offset') || 0;
    const hex = str(a, 'dataHex');
    if (!isHex(hex) || !hex.length) fail('input', 'Data must be non-empty hex');
    const data = hexToBytes(hex);
    if (offset < 0 || offset + data.length > f.size) fail('card', 'Boundary error: write beyond the end of the file', 0x91be);
    const cmd = wrap(0x8d, bytesToHex([n, ...leBytes(offset, 3), ...leBytes(data.length, 3), ...data]));
    if (!canAccess([f.settings.access.write, f.settings.access.readWrite])) {
      exchange(cmd, '', 0x919d, 'WriteData');
      fail('card', 'Permission denied: the write access condition is not satisfied', 0x919d);
    }
    f.data.set(data, offset);
    exchange(cmd, '', 0x9100, 'WriteData');
    if (state.session) tick();
  },
  file_change_settings: (a): FileSettings => {
    requireCard();
    const n = num(a, 'fileNo');
    checkFileNo(n);
    const input = a.input as FileSettingsInput;
    const allow = (a.allow as string[] | null) ?? [];
    if (needsLockForever(input) && !allow.includes('lock_forever')) {
      fail('confirmation_required', 'Setting Change access to Never is permanent. Not confirmed: nothing was sent.');
    }
    if (needsFreeChange(input) && !allow.includes('free_change')) {
      fail('confirmation_required', 'With Change access Free anyone can change or lock these settings. Not confirmed: nothing was sent.');
    }
    const enc = encodeChangeFileSettings(input);
    if (enc.errors.length) fail('input', enc.errors.join(' '));
    const f = file(n);
    const change = f.settings.access.change;
    const cmd = wrap(0x5f, n.toString(16).padStart(2, '0') + bytesToHex(randomBytes(Math.ceil((enc.hex.length / 2 + 1) / 16) * 16 + 8)));
    if (change === NEVER) {
      exchange(cmd, '', 0x919d, 'ChangeFileSettings');
      fail('card', 'Permission denied: the settings of this file are locked forever', 0x919d);
    }
    if (change !== FREE) {
      if (!state.session) fail('input', `ChangeFileSettings on file ${n} needs a session with key ${change}`);
      if (state.session.keyNo !== change) {
        exchange(cmd, '', 0x919d, 'ChangeFileSettings');
        fail('card', `Permission denied: authenticate with key ${change}`, 0x919d);
      }
    }
    const wasSdm = f.settings.sdmEnabled;
    f.settings = JSON.parse(JSON.stringify({ commMode: input.commMode, access: input.access, sdmEnabled: input.sdmEnabled, sdm: input.sdmEnabled ? input.sdm : null }));
    if (input.sdmEnabled && (!wasSdm || n === 2)) state.sdmCounter = 0;
    exchange(cmd, bytesToHex(randomBytes(8)), 0x9100, 'ChangeFileSettings');
    tick();
    return settingsOf(n);
  },
  file_get_counters: (a) => {
    requireCard();
    const n = num(a, 'fileNo');
    checkFileNo(n);
    const f = file(n);
    if (!f.settings.sdmEnabled || !f.settings.sdm) fail('card', 'Parameter error: SDM is not enabled on this file', 0x919e);
    const cmd = wrap(0xf6, n.toString(16).padStart(2, '0'));
    if (!canAccess([f.settings.sdm.ctrRet])) {
      exchange(cmd, '', 0x919d, 'GetFileCounters');
      fail('card', `Permission denied: needs key ${f.settings.sdm.ctrRet}`, 0x919d);
    }
    exchange(cmd, bytesToHex(randomBytes(16)), 0x9100, 'GetFileCounters');
    if (state.session) tick();
    return state.sdmCounter;
  },
  ndef_read: async (a): Promise<NdefReadInfo> => {
    requireCard();
    const f = file(2);
    if (!canAccess([f.settings.access.read, f.settings.access.readWrite])) fail('card', 'Permission denied: NDEF file is not freely readable', 0x919d);
    // Read like a phone: the tag mirrors SDM data only outside a session.
    const free = f.settings.access.read === FREE || f.settings.access.readWrite === FREE;
    const sessionDropped = !a.keepSession && !!state.session && f.settings.sdmEnabled && free;
    if (sessionDropped) {
      state.session = null;
      exchange('00A4040007D276000085010100', '', 0x9000, 'ISOSelectFile NDEF application');
    }
    const image = state.session ? f.data.slice() : await mirroredImage(2);
    const nlen = (image[0] << 8) | image[1];
    exchange('00A4000C02E10400', '', 0x9000, 'ISOSelect NDEF file');
    exchange('00B0000002', bytesToHex(image.slice(0, 2)), 0x9000, 'ISOReadBinary NLEN');
    exchange(`00B00002${Math.min(nlen, 255).toString(16).padStart(2, '0')}`, bytesToHex(image.slice(2, 2 + nlen)), 0x9000, 'ISOReadBinary');
    return { ...ndefInfoFrom(image), sessionDropped };
  },
  ndef_write: (a): NdefInfo => {
    requireCard();
    const fileBytes = encodeRecords((a.records as NdefRecordInput[]) ?? []);
    const f = file(2);
    if (fileBytes.length > f.size) fail('input', `NDEF message too large: ${fileBytes.length} bytes, file holds ${f.size}`);
    if (!canAccess([f.settings.access.write, f.settings.access.readWrite])) {
      // Like the tag: a locked (never) or key-protected file refuses the write.
      exchange(wrap(0x8d, '02000000020000' + '0000'), '', 0x919d, 'WriteData NLEN=0');
      fail('card', 'Permission denied: the NDEF file is not writable with the current session', 0x919d);
    }
    f.data.set([0, 0], 0);
    exchange(wrap(0x8d, '02000000020000' + '0000'), '', 0x9100, 'WriteData NLEN=0');
    f.data.set(fileBytes.slice(2), 2);
    exchange(wrap(0x8d, bytesToHex([2, 2, 0, 0, ...leBytes(fileBytes.length - 2, 3), ...fileBytes.slice(2)])), '', 0x9100, 'WriteData body');
    f.data.set(fileBytes.slice(0, 2), 0);
    exchange(wrap(0x8d, '02000000020000' + bytesToHex(fileBytes.slice(0, 2))), '', 0x9100, 'WriteData NLEN');
    return ndefInfoFrom(f.data);
  },

  // keys
  key_get_version: (a) => {
    requireCard();
    const n = num(a, 'keyNo');
    if (!(n >= 0 && n <= 4)) fail('card', 'No such key', 0x9140);
    exchange(wrap(0x64, n.toString(16).padStart(2, '0')), state.keys[n].version.toString(16).padStart(2, '0'), 0x9100, 'GetKeyVersion');
    if (state.session) tick();
    return state.keys[n].version;
  },
  key_generate: () => bytesToHex(randomBytes(16)),
  key_change: (a): ChangeKeyResult => {
    requireCard();
    const req = a.req as ChangeKeyRequest;
    const allow = (a.allow as string[] | null) ?? [];
    const verify = a.verify !== false;
    const n = req.keyNo;
    if (!(n >= 0 && n <= 4)) fail('input', 'Key number must be between 0 and 4');
    if (!(req.newKeyVersion >= 0 && req.newKeyVersion <= 255)) fail('input', 'Key version must be between 0 and 255');
    if (req.masterKey) {
      handlers.auth({ keyNo: 0, key: req.masterKey });
    }
    requireSession(0);
    const newKey = req.newKey.kind === 'random' ? randomBytes(16) : parseKeyHex(req.newKey.hex);
    if (n !== 0) {
      if (!req.oldKey) fail('input', `The current value of key ${n} is required`);
      const old = resolveKey(req.oldKey);
      if (!sameKey(old, state.keys[n].key)) {
        exchange(wrap(0xc4, n.toString(16).padStart(2, '0') + bytesToHex(randomBytes(40))), '', 0x911e, 'ChangeKey');
        state.session = null;
        fail('card', `Integrity error: the old value of key ${n} is wrong`, 0x911e);
      }
    }
    const saved = !!state.vaultOpen;
    let pendingId: string | null = null;
    if (saved) {
      const row = putKey(REAL_UID, n, bytesToHex(newKey), req.newKeyVersion, 'pending', req.note);
      pendingId = row.keys[row.keys.length - 1].id;
    } else if (!allow.includes('no_backup')) {
      fail('confirmation_required', 'The vault is locked, so the new key cannot be backed up before it is written. Not confirmed: nothing was sent.');
    }
    // Demo failure: the tag leaves the reader after the new key was saved, before or after ChangeKey.
    const lift = liftTag?.keyNo === n ? liftTag.moment : null;
    if (lift) liftTag = null;
    if (lift === 'before-write') {
      demoControls.setCardPresent(false);
      fail('reader', `The tag was removed from the reader.${saved ? ' The new key stays in the vault as pending.' : ''}`);
    }
    exchange(wrap(0xc4, n.toString(16).padStart(2, '0') + bytesToHex(randomBytes(40))), n === 0 ? '' : bytesToHex(randomBytes(8)), 0x9100, 'ChangeKey');
    state.keys[n] = { key: newKey, version: req.newKeyVersion };
    if (n === 0 || verify) state.session = null;
    else tick();
    if (lift === 'after-write') demoControls.setCardPresent(false);
    let verified = false;
    if (verify) {
      try {
        handlers.auth({ keyNo: n, key: { kind: 'hex', hex: bytesToHex(newKey) } });
        verified = true;
      } catch {
        verified = false;
      }
    }
    const accepted = verified || !verify;
    if (saved && accepted) {
      const row = vaultRow(REAL_UID);
      for (const k of row.keys) if (k.keyNo === n && k.status === 'active') k.status = 'retired';
      const pending = [...row.keys].reverse().find((k) => k.keyNo === n && k.status === 'pending');
      if (pending) pending.status = 'active';
      row.updatedAt = now();
    }
    return {
      keyNo: n,
      newKeyVersion: req.newKeyVersion,
      savedToVault: saved,
      verified,
      uid: REAL_UID,
      pendingKeyId: saved && !accepted ? pendingId : null,
      ...(req.newKey.kind === 'random' && !saved ? { newKeyHex: bytesToHex(newKey) } : {}),
      message: !verify
        ? `Key ${n} changed; the tag accepted it, not verified by authenticating.`
        : verified
        ? `Key ${n} changed and verified by authenticating with the new key.`
        : `Key ${n} was sent but authentication with the new key failed. The pending vault entry was kept.`,
    };
  },

  // configuration
  config_set_random_id: (a) => {
    requireCard();
    if (!((a.allow as string[] | null) ?? []).includes('random_id')) fail('confirmation_required', 'Random ID cannot be disabled once enabled. Not confirmed: nothing was sent.');
    requireSession(0);
    exchange(wrap(0x5c, '00' + bytesToHex(randomBytes(24))), bytesToHex(randomBytes(8)), 0x9100, 'SetConfiguration');
    tick();
    state.randomId = true;
  },
  config_enable_lrp: (a) => {
    requireCard();
    if (!((a.allow as string[] | null) ?? []).includes('lrp')) fail('confirmation_required', 'LRP mode cannot be disabled. Not confirmed: nothing was sent.');
    requireSession(0);
    exchange(wrap(0x5c, '05' + bytesToHex(randomBytes(24))), bytesToHex(randomBytes(8)), 0x9100, 'SetConfiguration');
    state.lrp = true;
    state.lrpKnown = true;
    state.session = null;
  },
  config_failed_ctr: (a) => {
    requireCard();
    const enabled = !!a.enabled;
    const limit = num(a, 'limit');
    const decrement = num(a, 'decrement');
    if (!(limit >= (enabled ? 1 : 0) && limit <= 0xffff) || !(decrement >= 0 && decrement <= 0xffff)) fail('input', 'Limit must be 1..65535 and decrement 0..65535');
    if (enabled && (limit < 10 || decrement === 0) && !((a.allow as string[] | null) ?? []).includes('key_lockout')) {
      fail('confirmation_required', 'With this limit or decrement a few failed authentications can block key 0 permanently. Not confirmed: nothing was sent.');
    }
    requireSession(0);
    exchange(wrap(0x5c, '0A' + bytesToHex(randomBytes(16))), bytesToHex(randomBytes(8)), 0x9100, 'SetConfiguration');
    tick();
    state.failedCtr = { enabled, limit, decrement };
  },

  config_set: (a) => {
    requireCard();
    const option = num(a, 'option');
    const data = hexToBytes(normalizeHex(str(a, 'dataHex')));
    const allow = (a.allow as string[] | null) ?? [];
    const need = (ack: string, msg: string) => {
      if (!allow.includes(ack)) fail('confirmation_required', `${msg} Not confirmed: nothing was sent.`);
    };
    if (option === 0x00 && (data[0] ?? 0) & 0x02) need('random_id', 'Random ID cannot be disabled once enabled.');
    if (option === 0x07 && (data[0] ?? 0) & 0x01) need('tag_tamper', 'Tag Tamper cannot be disabled once enabled.');
    const lrp = option === 0x05 && !!((data[4] ?? 0) & 0x02);
    if (lrp && !state.lrp) need('lrp', 'LRP mode cannot be disabled.');
    if (option === 0x0a && data.length === 5 && data[0] & 1) {
      const limit = data[1] | (data[2] << 8);
      const decr = data[3] | (data[4] << 8);
      if (limit < 10 || decr === 0) need('key_lockout', 'With this limit or decrement a few failed authentications can block key 0 permanently.');
    }
    if (!data.length) fail('input', 'SetConfiguration needs option data');
    requireSession(0);
    exchange(wrap(0x5c, option.toString(16).padStart(2, '0') + bytesToHex(randomBytes(Math.ceil((data.length + 1) / 16) * 16 + 8))), bytesToHex(randomBytes(8)), 0x9100, `SetConfiguration ${option.toString(16).padStart(2, '0').toUpperCase()}`);
    tick();
    if (option === 0x00 && data[0] & 0x02) state.randomId = true;
    if (option === 0x07 && data.length === 2 && isTagTamper(currentPreset)) {
      if (data[0] & 1) state.tt.on = true;
      state.tt.key = data[1];
    }
    if (option === 0x0a && data.length === 5) state.failedCtr = { enabled: !!(data[0] & 1), limit: data[1] | (data[2] << 8), decrement: data[3] | (data[4] << 8) };
    if (lrp && !state.lrp) {
      state.lrp = true;
      state.lrpKnown = true;
      state.session = null;
    }
  },
  file_change_settings_raw: (a): FileSettings => {
    requireCard();
    const n = num(a, 'fileNo');
    checkFileNo(n);
    const d = hexToBytes(normalizeHex(str(a, 'dataHex')));
    if (d.length < 3) fail('input', 'ChangeFileSettings data needs at least FileOption and AccessRights (3 bytes)');
    const allow = (a.allow as string[] | null) ?? [];
    const access = { readWrite: d[1] >> 4, change: d[1] & 15, read: d[2] >> 4, write: d[2] & 15 };
    if (access.change === NEVER && !allow.includes('lock_forever')) fail('confirmation_required', 'Setting Change access to Never is permanent. Not confirmed: nothing was sent.');
    if (access.change === FREE && !allow.includes('free_change')) fail('confirmation_required', 'With Change access Free anyone can change or lock these settings. Not confirmed: nothing was sent.');
    const f = file(n);
    const change = f.settings.access.change;
    const cmd = wrap(0x5f, n.toString(16).padStart(2, '0') + bytesToHex(d));
    if (change === NEVER || (change !== FREE && state.session?.keyNo !== change)) {
      exchange(cmd, '', 0x919d, 'ChangeFileSettings (raw)');
      fail('card', 'Permission denied', 0x919d);
    }
    const cm = d[0] & 3;
    const sdmEnabled = !!(d[0] & 0x40);
    f.settings = { ...f.settings, commMode: cm === 3 ? 'full' : cm === 1 ? 'mac' : 'plain', access, sdmEnabled, sdm: sdmEnabled ? f.settings.sdm : null };
    exchange(cmd, bytesToHex(randomBytes(8)), 0x9100, 'ChangeFileSettings (raw)');
    if (state.session) tick();
    return settingsOf(n);
  },

  // SUN
  sun_build_template: (a) => buildSunTemplate(a.input as SunTemplateInput),
  file_settings_encode: (a) => {
    const e = encodeChangeFileSettings(a.input as FileSettingsInput);
    if (e.errors.length) fail('input', e.errors[0]);
    return e.hex;
  },
  sun_verify: async (a) => {
    const input = a.input as SunVerifyInput;
    const meta = input.metaReadKey ? resolveKey(input.metaReadKey) : null;
    const fk = input.fileReadKey ? resolveKey(input.fileReadKey) : null;
    return verifySun(input.url, input.sdm, meta, fk, input.lastCounter);
  },

  // console
  apdu_raw: (a): RawApduResult => {
    requireCard();
    const hex = normalizeHex(str(a, 'hex'));
    if (!isHex(hex) || hex.length < 8) fail('input', 'The APDU must be at least 4 bytes of hex');
    const b = hexToBytes(hex);
    if (b[0] === 0x90 && [0xc4, 0x5f, 0x5c].includes(b[1]) && !((a.allow as string[] | null) ?? []).includes('raw_risk')) {
      fail('confirmation_required', 'This command can permanently change the tag. Not confirmed: nothing was sent.');
    }
    const dropped = b[0] !== 0xff && !!state.session;
    if (dropped) state.session = null;
    let data = '';
    let sw = 0x6d00;
    const v = versionInfo().raw;
    if (b[0] === 0x90 && b[1] === 0x60) {
      data = v.slice(0, 14);
      sw = 0x91af;
      state.versionFrame = 1;
    } else if (b[0] === 0x90 && b[1] === 0xaf && state.versionFrame > 0) {
      data = state.versionFrame === 1 ? v.slice(14, 28) : v.slice(28);
      sw = state.versionFrame === 1 ? 0x91af : 0x9100;
      state.versionFrame = state.versionFrame === 1 ? 2 : 0;
    } else if (b[0] === 0x00 && b[1] === 0xa4) {
      sw = 0x9000;
    } else if (b[0] === 0xff && b[1] === 0xca) {
      data = REAL_UID;
      sw = 0x9000;
    } else if (b[0] === 0x90 && b[1] === 0xf5 && b.length >= 6) {
      const n = b[5];
      if ([1, 2, 3].includes(n)) {
        data = settingsOf(n).raw;
        sw = 0x9100;
      } else sw = 0x91f0;
    } else if (b[0] === 0x90 && b[1] === 0x64 && b.length >= 6) {
      const n = b[5];
      if (n <= 4) {
        data = state.keys[n].version.toString(16).padStart(2, '0');
        sw = 0x9100;
      } else sw = 0x9140;
    } else if (b[0] === 0x90) {
      sw = 0x911c;
    }
    exchange(hex, data, sw, 'Raw APDU');
    return { data: data.toUpperCase(), sw, sessionDropped: dropped };
  },

  native_in_session: (a): RawApduResult => {
    requireCard();
    const s = requireSession();
    const code = num(a, 'cmd');
    if ([0xc4, 0x5f, 0x5c].includes(code) && !((a.allow as string[] | null) ?? []).includes('raw_risk')) {
      fail('confirmation_required', 'This command can permanently change the tag. Not confirmed: nothing was sent.');
    }
    const header = normalizeHex(str(a, 'headerHex'));
    const data = normalizeHex(str(a, 'dataHex'));
    let out = '';
    if (code === 0x60) out = versionInfo().raw;
    else if (code === 0x51) out = REAL_UID;
    else if (code === 0x64) out = state.keys[parseInt(header.slice(0, 2) || '0', 16)]?.version.toString(16).padStart(2, '0') ?? '';
    else if (code === 0xf5) out = settingsOf(parseInt(header.slice(0, 2) || '2', 16)).raw;
    exchange(wrap(code, header + data + (a.mode === 'plain' ? '' : bytesToHex(randomBytes(8)))), out + (a.mode === 'plain' ? '' : bytesToHex(randomBytes(8))), 0x9100, `Native ${code.toString(16).padStart(2, '0').toUpperCase()} in session`);
    tick();
    if (code === 0xc4 && parseInt(header.slice(0, 2) || 'ff', 16) === s.keyNo) {
      state.session = null;
      return { data: '', sw: 0x9100, sessionDropped: true };
    }
    return { data: out.toUpperCase(), sw: 0x9100, sessionDropped: false };
  },

  // vault
  vault_status: () => vaultStatus(),
  vault_set_auto_lock: (a) => {
    state.autoLockMinutes = Math.max(0, num(a, 'minutes'));
    return vaultStatus();
  },
  vault_create: (a) => {
    const path = str(a, 'path');
    const password = str(a, 'password');
    if (!path) fail('input', 'A file path is required');
    if (!password) fail('input', 'The password must not be empty');
    if (state.vaultFiles.has(path)) fail('vault', 'A vault already exists at this path');
    const vf: VaultFile = { password, entries: [] };
    state.vaultFiles.set(path, vf);
    state.vaultPath = path;
    state.vaultOpen = vf;
    return vaultStatus();
  },
  vault_open: (a) => {
    const path = str(a, 'path');
    const vf = state.vaultFiles.get(path);
    if (!vf) fail('io', `File not found: ${path}`);
    if (vf.password !== str(a, 'password')) fail('vault', 'Wrong password or damaged vault');
    state.vaultPath = path;
    state.vaultOpen = vf;
    return vaultStatus();
  },
  vault_lock: () => {
    state.vaultOpen = null;
    return vaultStatus();
  },
  vault_list: () => requireVault().entries.map(toEntry),
  vault_reveal_key: (a) => vaultKey(str(a, 'uid'), num(a, 'keyNo'), (a.id as string | null) ?? null).keyHex,
  vault_set_key_status: (a) => {
    const uid = normalizeHex(str(a, 'uid'));
    const n = num(a, 'keyNo');
    const k = vaultKey(uid, n, str(a, 'id'));
    const status = a.status as KeyStatus;
    const row = vaultRow(uid);
    if (k.status !== status) {
      if (status === 'active') for (const x of row.keys) if (x !== k && x.keyNo === n && x.status === 'active') x.status = 'retired';
      k.status = status;
      row.updatedAt = now();
    }
    return toEntry(row);
  },
  vault_put_key: (a) => {
    const uid = normalizeHex(str(a, 'uid'));
    if (!/^[0-9A-F]{14}$/.test(uid)) fail('input', 'The UID must be 7 bytes (14 hex characters)');
    const keyHex = bytesToHex(parseKeyHex(str(a, 'keyHex')));
    const n = num(a, 'keyNo');
    if (!(n >= 0 && n <= 4)) fail('input', 'Key number must be between 0 and 4');
    const status = (a.status as KeyStatus) ?? 'active';
    return toEntry(putKey(uid, n, keyHex, num(a, 'version') || 0, status, (a.note as string | null) ?? null));
  },
  vault_set_label: (a) => {
    const row = vaultRow(normalizeHex(str(a, 'uid')));
    row.label = str(a, 'label');
    row.notes = str(a, 'notes');
    row.updatedAt = now();
    return toEntry(row);
  },
  vault_change_password: (a) => {
    const v = requireVault();
    if (v.password !== str(a, 'oldPassword')) fail('vault', 'The current password is wrong');
    const np = str(a, 'newPassword');
    if (!np) fail('input', 'The password must not be empty');
    v.password = np;
    return vaultStatus();
  },
  vault_backup: (a) => {
    const v = requireVault();
    const dest = str(a, 'destPath');
    if (!dest) fail('input', 'A destination path is required');
    if (dest === state.vaultPath) fail('input', 'The backup must not overwrite the vault itself');
    state.vaultFiles.set(dest, JSON.parse(JSON.stringify(v)) as VaultFile);
  },
};

/** Dispatches a command to the simulated backend. Rejects with an {@link AppError}. */
export async function mockInvoke<T>(cmd: string, args: Args): Promise<T> {
  const h = handlers[cmd];
  if (!h) fail('io', `Unknown command: ${cmd}`);
  await delay(cmd.startsWith('vault_') || cmd.startsWith('sun_') ? 30 : 60 + Math.random() * 90);
  if (failNext.delete(cmd)) {
    state.session = null;
    fail('reader', 'The connection to the tag was lost (simulated)');
  }
  return (await h(args)) as T;
}

// ---------------------------------------------------------------- demo controls

/** Commands whose next call fails as if the tag moved away (see demoControls.failNext). */
const failNext = new Set<string>();

/** Controls exposed to the UI in demo mode only. */
export const demoControls = {
  /** Whether the simulated tag is on the reader. */
  cardPresent: () => state.cardPresent,
  /** Simulates removing or placing the tag. */
  setCardPresent(present: boolean) {
    state.cardPresent = present;
    if (!present) state.session = null;
    emit('reader-status', status());
  },
  /** Simulates a phone tapping the tag: returns the mirrored NDEF URL. */
  async tap(): Promise<string | null> {
    const info = ndefInfoFrom(await mirroredImage(2));
    return info.records.find((r) => r.uri)?.uri ?? null;
  },
  /**
   * Arms a one-shot simulated failure: during the next key change of `keyNo`
   * the tag leaves the reader, either before ChangeKey ('before-write': the tag
   * keeps the old key) or right after it ('after-write': the tag holds the new
   * key but it cannot be verified). The new key is saved as pending first, as
   * the backend does. `null` disarms it. Put the tag back with setCardPresent(true).
   */
  liftTagDuringKeyChange(keyNo: number | null, moment: DemoLiftMoment = 'before-write') {
    liftTag = keyNo === null ? null : { keyNo, moment };
  },
  /**
   * Makes the next call of `cmd` (e.g. 'file_change_settings') fail as if the tag
   * moved away, before the command reaches the simulated tag. For checking recovery messages.
   */
  failNext(cmd: string) {
    failNext.add(cmd);
  },
  /** Current simulated SDM read counter (the tap counter). */
  counter: () => state.sdmCounter,
  /** Current demo preset. */
  preset: () => currentPreset,
  /**
   * Simulates swapping the tag for one in another state: removes the tag,
   * rebuilds it from the preset (keys, link file, counter) and places it back.
   * For presets with own keys, the demo vault entry gets the new keys as active;
   * for factory-key presets the saved keys are retired (the tag has factory keys again).
   */
  loadPreset(preset: DemoPreset) {
    demoControls.setCardPresent(false);
    currentPreset = preset;
    const own = preset === 'protected' || preset === 'locked';
    state.keys = Array.from({ length: 5 }, () => ({ key: own ? randomBytes(16) : new Uint8Array(16), version: own ? 1 : 0 }));
    state.files = initialFiles(preset);
    state.sdmCounter = preset === 'blank' || preset === 'simple-link' ? 0 : 6;
    state.randomId = false;
    state.lrp = false;
    state.lrpKnown = false;
    state.failedCtr = { enabled: false, limit: 1000, decrement: 10 };
    state.tt = preset === 'tag-tamper-open' ? { on: true, key: FREE, wireOpen: true, perm: 'O' } : { on: false, key: FREE, wireOpen: false, perm: 'C' };
    const vault = state.vaultFiles.get('/Users/demo/Documents/ntag424.vault');
    const row = vault?.entries.find((e) => e.uid === REAL_UID);
    if (row) {
      for (const k of row.keys) if (k.status === 'active' || k.status === 'pending') k.status = 'retired';
      if (own) {
        state.keys.forEach((k, n) =>
          row.keys.push({ id: bytesToHex(randomBytes(8)), keyNo: n, keyHex: bytesToHex(k.key), version: k.version, status: 'active', createdAt: now(), note: 'Demo key' }),
        );
      }
      row.updatedAt = now();
    }
    setTimeout(() => demoControls.setCardPresent(true), 400);
  },
};
