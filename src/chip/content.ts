// Turns the bytes of a file into something a person can read: the card info of
// file 1 in plain words, the link of file 2 (with its per-tap codes split out),
// text or raw data in file 3. Pure functions, no tag access.

import type { FileSettings } from '../lib/types';
import { bytesToHex, spacedHex } from '../lib/hex';
import { ndefInfoFromFile } from '../lib/ndef';
import { isKeyNo, type KeyNo } from './keys';

/** One piece of a link: plain text, or a code the tag writes at every tap. */
export type LinkPart =
  | { kind: 'text'; value: string }
  | {
      kind: 'code';
      /** p= (hidden tag ID + count), c= (signature), plain serial number or plain count. */
      code: 'picc' | 'mac' | 'uid' | 'ctr';
      /** Query parameter name, e.g. 'p'. */
      name: string;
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
const CODE_LENGTHS: Partial<Record<number, CodeKind>> = {
  32: 'picc',
  16: 'mac',
  14: 'uid',
  6: 'ctr',
};

/** Splits a link into text and the per-tap codes found in its query (secure link only). */
export function splitLink(url: string, fs: FileSettings | null): LinkPart[] {
  const sdm = fs?.sdmEnabled ? fs.sdm : null;
  if (!sdm) return [{ kind: 'text', value: url }];
  const parts: LinkPart[] = [];
  const re = /([?&])([^=&#]*)=([0-9A-Fa-f]+)(?=[&#]|$)/g;
  let last = 0;
  for (let m = re.exec(url); m; m = re.exec(url)) {
    const value = m[3];
    const code = CODE_LENGTHS[value.length];
    if (!code) continue;
    const start = m.index + m[1].length + m[2].length + 1;
    parts.push({ kind: 'text', value: url.slice(last, start) });
    const key = code === 'picc' ? sdm.metaRead : code === 'mac' ? sdm.fileRead : null;
    parts.push({ kind: 'code', code, name: m[2], value: value.toUpperCase(), key: key !== null && isKeyNo(key) ? key : null });
    last = start + value.length;
  }
  if (last < url.length) parts.push({ kind: 'text', value: url.slice(last) });
  return parts.length ? parts : [{ kind: 'text', value: url }];
}

function hexRows(bytes: Uint8Array, used: number): string {
  const n = Math.min(bytes.length, Math.max(16, Math.ceil(used / 16) * 16));
  return spacedHex(bytesToHex(bytes.slice(0, n)));
}

function fileName(id: number): string {
  if (id === 0xe104) return 'file 2';
  if (id === 0xe105) return 'file 3';
  return `file ${id.toString(16).toUpperCase()}`;
}

/** Card info (Capability Container, file 1). */
function describeCc(bytes: Uint8Array): ContentView {
  const cclen = bytes.length >= 2 ? (bytes[0] << 8) | bytes[1] : 0;
  const used = Math.min(bytes.length, cclen || bytes.length);
  const facts: ContentView['facts'] = [];
  let p = 7;
  while (p + 2 <= used) {
    const t = bytes[p];
    const l = bytes[p + 1];
    if ((t === 0x04 || t === 0x05) && l >= 6 && p + 2 + l <= bytes.length) {
      const id = (bytes[p + 2] << 8) | bytes[p + 3];
      const max = (bytes[p + 4] << 8) | bytes[p + 5];
      const read = bytes[p + 6];
      const write = bytes[p + 7];
      if (t === 0x04) {
        facts.push({ label: 'Link in', value: fileName(id) });
        facts.push({ label: 'Room', value: `${max} bytes` });
        facts.push({ label: 'Phones read', value: read === 0x00 ? 'yes' : 'no' });
        facts.push({ label: 'Phones write', value: write === 0x00 ? 'if the tag allows' : 'no' });
      } else {
        facts.push({ label: 'Extra', value: `${fileName(id)}, ${max} bytes` });
      }
    }
    p += 2 + l;
  }
  const link = facts.find((f) => f.label === 'Link in');
  return {
    kind: 'cc',
    text: link ? `Points phones to ${link.value}.` : 'Card info (not in the usual layout).',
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
  if (uri) return { ...base, kind: 'link', text: uri, parts: splitLink(uri, fs) };
  const text = info.records.find((r) => r.text !== null)?.text ?? null;
  if (text !== null) return { ...base, kind: 'text', text, parts: null };
  if (!info.records.length) return { ...base, kind: 'empty', text: 'Empty: no link yet.', parts: null };
  return { ...base, kind: 'data', text: `${info.records.length} record${info.records.length === 1 ? '' : 's'} a phone may not understand.`, parts: null };
}

/** Any other file: text when it reads as text, else raw bytes. */
function describeData(bytes: Uint8Array): ContentView {
  let used = bytes.length;
  while (used > 0 && bytes[used - 1] === 0) used--;
  const hex = hexRows(bytes, used);
  if (used === 0) return { kind: 'empty', text: 'Empty: nothing written yet.', facts: [], parts: null, template: false, used: 0, hex };
  const slice = bytes.slice(0, used);
  const printable = slice.filter((b) => (b >= 0x20 && b < 0x7f) || b === 0x0a || b === 0x0d || b >= 0xc2).length;
  if (printable / used >= 0.85) {
    const text = new TextDecoder('utf-8', { fatal: false }).decode(slice).replace(/[\x00-\x09\x0b\x0c\x0e-\x1f]/g, '·');
    return { kind: 'text', text, facts: [], parts: null, template: false, used, hex };
  }
  return { kind: 'data', text: `${used} bytes of data that are not text.`, facts: [], parts: null, template: false, used, hex };
}

/** Decodes the content of file `fileNo` for display. */
export function describeContent(fileNo: number, bytes: Uint8Array, fs: FileSettings | null, template = false): ContentView {
  if (fileNo === 1) return describeCc(bytes);
  if (fileNo === 2) return describeNdef(bytes, fs, template);
  return describeData(bytes);
}

/** Plain name of a per-tap code. */
export const CODE_NAMES: Record<CodeKind, { title: string; text: string }> = {
  picc: { title: 'Hidden tag ID and count', text: 'The serial number and the tap count, encrypted so only the key holder can read them.' },
  mac: { title: 'Signature', text: 'Proves the link was made by this tag at this tap; a copied link fails the check.' },
  uid: { title: 'Serial number', text: 'The tag’s serial number, in plain view.' },
  ctr: { title: 'Tap count', text: 'How many times the link was read, in plain view.' },
};
