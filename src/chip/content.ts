// Turns the bytes of a file into something a person can read: the card info of
// file 1 in plain words, the link of file 2 (with its per-tap codes split out),
// text or raw data in file 3. Pure functions, no tag access.

import type { FileSettings } from '../lib/types';
import { bytesToHex, spacedHex } from '../lib/hex';
import { ndefInfoFromFile } from '../lib/ndef';
import { sdmRanges } from '../lib/fileSettings';
import { linkCodeSpans } from '../lib/secureLink';
import { isKeyNo, type KeyNo } from './keys';

/** One piece of a link: plain text, or a code the tag writes at every tap. */
export type LinkPart =
  | { kind: 'text'; value: string }
  | {
      kind: 'code';
      /** PICCData (encrypted UID + count), SDMMAC (signature), plain UID or plain count. */
      code: 'picc' | 'mac' | 'uid' | 'ctr';
      value: string;
      /** Key that makes this code, when known from the settings. */
      key: KeyNo | null;
    };

/** A file's content, decoded for display. */
export interface ContentView {
  /** 'cc' card info, 'link' a web link, 'text' readable text, 'data' raw bytes, 'empty' nothing written. */
  kind: 'cc' | 'link' | 'text' | 'data' | 'empty';
  /** One-line plain text (the link, the text, a summary). */
  text: string;
  /** Plain-word facts (card info). */
  facts: { label: string; value: string }[];
  /** The link split into text and per-tap codes (file 2 with a secure link). */
  parts: LinkPart[] | null;
  /** The per-tap codes are placeholders (read inside a session). */
  template: boolean;
  /** Bytes in use (from the start of the file). */
  used: number;
  /** Hex of the bytes in use (at least one 16-byte row), spaced. */
  hex: string;
}

type CodeKind = 'picc' | 'mac' | 'uid' | 'ctr';
const RANGE_CODE: Record<string, CodeKind> = { UID: 'uid', Counter: 'ctr', PICCData: 'picc', SDMMAC: 'mac' };

/**
 * Splits a link into text and the per-tap codes the tag writes into it. The
 * codes are found where the SDM settings put them in the file (`bytes`), so
 * parameter names and query or path placement do not matter; without the
 * bytes, PICCData and SDMMAC are found by their shape.
 */
export function splitLink(url: string, fs: FileSettings | null, bytes?: Uint8Array): LinkPart[] {
  const sdm = fs?.sdmEnabled ? fs.sdm : null;
  if (!sdm) return [{ kind: 'text', value: url }];
  const keyOf = (code: CodeKind): KeyNo | null => {
    const k = code === 'picc' ? sdm.metaRead : code === 'mac' ? sdm.fileRead : null;
    return k !== null && isKeyNo(k) ? k : null;
  };
  const found: { code: CodeKind; at: number; len: number }[] = [];
  if (bytes) {
    let from = 0;
    const ranges = sdmRanges(sdm).filter((r) => RANGE_CODE[r.name] && r.len > 0).sort((a, b) => a.start - b.start);
    for (const r of ranges) {
      const v = String.fromCharCode(...bytes.slice(r.start, r.start + r.len));
      if (v.length !== r.len || !/^[0-9A-Fa-f]+$/.test(v)) continue;
      const at = url.indexOf(v, from);
      if (at < 0) continue;
      found.push({ code: RANGE_CODE[r.name], at, len: r.len });
      from = at + r.len;
    }
  }
  if (!found.length) {
    const spans = linkCodeSpans(url);
    if (spans) found.push({ code: 'picc', at: spans.picc[0], len: 32 }, { code: 'mac', at: spans.mac[0], len: 16 });
  }
  const parts: LinkPart[] = [];
  let last = 0;
  for (const f of found) {
    if (f.at > last) parts.push({ kind: 'text', value: url.slice(last, f.at) });
    parts.push({ kind: 'code', code: f.code, value: url.slice(f.at, f.at + f.len).toUpperCase(), key: keyOf(f.code) });
    last = f.at + f.len;
  }
  if (last < url.length) parts.push({ kind: 'text', value: url.slice(last) });
  return parts.length ? parts : [{ kind: 'text', value: url }];
}

function hexRows(bytes: Uint8Array, used: number): string {
  const n = Math.min(bytes.length, Math.max(16, Math.ceil(used / 16) * 16));
  return spacedHex(bytesToHex(bytes.slice(0, n)));
}

function fileName(id: number, kind: string): string {
  if (id === 0xe104) return 'File 02 · NDEF';
  if (id === 0xe105) return 'File 03 · Data';
  return `File ${id.toString(16).toUpperCase()} · ${kind}`;
}

/** Card info (Capability Container, file 1). */
function describeCc(bytes: Uint8Array): ContentView {
  const cclen = bytes.length >= 2 ? (bytes[0] << 8) | bytes[1] : 0;
  const used = Math.min(bytes.length, cclen || bytes.length);
  const facts: ContentView['facts'] = [];
  let linkFile: string | null = null;
  let p = 7;
  while (p + 2 <= used) {
    const t = bytes[p];
    const l = bytes[p + 1];
    if ((t === 0x04 || t === 0x05) && l >= 6 && p + 2 + l <= bytes.length) {
      const id = (bytes[p + 2] << 8) | bytes[p + 3];
      const max = (bytes[p + 4] << 8) | bytes[p + 5];
      const read = bytes[p + 6];
      // The CC's read byte (what a phone sees); who may write is decided by the file's own rules.
      const who = read === 0x00 ? 'Anyone' : read >= 0x80 && read <= 0x84 ? `Key ${read - 0x80}` : read === 0xff ? 'Never' : bytesToHex(new Uint8Array([read]));
      const label = t === 0x04 ? (linkFile = fileName(id, 'NDEF')) : fileName(id, 'Data');
      facts.push({ label, value: `${max} B · R ${who}` });
    }
    p += 2 + l;
  }
  return {
    kind: 'cc',
    text: linkFile ?? 'Non-standard layout',
    facts,
    parts: null,
    template: false,
    used,
    hex: hexRows(bytes, used),
  };
}

/** The link file (file 2): NDEF message. */
function describeNdef(bytes: Uint8Array, fs: FileSettings | null, template: boolean): ContentView {
  const info = ndefInfoFromFile(bytes);
  const used = Math.min(bytes.length, 2 + info.nlen);
  const base = { facts: [], template, used, hex: hexRows(bytes, used) };
  const uri = info.records.find((r) => r.uri)?.uri ?? null;
  if (uri) return { ...base, kind: 'link', text: uri, parts: splitLink(uri, fs, bytes) };
  const text = info.records.find((r) => r.text !== null)?.text ?? null;
  if (text !== null) return { ...base, kind: 'text', text, parts: null };
  if (!info.records.length) return { ...base, kind: 'empty', text: 'Empty', parts: null };
  return { ...base, kind: 'data', text: `${info.records.length} unknown record${info.records.length === 1 ? '' : 's'}`, parts: null };
}

/** Any other file: text when it reads as text, else raw bytes. */
function describeData(bytes: Uint8Array): ContentView {
  let used = bytes.length;
  while (used > 0 && bytes[used - 1] === 0) used--;
  const hex = hexRows(bytes, used);
  if (used === 0) return { kind: 'empty', text: 'Empty', facts: [], parts: null, template: false, used: 0, hex };
  const slice = bytes.slice(0, used);
  const printable = slice.filter((b) => (b >= 0x20 && b < 0x7f) || b === 0x0a || b === 0x0d || b >= 0xc2).length;
  if (printable / used >= 0.85) {
    const text = new TextDecoder('utf-8', { fatal: false }).decode(slice).replace(/[\x00-\x09\x0b\x0c\x0e-\x1f]/g, '·');
    return { kind: 'text', text, facts: [], parts: null, template: false, used, hex };
  }
  return { kind: 'data', text: `${used} bytes (binary)`, facts: [], parts: null, template: false, used, hex };
}

/** Decodes the content of file `fileNo` for display. */
export function describeContent(fileNo: number, bytes: Uint8Array, fs: FileSettings | null, template = false): ContentView {
  if (fileNo === 1) return describeCc(bytes);
  if (fileNo === 2) return describeNdef(bytes, fs, template);
  return describeData(bytes);
}

/** Name of each SDM code in the link. */
export const CODE_NAMES: Record<CodeKind, { title: string; text: string }> = {
  picc: { title: 'PICCData (UID + counter, encrypted)', text: '' },
  mac: { title: 'SDMMAC', text: 'CMAC over UID and counter.' },
  uid: { title: 'UID', text: 'UID in plain text.' },
  ctr: { title: 'SDM read counter', text: 'Counter in plain text.' },
};
