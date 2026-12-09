// Client-side encoding, decoding and comparison of NTAG 424 DNA file settings.
// Mirrors the layout of ChangeFileSettings (NT4H2421Gx datasheet, Table 69) and
// GetFileSettings (Table 73). Used for live previews and diffs in the UI and by
// the browser demo mock. The Rust core remains the authority for what is sent.

import type { AccessCond, AccessRights, CommMode, FileSettings, FileSettingsInput, SdmSettings } from './types';
import { byteHex, bytesToHex, hexToBytes, leBytes, readLe } from './hex';

/** Access condition value for "free access". */
export const FREE: AccessCond = 0xe;
/** Access condition value for "no access". */
export const NEVER: AccessCond = 0xf;

/** All selectable access conditions, in display order. */
export const ACCESS_CHOICES: AccessCond[] = [0, 1, 2, 3, 4, FREE, NEVER];

/** Short label for an access condition: `Key 2`, `Free`, `Never`. */
export function accessLabel(c: AccessCond): string {
  if (c === FREE) return 'Anyone';
  if (c === NEVER) return 'Never';
  if (c >= 0 && c <= 4) return `Key ${c}`;
  return `RFU ${c.toString(16).toUpperCase()}h`;
}

/** Nibble notation used in the datasheet: `0`..`4`, `E`, `F`. */
export function accessNibble(c: AccessCond): string {
  return c.toString(16).toUpperCase();
}

/** Human label for a communication mode. */
export function commModeLabel(m: CommMode): string {
  return m === 'plain' ? 'Plain' : m === 'mac' ? 'MAC' : 'Full (encrypted)';
}

/** CommMode bits 1..0 of FileOption. */
export function commModeBits(m: CommMode): number {
  return m === 'plain' ? 0 : m === 'mac' ? 1 : 3;
}

/** Decodes CommMode bits 1..0 of FileOption (`X0b` = Plain). */
export function commModeFromBits(b: number): CommMode {
  const v = b & 3;
  return v === 1 ? 'mac' : v === 3 ? 'full' : 'plain';
}

/** 16-bit AccessRights value: `Read<<12 | Write<<8 | ReadWrite<<4 | Change`. */
export function accessValue(a: AccessRights): number {
  return ((a.read & 0xf) << 12) | ((a.write & 0xf) << 8) | ((a.readWrite & 0xf) << 4) | (a.change & 0xf);
}

/** Inverse of {@link accessValue}. */
export function accessFromValue(v: number): AccessRights {
  return { read: (v >> 12) & 0xf, write: (v >> 8) & 0xf, readWrite: (v >> 4) & 0xf, change: v & 0xf };
}

/** SDMOptions byte from decoded settings. */
export function sdmOptionsByte(s: SdmSettings): number {
  return (
    (s.uidMirror ? 0x80 : 0) |
    (s.readCtrMirror ? 0x40 : 0) |
    (s.readCtrLimitEnabled ? 0x20 : 0) |
    (s.encFileData ? 0x10 : 0) |
    (s.ttStatus ? 0x08 : 0) |
    (s.asciiEncoding ? 0x01 : 0)
  );
}

/** Which optional SDM offset fields are present for the given settings (datasheet conditions). */
export function sdmFieldPresence(s: SdmSettings) {
  const metaPlain = s.metaRead === FREE;
  const metaEnc = s.metaRead >= 0 && s.metaRead <= 4;
  const fileReadOn = s.fileRead !== NEVER;
  return {
    uidOffset: s.uidMirror && metaPlain,
    readCtrOffset: s.readCtrMirror && metaPlain,
    piccDataOffset: metaEnc,
    ttStatusOffset: !!s.ttStatus,
    macInputOffset: fileReadOn,
    encOffset: fileReadOn && s.encFileData,
    encLength: fileReadOn && s.encFileData,
    macOffset: fileReadOn,
    readCtrLimit: s.readCtrLimitEnabled,
  };
}

/** One labelled field of an encoded settings blob. */
export interface EncodedField {
  key: string;
  label: string;
  hex: string;
  /** Human-readable value for the diff table. */
  display: string;
}

/** Result of encoding a settings input. */
export interface EncodedSettings {
  fields: EncodedField[];
  hex: string;
  errors: string[];
}

/** Ordered SDM offset fields with their labels. */
export const SDM_OFFSET_FIELDS = [
  ['uidOffset', 'UIDOffset'],
  ['readCtrOffset', 'SDMReadCtrOffset'],
  ['piccDataOffset', 'PICCDataOffset'],
  ['ttStatusOffset', 'TTStatusOffset'],
  ['macInputOffset', 'SDMMACInputOffset'],
  ['encOffset', 'SDMENCOffset'],
  ['encLength', 'SDMENCLength'],
  ['macOffset', 'SDMMACOffset'],
  ['readCtrLimit', 'SDMReadCtrLimit'],
] as const;

/** Key of an optional 3-byte SDM field. */
export type SdmOffsetKey = (typeof SDM_OFFSET_FIELDS)[number][0];

function sdmFlagsDisplay(s: SdmSettings): string {
  const f: string[] = [];
  if (s.uidMirror) f.push('UID');
  if (s.readCtrMirror) f.push('ReadCtr');
  if (s.readCtrLimitEnabled) f.push('CtrLimit');
  if (s.encFileData) f.push('ENCFileData');
  if (s.ttStatus) f.push('TTStatus');
  if (s.asciiEncoding) f.push('ASCII');
  return f.length ? f.join(', ') : 'none';
}

/**
 * Browser demo only (the simulated tag in mock.ts). The real app never shows
 * bytes from this function: it asks the Rust encoder (`file_settings_encode`,
 * see encodedSettings.ts).
 *
 * Encodes the command data of ChangeFileSettings (without FileNo):
 * `FileOption || AccessRights || [SDMOptions || SDMAccessRights || offsets…]`.
 */
export function encodeChangeFileSettings(input: FileSettingsInput): EncodedSettings {
  const fields: EncodedField[] = [];
  const errors: string[] = [];
  const fileOption = (input.sdmEnabled ? 0x40 : 0) | commModeBits(input.commMode);
  fields.push({
    key: 'fileOption',
    label: 'FileOption',
    hex: byteHex(fileOption),
    display: `${commModeLabel(input.commMode)}, SDM ${input.sdmEnabled ? 'on' : 'off'}`,
  });
  const av = accessValue(input.access);
  fields.push({
    key: 'access',
    label: 'AccessRights',
    hex: bytesToHex(leBytes(av, 2)),
    display: `R ${accessNibble(input.access.read)} · W ${accessNibble(input.access.write)} · RW ${accessNibble(input.access.readWrite)} · Ch ${accessNibble(input.access.change)}`,
  });
  if (input.sdmEnabled) {
    const s = input.sdm;
    if (!s) {
      errors.push('SDM is enabled but no SDM settings were given.');
    } else {
      fields.push({ key: 'sdmOptions', label: 'SDMOptions', hex: byteHex(sdmOptionsByte(s)), display: sdmFlagsDisplay(s) });
      const sar = ((s.metaRead & 0xf) << 12) | ((s.fileRead & 0xf) << 8) | (0xf << 4) | (s.ctrRet & 0xf);
      fields.push({
        key: 'sdmAccess',
        label: 'SDMAccessRights',
        hex: bytesToHex(leBytes(sar, 2)),
        display: `MetaRead ${accessNibble(s.metaRead)} · FileRead ${accessNibble(s.fileRead)} · CtrRet ${accessNibble(s.ctrRet)}`,
      });
      const presence = sdmFieldPresence(s);
      for (const [key, label] of SDM_OFFSET_FIELDS) {
        if (!presence[key]) continue;
        const v = s[key];
        if (v === null || v === undefined || !Number.isInteger(v) || v < 0 || v > 0xffffff) {
          errors.push(`${label} is required by these SDM options.`);
          fields.push({ key, label, hex: '??????', display: 'missing' });
        } else {
          fields.push({ key, label, hex: bytesToHex(leBytes(v, 3)), display: `${v} (0x${v.toString(16).toUpperCase()})` });
        }
      }
    }
  }
  return { fields, hex: fields.map((f) => f.hex).join(''), errors };
}

/** Settings as read back from the tag, turned into an editable input. */
export function settingsToInput(fs: FileSettings): FileSettingsInput {
  return {
    commMode: fs.commMode,
    access: { ...fs.access },
    sdmEnabled: fs.sdmEnabled,
    sdm: fs.sdm ? { ...fs.sdm } : null,
  };
}

/** Default SDM settings used when SDM is switched on in an editor. */
export function defaultSdm(): SdmSettings {
  return {
    uidMirror: true,
    readCtrMirror: true,
    readCtrLimitEnabled: false,
    encFileData: false,
    asciiEncoding: true,
    metaRead: 0,
    fileRead: 0,
    ctrRet: FREE,
    uidOffset: null,
    readCtrOffset: null,
    piccDataOffset: 32,
    macInputOffset: 67,
    encOffset: null,
    encLength: null,
    macOffset: 67,
    readCtrLimit: null,
  };
}

/**
 * Decodes a GetFileSettings response
 * (`FileType || FileOption || AccessRights || FileSize || [SDM…]`).
 */
export function decodeFileSettings(fileNo: number, rawHex: string): FileSettings {
  const b = hexToBytes(rawHex);
  if (b.length < 7) throw new Error('File settings response too short');
  const fileOption = b[1];
  const sdmEnabled = (fileOption & 0x40) !== 0;
  let sdm: SdmSettings | null = null;
  if (sdmEnabled) {
    let p = 7;
    const opt = b[p++];
    const sar = readLe(b, p, 2);
    p += 2;
    sdm = {
      uidMirror: (opt & 0x80) !== 0,
      readCtrMirror: (opt & 0x40) !== 0,
      readCtrLimitEnabled: (opt & 0x20) !== 0,
      encFileData: (opt & 0x10) !== 0,
      ttStatus: (opt & 0x08) !== 0,
      asciiEncoding: (opt & 0x01) !== 0,
      metaRead: (sar >> 12) & 0xf,
      fileRead: (sar >> 8) & 0xf,
      ctrRet: sar & 0xf,
      uidOffset: null,
      readCtrOffset: null,
      piccDataOffset: null,
      ttStatusOffset: null,
      macInputOffset: null,
      encOffset: null,
      encLength: null,
      macOffset: null,
      readCtrLimit: null,
    };
    const presence = sdmFieldPresence(sdm);
    for (const [key] of SDM_OFFSET_FIELDS) {
      if (!presence[key]) continue;
      if (p + 3 > b.length) throw new Error('File settings response truncated');
      sdm[key] = readLe(b, p, 3);
      p += 3;
    }
  }
  return {
    fileNo,
    fileType: b[0],
    commMode: commModeFromBits(fileOption),
    access: accessFromValue(readLe(b, 2, 2)),
    size: readLe(b, 4, 3),
    sdmEnabled,
    sdm,
    raw: rawHex.toUpperCase(),
  };
}

/** Encodes a GetFileSettings response from decoded settings (inverse of {@link decodeFileSettings}). */
export function encodeFileSettingsRaw(fileType: number, size: number, input: FileSettingsInput): string {
  const enc = encodeChangeFileSettings(input);
  const head = enc.fields.slice(0, 2).map((f) => f.hex).join('');
  const tail = enc.fields.slice(2).map((f) => f.hex).join('');
  return byteHex(fileType) + head + bytesToHex(leBytes(size, 3)) + tail;
}

/** One row of a field-level diff between two settings. */
export interface SettingsDiffRow {
  label: string;
  before: string | null;
  after: string | null;
  beforeHex: string | null;
  afterHex: string | null;
  changed: boolean;
}

/** Field-level diff between the encoded current and proposed settings. */
export function diffSettings(before: FileSettingsInput | null, after: FileSettingsInput): SettingsDiffRow[] {
  const a = before ? encodeChangeFileSettings(before).fields : [];
  const b = encodeChangeFileSettings(after).fields;
  const keys: { key: string; label: string }[] = [];
  for (const f of [...a, ...b]) if (!keys.some((k) => k.key === f.key)) keys.push({ key: f.key, label: f.label });
  const order = ['fileOption', 'access', 'sdmOptions', 'sdmAccess', ...SDM_OFFSET_FIELDS.map(([k]) => k)];
  keys.sort((x, y) => order.indexOf(x.key) - order.indexOf(y.key));
  return keys.map(({ key, label }) => {
    const fa = a.find((f) => f.key === key) ?? null;
    const fb = b.find((f) => f.key === key) ?? null;
    return {
      label,
      before: fa?.display ?? null,
      after: fb?.display ?? null,
      beforeHex: fa?.hex ?? null,
      afterHex: fb?.hex ?? null,
      changed: (fa?.hex ?? null) !== (fb?.hex ?? null),
    };
  });
}

/** True when applying `input` needs the `LOCK FOREVER` phrase (Change set to Never). */
export function needsLockForever(input: FileSettingsInput): boolean {
  return input.access.change === NEVER;
}

/**
 * True when applying `input` needs the `FREE CHANGE` phrase: with Change set to
 * Free anyone with a phone can change the settings without a key, including
 * locking them forever.
 */
export function needsFreeChange(input: FileSettingsInput): boolean {
  return input.access.change === FREE;
}

/** The confirmation phrase `file_change_settings` needs for `input`, if any. */
export function settingsPhrase(input: FileSettingsInput): string | null {
  if (needsLockForever(input)) return 'LOCK FOREVER';
  if (needsFreeChange(input)) return 'FREE CHANGE';
  return null;
}

/** Sanity checks on SDM settings for a file of `fileSize` bytes. Returns warnings. */
export function validateSdm(s: SdmSettings, fileSize: number): string[] {
  const w: string[] = [];
  const p = sdmFieldPresence(s);
  const ranges: { name: string; start: number; len: number }[] = [];
  const add = (name: string, start: number | null, len: number) => {
    if (start === null) return;
    if (start + len > fileSize) w.push(`${name} (${start}+${len}) exceeds the file size (${fileSize} bytes).`);
    ranges.push({ name, start, len });
  };
  const ascii = s.asciiEncoding ? 2 : 1;
  if (p.uidOffset) add('UID mirror', s.uidOffset, 7 * ascii);
  if (p.readCtrOffset && s.readCtrOffset !== 0xffffff) add('Counter mirror', s.readCtrOffset, 3 * ascii);
  if (p.piccDataOffset) add('PICCData', s.piccDataOffset, 16 * ascii);
  if (p.encOffset) add('ENC data', s.encOffset, s.encLength ?? 0);
  // NT4H2421Tx Table 71: TTStatus inside ENC data must sit in its plaintext half.
  const tt = p.ttStatusOffset ? (s.ttStatusOffset ?? null) : null;
  const ttEnc = tt !== null && ttInEnc(s);
  if (tt !== null && !ttEnc) add('TT status', tt, 2);
  if (ttEnc && tt + 2 > (s.encOffset ?? 0) + (s.encLength ?? 0) / 2) w.push('TT status inside ENC data must be in its first half.');
  if (p.macOffset) add('SDMMAC', s.macOffset, 8 * ascii);
  for (let i = 0; i < ranges.length; i++) {
    for (let j = i + 1; j < ranges.length; j++) {
      const r1 = ranges[i];
      const r2 = ranges[j];
      if (r1.start < r2.start + r2.len && r2.start < r1.start + r1.len) w.push(`${r1.name} overlaps ${r2.name}.`);
    }
  }
  if (p.macInputOffset && p.macOffset && s.macInputOffset !== null && s.macOffset !== null && s.macInputOffset > s.macOffset) {
    w.push('SDMMACInputOffset must not be greater than SDMMACOffset.');
  }
  if (p.encLength && s.encLength !== null && s.encLength % 32 !== 0) w.push('SDMENCLength must be a multiple of 32.');
  if (s.encFileData && !(s.uidMirror && s.readCtrMirror)) w.push('SDMENCFileData requires both UID and counter mirroring.');
  // Datasheet Table 71: the tag answers PARAMETER_ERROR (and the session ends).
  if (s.metaRead !== NEVER && !s.uidMirror && !s.readCtrMirror) w.push('MetaRead must be Never when neither UID nor counter mirroring is enabled.');
  if (s.metaRead === NEVER && s.uidMirror) w.push('UID mirroring needs MetaRead Free (plain UID) or a key (encrypted PICCData), not Never.');
  if (s.metaRead === NEVER && !s.uidMirror && s.readCtrMirror) w.push('Counter mirroring has no effect when MetaRead is Never.');
  if (s.ctrRet !== NEVER && !s.readCtrMirror) w.push('CtrRet must be Never when the read counter is disabled.');
  if (!s.asciiEncoding) w.push('Only ASCII encoding is supported by NTAG 424 DNA.');
  return w;
}

/** True when the TTStatus mirror lies inside SDMENCFileData (mirrored encrypted). */
export function ttInEnc(s: SdmSettings): boolean {
  const p = sdmFieldPresence(s);
  const o = s.ttStatusOffset ?? null;
  if (!p.ttStatusOffset || o === null || !p.encOffset || s.encOffset === null) return false;
  return o + 2 > s.encOffset && o < s.encOffset + (s.encLength ?? 0);
}

/** A highlighted byte range in a hex viewer. */
export interface HexRange {
  name: string;
  start: number;
  len: number;
  /** Colour: 'key-0'…'key-4' (the key that makes it), 'free' (Anyone), or accent, danger. */
  tone: string;
}

/** Range colour of an access condition: the key's colour, or Anyone's. */
export function rangeTone(c: AccessCond): string {
  return c >= 0 && c <= 4 ? `key-${c}` : c === 0xe ? 'free' : 'accent';
}

/** Highlighted byte ranges for a hex viewer, derived from SDM settings. */
export function sdmRanges(s: SdmSettings | null): HexRange[] {
  if (!s) return [];
  const p = sdmFieldPresence(s);
  const out: HexRange[] = [];
  // Coloured like the chip: the key that makes each code, or Anyone for plain mirrors.
  const meta = rangeTone(s.metaRead);
  const file = rangeTone(s.fileRead);
  if (p.uidOffset && s.uidOffset !== null) out.push({ name: 'UID', start: s.uidOffset, len: 14, tone: meta });
  if (p.readCtrOffset && s.readCtrOffset !== null && s.readCtrOffset !== 0xffffff)
    out.push({ name: 'Counter', start: s.readCtrOffset, len: 6, tone: meta });
  if (p.piccDataOffset && s.piccDataOffset !== null) out.push({ name: 'PICCData', start: s.piccDataOffset, len: 32, tone: meta });
  if (p.ttStatusOffset && s.ttStatusOffset != null && !ttInEnc(s))
    out.push({ name: 'TT status', start: s.ttStatusOffset, len: 2, tone: 'free' });
  if (p.encOffset && s.encOffset !== null) out.push({ name: 'ENC data', start: s.encOffset, len: s.encLength ?? 0, tone: file });
  if (p.macOffset && s.macOffset !== null) out.push({ name: 'SDMMAC', start: s.macOffset, len: 16, tone: file });
  return out;
}
