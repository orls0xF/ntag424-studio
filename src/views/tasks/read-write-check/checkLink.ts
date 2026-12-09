// "Check a link": decides whether a secure link is genuine, reused, not valid,
// or cannot be checked, using only the offline verifier (sunVerify). Nothing
// is sent to the tag.
//
// The verifier needs to know where the codes sit in the link (the tag's
// secure-link settings) and which keys to use. Settings come from the tag on
// the reader when there is one, and are otherwise worked out from the link
// itself (a 32-character code = the hidden serial number and tap number, a
// 16-character code at the end = the signature). Keys come from the user's
// choice; with "Your keys" every saved tag (and key number) can be tried.

import * as api from '../../../lib/api';
import type { KeyRef, SdmSettings, SunVerifyResult, VaultEntry } from '../../../lib/types';
import { FREE, NEVER, sdmRanges } from '../../../lib/fileSettings';
import { utf8Bytes } from '../../../lib/hex';
import { splitUri, uriFile } from '../../../lib/ndef';
import { linkCodeSpans } from '../../../lib/secureLink';
import { plainError } from '../../../lib/plainErrors';
import { loadPref, savePref } from '../../../state/storage';
import { entryName, fixedKeyRef, savedSlots, vaultKeyRef, type KeyChoice } from './keyChoice';

// ---------------------------------------------------------------- reading the link

/** File offsets of the codes found in a link (as the tag would have written them). */
export interface LinkCodes {
  /** Encrypted serial number + tap number (32 hex). */
  picc: number | null;
  /** Plain serial number (14 hex). */
  uid: number | null;
  /** Plain tap number (6 hex). */
  ctr: number | null;
  /** Signature (16 hex). */
  mac: number | null;
  /** Offset of the first byte of the link text after its abbreviated prefix. */
  textStart: number;
}

/** True when the text parses as an http(s) link. */
export function isWebLink(text: string): boolean {
  try {
    const u = new URL(text.trim());
    return u.protocol === 'https:' || u.protocol === 'http:';
  } catch {
    return false;
  }
}

/**
 * Finds the per-tap codes in a link (query parameters with any name, or the path), or null when it has
 * none that can be checked (it needs a signature and a serial number, plain or hidden).
 */
export function findCodes(url: string): LinkCodes | null {
  const link = url.trim();
  if (!isWebLink(link)) return null;
  const { text } = splitUri(link);
  const prefixLen = link.length - text.length;
  const { textStart } = uriFile(link);
  const offsetOf = (index: number) => textStart + utf8Bytes(text.slice(0, index - prefixLen)).length;
  const codes: LinkCodes = { picc: null, uid: null, ctr: null, mac: null, textStart };
  const re = /[?&][^=&#]*=([0-9A-Fa-f]+)(?=[&#]|$)/g;
  for (let m = re.exec(link); m; m = re.exec(link)) {
    const value = m[1];
    const at = offsetOf(m.index + m[0].length - value.length);
    if (value.length === 32 && codes.picc === null) codes.picc = at;
    else if (value.length === 16) codes.mac = at;
    else if (value.length === 14 && codes.uid === null) codes.uid = at;
    else if (value.length === 6 && codes.ctr === null) codes.ctr = at;
  }
  // PICCData + SDMMAC anywhere (any parameter names, or in the path).
  const spans = linkCodeSpans(link);
  if (spans && (codes.picc === null || codes.mac === null)) {
    codes.picc = offsetOf(spans.picc[0]);
    codes.mac = offsetOf(spans.mac[0]);
  }
  return codes.mac !== null && (codes.picc !== null || codes.uid !== null) ? codes : null;
}

/**
 * True when the link has codes (hex text) at every place where a tag with these
 * secure-link settings writes them, i.e. it may come from such a tag.
 */
export function fitsSettings(url: string, sdm: SdmSettings): boolean {
  const link = url.trim();
  if (!isWebLink(link)) return false;
  const file = uriFile(link).file;
  // The TagTamper status is ASCII 'C' / 'O' / 'I', not hex: not part of the shape check.
  const ranges = sdmRanges(sdm).filter((r) => r.len > 0 && r.name !== 'TT status');
  return (
    ranges.length > 0 &&
    ranges.every((r) => r.start + r.len <= file.length && /^[0-9A-Fa-f]+$/.test(String.fromCharCode(...file.slice(r.start, r.start + r.len))))
  );
}

/** Settings matching the codes found in a link. `macFrom` = where the signed text starts (two common set-ups). */
function guessSettings(c: LinkCodes, macFrom: 'text' | 'none'): SdmSettings {
  const hidden = c.picc !== null;
  const ctr = hidden || c.ctr !== null;
  return {
    uidMirror: hidden || c.uid !== null,
    readCtrMirror: ctr,
    readCtrLimitEnabled: false,
    encFileData: false,
    asciiEncoding: true,
    metaRead: hidden ? 0 : FREE,
    fileRead: 0,
    ctrRet: ctr ? FREE : NEVER,
    uidOffset: hidden ? null : c.uid,
    readCtrOffset: hidden ? null : c.ctr,
    piccDataOffset: c.picc,
    macInputOffset: macFrom === 'text' ? c.textStart : c.mac,
    encOffset: null,
    encLength: null,
    macOffset: c.mac,
    readCtrLimit: null,
  };
}

// ---------------------------------------------------------------- verdict

/** Where the settings used for the check came from. */
export type LayoutSource = 'tag' | 'link';

/** Outcome of a check, in plain words. */
export type CheckOutcome =
  | { kind: 'genuine'; uid: string | null; counter: number | null; tagName: string | null; firstSeen: boolean; result: SunVerifyResult; source: LayoutSource }
  | { kind: 'reused'; uid: string | null; counter: number; last: number; tagName: string | null; result: SunVerifyResult; source: LayoutSource }
  | { kind: 'invalid'; reason: string; result: SunVerifyResult | null; source: LayoutSource | null }
  | { kind: 'cant'; reason: string; result: SunVerifyResult | null; source: LayoutSource | null };

/** What the user gave to check a link. */
export interface CheckInput {
  url: string;
  /** Secure-link settings of the tag on the reader, when it is there and has a secure link. */
  tagSdm: SdmSettings | null;
  /** Serial number of the tag on the reader, if known. */
  tagUid: string | null;
  choice: KeyChoice;
  /** Saved tags (vault entries). */
  entries: VaultEntry[];
  /** The NDEF file last read from the tag and the link it held (used when the link is that one). */
  tagFile?: { url: string; hex: string } | null;
}

const lastKey = (uid: string) => `lastTap.${uid}`;

/** Highest tap number accepted on this computer for a tag, or null. */
export function lastAccepted(uid: string): number | null {
  const v = loadPref(lastKey(uid));
  return v !== null && /^\d+$/.test(v) ? Number(v) : null;
}

interface Layout {
  sdm: SdmSettings;
  source: LayoutSource;
  /** The NDEF file as read from the tag, when the link came from it: offsets are taken from it. */
  fileHex?: string | null;
}
/** A set of keys to try: fixed key references, or the saved keys of one tag. */
type KeySet = { kind: 'fixed'; meta: KeyRef | null; file: KeyRef | null } | { kind: 'saved'; entry: VaultEntry };

interface Success {
  result: SunVerifyResult;
  entry: VaultEntry | null;
  source: LayoutSource;
}
type Failure = 'no-key' | 'no-tag' | 'signature';
interface Attempt {
  ok: Success | null;
  failure: Failure | null;
  result: SunVerifyResult | null;
}

const isKeyNo = (c: number) => c >= 0 && c <= 4;

function verify(url: string, sdm: SdmSettings, meta: KeyRef | null, file: KeyRef | null, fileHex: string | null = null): Promise<SunVerifyResult> {
  return api.sunVerify({ url, sdm, metaReadKey: meta, fileReadKey: file, lastCounter: null, fileHex });
}

/**
 * Decrypts the hidden part with one key. For settings worked out from the link,
 * the options are adjusted to what the decrypted header says it contains.
 */
async function decrypt(url: string, layout: Layout, meta: KeyRef): Promise<{ r: SunVerifyResult; sdm: SdmSettings }> {
  let sdm: SdmSettings = { ...layout.sdm, fileRead: NEVER, macInputOffset: null, macOffset: null };
  let r = await verify(url, sdm, meta, null, layout.fileHex);
  const tag = r.piccDataTag;
  if (layout.source === 'link' && tag !== null && (tag & 0x30) === 0) {
    const hasUid = (tag & 0x80) !== 0;
    const hasCtr = (tag & 0x40) !== 0;
    if ((tag & 0x0f) === (hasUid ? 7 : 0) && (hasUid !== sdm.uidMirror || hasCtr !== sdm.readCtrMirror)) {
      sdm = { ...sdm, uidMirror: hasUid, readCtrMirror: hasCtr, ctrRet: hasCtr ? FREE : NEVER };
      r = await verify(url, sdm, meta, null, layout.fileHex);
    }
  }
  // This pass leaves the MAC out on purpose: its notes about a missing SDMMAC are not about the link.
  r = { ...r, notes: r.notes.filter((n) => !n.includes('SDMMAC')) };
  return { r, sdm: { ...layout.sdm, uidMirror: sdm.uidMirror, readCtrMirror: sdm.readCtrMirror, ctrRet: sdm.ctrRet } };
}

/** Tries one settings layout with one key set. */
async function attempt(url: string, layout: Layout, keys: KeySet): Promise<Attempt> {
  const s = layout.sdm;
  const entry = keys.kind === 'saved' ? keys.entry : null;
  const slots = entry ? savedSlots(entry) : [];
  const metaRefs: KeyRef[] = !isKeyNo(s.metaRead)
    ? []
    : keys.kind === 'fixed'
      ? keys.meta
        ? [keys.meta]
        : []
      : layout.source === 'tag'
        ? slots.includes(s.metaRead)
          ? [vaultKeyRef(keys.entry.uid, s.metaRead)]
          : []
        : slots.map((n) => vaultKeyRef(keys.entry.uid, n));
  const fileRefs: KeyRef[] = !isKeyNo(s.fileRead)
    ? []
    : keys.kind === 'fixed'
      ? keys.file
        ? [keys.file]
        : []
      : layout.source === 'tag'
        ? slots.includes(s.fileRead)
          ? [vaultKeyRef(keys.entry.uid, s.fileRead)]
          : []
        : slots.map((n) => vaultKeyRef(keys.entry.uid, n));

  // A plain serial number: only the saved tag with that serial number can have made the link.
  if (!isKeyNo(s.metaRead) && entry && s.uidMirror) {
    const r = await verify(url, { ...s, fileRead: NEVER, macInputOffset: null, macOffset: null }, null, null, layout.fileHex);
    if (r.uid !== entry.uid) return { ok: null, failure: 'no-tag', result: r };
  }
  if (!fileRefs.length) return { ok: null, failure: 'no-key', result: null };

  // For each key that reads the hidden serial number and tap number (or none when they are plain),
  // check the signature with each signature key.
  let failure: Failure = 'no-key';
  let last: SunVerifyResult | null = null;
  const metas: (KeyRef | null)[] = isKeyNo(s.metaRead) ? metaRefs : [null];
  for (const meta of metas) {
    let sdm = s;
    if (meta) {
      const d = await decrypt(url, layout, meta);
      last = d.r;
      const readable = d.r.uid !== null || d.r.counter !== null;
      if (!readable || (entry && d.r.uid !== null && d.r.uid !== entry.uid)) continue;
      sdm = d.sdm;
    }
    for (const ref of fileRefs) {
      const r = await verify(url, sdm, meta, ref, layout.fileHex);
      last = r;
      if (r.macValid === true) return { ok: { result: r, entry, source: layout.source }, failure: null, result: r };
    }
    failure = 'signature';
  }
  return { ok: null, failure, result: last };
}

/** Checks a link. Never throws: problems become a 'cant' outcome. */
export async function checkLink(input: CheckInput): Promise<CheckOutcome> {
  const url = input.url.trim();
  if (!isWebLink(url)) return { kind: 'cant', reason: 'Not an https:// URI', result: null, source: null };

  const layouts: Layout[] = [];
  if (input.tagSdm) {
    if (!isKeyNo(input.tagSdm.fileRead)) {
      return { kind: 'cant', reason: 'No MAC in the tag URI', result: null, source: 'tag' };
    }
    layouts.push({ sdm: input.tagSdm, source: 'tag', fileHex: input.tagFile && input.tagFile.url === url ? input.tagFile.hex : null });
  }
  const codes = findCodes(url);
  if (codes) layouts.push({ sdm: guessSettings(codes, 'none'), source: 'link' }, { sdm: guessSettings(codes, 'text'), source: 'link' });
  if (!layouts.length) {
    return { kind: 'cant', reason: 'No PICC / MAC in this URI', result: null, source: null };
  }

  // Key sets to try, the tag on the reader first.
  const keySets: KeySet[] = [];
  const { choice } = input;
  if (choice.source === 'vault') {
    const wanted = choice.uid ? input.entries.filter((e) => e.uid === choice.uid) : [...input.entries].sort((a, b) => Number(b.uid === input.tagUid) - Number(a.uid === input.tagUid));
    for (const entry of wanted) if (savedSlots(entry).length) keySets.push({ kind: 'saved', entry });
    if (!keySets.length) return { kind: 'cant', reason: 'No saved keys for this UID', result: null, source: null };
  } else {
    keySets.push({ kind: 'fixed', meta: fixedKeyRef(choice), file: fixedKeyRef(choice, true) });
  }

  let best: { failure: Failure; result: SunVerifyResult | null; source: LayoutSource } | null = null;
  const rank: Record<Failure, number> = { signature: 3, 'no-key': 2, 'no-tag': 1 };
  try {
    for (const layout of layouts) {
      for (const keys of keySets) {
        const a = await attempt(url, layout, keys);
        if (a.ok) return outcome(a.ok);
        if (a.failure && (!best || rank[a.failure] > rank[best.failure])) best = { failure: a.failure, result: a.result, source: layout.source };
      }
    }
  } catch (e) {
    return { kind: 'cant', reason: plainError(e), result: null, source: null };
  }

  const guessed = !input.tagSdm;
  const onlyGuess = guessed ? ' SDM layout guessed (no tag).' : '';
  switch (best?.failure) {
    case 'signature':
      return {
        kind: 'invalid',
        reason: `CMAC mismatch.${onlyGuess}`,
        result: best.result,
        source: best.source,
      };
    case 'no-tag':
      return {
        kind: 'cant',
        reason: 'UID not in Your keys',
        result: best.result,
        source: best.source,
      };
    default:
      return {
        kind: 'invalid',
        reason:
          choice.source === 'vault' && !choice.uid
            ? `No saved key decrypts PICC.${onlyGuess}`
            : `Wrong keys or altered URI.${onlyGuess}`,
        result: best?.result ?? null,
        source: best?.source ?? null,
      };
  }
}

/** Turns a verified link into a verdict, comparing its tap number with the last one accepted here. */
function outcome(s: Success): CheckOutcome {
  const r = s.result;
  const uid = r.uid ?? s.entry?.uid ?? null;
  const tagName = s.entry ? entryName(s.entry) : null;
  if (uid === null || r.counter === null) {
    return { kind: 'genuine', uid, counter: r.counter, tagName, firstSeen: false, result: r, source: s.source };
  }
  const last = lastAccepted(uid);
  if (last !== null && r.counter <= last) return { kind: 'reused', uid, counter: r.counter, last, tagName, result: r, source: s.source };
  savePref(lastKey(uid), String(r.counter));
  return { kind: 'genuine', uid, counter: r.counter, tagName, firstSeen: last === null, result: r, source: s.source };
}
