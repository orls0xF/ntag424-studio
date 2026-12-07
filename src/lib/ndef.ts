// NDEF helpers: URI identifier codes, record encoding and parsing, and the
// T4T NDEF file layout (2-byte NLEN + message). Used for previews in the UI and
// by the browser demo mock; the Rust core encodes what is actually written.

import type { NdefInfo, NdefRecord, NdefRecordInput } from './types';
import { bytesToAscii, bytesToHex, hexToBytes, isHex, utf8Bytes } from './hex';

/** NFC Forum URI RTD identifier codes (index = code). */
export const URI_PREFIXES = [
  '', 'http://www.', 'https://www.', 'http://', 'https://', 'tel:', 'mailto:', 'ftp://anonymous:anonymous@',
  'ftp://ftp.', 'ftps://', 'sftp://', 'smb://', 'nfs://', 'ftp://', 'dav://', 'news:', 'telnet://', 'imap:',
  'rtsp://', 'urn:', 'pop:', 'sip:', 'sips:', 'tftp:', 'btspp://', 'btl2cap://', 'btgoep://', 'tcpobex://',
  'irdaobex://', 'file://', 'urn:epc:id:', 'urn:epc:tag:', 'urn:epc:pat:', 'urn:epc:raw:', 'urn:epc:', 'urn:nfc:',
];

/** Splits a URI into its longest matching prefix code and the remaining text. */
export function splitUri(uri: string): { code: number; text: string } {
  let best = 0;
  for (let i = 1; i < URI_PREFIXES.length; i++) {
    if (uri.startsWith(URI_PREFIXES[i]) && URI_PREFIXES[i].length > URI_PREFIXES[best].length) best = i;
  }
  return { code: best, text: uri.slice(URI_PREFIXES[best].length) };
}

/** Builds a single-record NDEF message for a payload with the given TNF and type. */
export function ndefRecord(tnf: number, type: Uint8Array, payload: Uint8Array, first = true, last = true): Uint8Array {
  const short = payload.length <= 255;
  const flags = (first ? 0x80 : 0) | (last ? 0x40 : 0) | (short ? 0x10 : 0) | (tnf & 7);
  const head = [flags, type.length, ...(short ? [payload.length] : [(payload.length >>> 24) & 0xff, (payload.length >>> 16) & 0xff, (payload.length >>> 8) & 0xff, payload.length & 0xff])];
  const out = new Uint8Array(head.length + type.length + payload.length);
  out.set(head);
  out.set(type, head.length);
  out.set(payload, head.length + type.length);
  return out;
}

/** Wraps an NDEF message into a T4T NDEF file (2-byte big-endian NLEN + message). */
export function t4tFile(message: Uint8Array): Uint8Array {
  const out = new Uint8Array(message.length + 2);
  out[0] = (message.length >> 8) & 0xff;
  out[1] = message.length & 0xff;
  out.set(message, 2);
  return out;
}

/** T4T file with one URI record, plus the file offset where the URI text starts. */
export function uriFile(uri: string): { file: Uint8Array; textStart: number } {
  const { code, text } = splitUri(uri);
  const textBytes = utf8Bytes(text);
  const payload = new Uint8Array(textBytes.length + 1);
  payload[0] = code;
  payload.set(textBytes, 1);
  const rec = ndefRecord(1, utf8Bytes('U'), payload);
  const headerLen = rec.length - payload.length;
  return { file: t4tFile(rec), textStart: 2 + headerLen + 1 };
}

/** Parsed NDEF record. */
export interface ParsedRecord {
  tnf: number;
  type: Uint8Array;
  payload: Uint8Array;
}

/** Parses an NDEF message (records only, no NLEN). Stops at the first malformed record. */
export function parseNdef(msg: Uint8Array): ParsedRecord[] {
  const out: ParsedRecord[] = [];
  let p = 0;
  while (p < msg.length) {
    const flags = msg[p++];
    const typeLen = msg[p++] ?? 0;
    let payloadLen: number;
    if (flags & 0x10) payloadLen = msg[p++] ?? 0;
    else {
      payloadLen = ((msg[p] << 24) | (msg[p + 1] << 16) | (msg[p + 2] << 8) | msg[p + 3]) >>> 0;
      p += 4;
    }
    const idLen = flags & 0x08 ? msg[p++] ?? 0 : 0;
    const type = msg.slice(p, p + typeLen);
    p += typeLen + idLen;
    const payload = msg.slice(p, p + payloadLen);
    p += payloadLen;
    if (p > msg.length) break;
    out.push({ tnf: flags & 7, type, payload });
    if (flags & 0x40) break;
  }
  return out;
}

/**
 * Encodes records into a complete T4T NDEF file (NLEN + message).
 * Throws an Error with an English message on invalid input.
 */
export function encodeNdefFile(records: NdefRecordInput[]): Uint8Array {
  if (!records.length) throw new Error('At least one record is required');
  const parts = records.map((r, i) => {
    const first = i === 0;
    const last = i === records.length - 1;
    if (r.kind === 'uri') {
      const rec = uriFile(r.uri).file.slice(2);
      rec[0] = (rec[0] & ~0xc0) | (first ? 0x80 : 0) | (last ? 0x40 : 0);
      return rec;
    }
    if (r.kind === 'text') {
      const lang = utf8Bytes(r.lang || 'en');
      if (lang.length > 63) throw new Error('The language code is too long');
      const body = utf8Bytes(r.text);
      const payload = new Uint8Array(1 + lang.length + body.length);
      payload[0] = lang.length;
      payload.set(lang, 1);
      payload.set(body, 1 + lang.length);
      return ndefRecord(1, utf8Bytes('T'), payload, first, last);
    }
    if (!isHex(r.typeHex) || !isHex(r.payloadHex)) throw new Error('Raw record type and payload must be hex');
    return ndefRecord(r.tnf, hexToBytes(r.typeHex), hexToBytes(r.payloadHex), first, last);
  });
  const total = parts.reduce((len, p) => len + p.length, 0);
  const msg = new Uint8Array(total);
  let o = 0;
  for (const p of parts) {
    msg.set(p, o);
    o += p.length;
  }
  return t4tFile(msg);
}

/**
 * Decodes a T4T NDEF file image (2-byte NLEN + message, possibly followed by
 * unused bytes) into the same shape as `ndef_read` returns. Used to show a link
 * file read with `file_read` (for example inside a session, where it keeps the
 * per-tap codes as placeholders) and by the browser demo.
 */
export function ndefInfoFromFile(image: Uint8Array): NdefInfo {
  const nlen = image.length >= 2 ? (image[0] << 8) | image[1] : 0;
  const msg = image.slice(2, 2 + nlen);
  const records: NdefRecord[] = parseNdef(msg).map((r) => {
    const type = bytesToAscii(r.type);
    let uri: string | null = null;
    let text: string | null = null;
    if (r.tnf === 1 && type === 'U' && r.payload.length) {
      uri = (URI_PREFIXES[r.payload[0]] ?? '') + new TextDecoder().decode(r.payload.slice(1));
    } else if (r.tnf === 1 && type === 'T' && r.payload.length) {
      const langLen = r.payload[0] & 0x3f;
      text = new TextDecoder().decode(r.payload.slice(1 + langLen));
    }
    return { tnf: r.tnf, typeHex: bytesToHex(r.type), payloadHex: bytesToHex(r.payload), uri, text };
  });
  return { nlen, fileHex: bytesToHex(image.slice(0, 2 + nlen)), records };
}
