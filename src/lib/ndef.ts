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

/** Record ID (sets IL) and SR override (default: automatic). */
export interface RecordOpts {
  id?: Uint8Array | null;
  short?: boolean | null;
}

/** Builds a single-record NDEF message for a payload with the given TNF and type. */
export function ndefRecord(tnf: number, type: Uint8Array, payload: Uint8Array, first = true, last = true, opts: RecordOpts = {}): Uint8Array {
  const { id } = opts;
  if (!Number.isInteger(tnf) || tnf < 0 || tnf > 7) throw new Error('TNF must be 0-7');
  if (type.length > 255) throw new Error('Record type is longer than 255 bytes');
  if (id && id.length > 255) throw new Error('Record ID is longer than 255 bytes');
  if (tnf === 0 && (type.length || payload.length || id?.length)) throw new Error('An empty record (TNF 0) must have no type, ID or payload');
  if ((tnf === 5 || tnf === 6) && type.length) throw new Error('Records with TNF 5 (unknown) or 6 (unchanged) must have no type');
  const short = opts.short ?? payload.length <= 255;
  if (short && payload.length > 255) throw new Error('A short record (SR) payload must be at most 255 bytes');
  const flags = (first ? 0x80 : 0) | (last ? 0x40 : 0) | (short ? 0x10 : 0) | (id ? 0x08 : 0) | tnf;
  const head = [
    flags,
    type.length,
    ...(short ? [payload.length] : [(payload.length >>> 24) & 0xff, (payload.length >>> 16) & 0xff, (payload.length >>> 8) & 0xff, payload.length & 0xff]),
    ...(id ? [id.length] : []),
  ];
  const idBytes = id ?? new Uint8Array();
  const out = new Uint8Array(head.length + type.length + idBytes.length + payload.length);
  out.set(head);
  out.set(type, head.length);
  out.set(idBytes, head.length + type.length);
  out.set(payload, head.length + type.length + idBytes.length);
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

/** Parsed NDEF record (chunked records joined). */
export interface ParsedRecord {
  tnf: number;
  type: Uint8Array;
  payload: Uint8Array;
  id: Uint8Array | null;
}

/**
 * Parses an NDEF message (records only, no NLEN). Chunks are joined into one
 * record. Stops at the first malformed record.
 */
export function parseNdef(msg: Uint8Array): ParsedRecord[] {
  const out: ParsedRecord[] = [];
  let chunk: ParsedRecord | null = null;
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
    p += typeLen;
    const id = flags & 0x08 ? msg.slice(p, p + idLen) : null;
    p += idLen;
    const payload = msg.slice(p, p + payloadLen);
    p += payloadLen;
    if (p > msg.length) break;
    const more = (flags & 0x20) !== 0;
    if (chunk) {
      if ((flags & 7) !== 6 || typeLen) break;
      const joined = new Uint8Array(chunk.payload.length + payload.length);
      joined.set(chunk.payload);
      joined.set(payload, chunk.payload.length);
      chunk.payload = joined;
      if (!more) {
        out.push(chunk);
        chunk = null;
      }
    } else if (more) chunk = { tnf: flags & 7, type, payload, id };
    else out.push({ tnf: flags & 7, type, payload, id });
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
  const hex = (field: string, h: string) => {
    if (!isHex(h)) throw new Error(`${field} is not valid hex`);
    return hexToBytes(h);
  };
  const parts = records.map((r, i) => {
    const first = i === 0;
    const last = i === records.length - 1;
    const opts: RecordOpts = { id: r.idHex != null ? hex('Record ID', r.idHex) : null, short: r.shortRecord };
    if (r.kind === 'uri') {
      let { code, text } = splitUri(r.uri);
      if (r.prefix != null) {
        const pre = URI_PREFIXES[r.prefix];
        if (pre === undefined || !Number.isInteger(r.prefix)) throw new Error('URI prefix code must be 0-0x23');
        if (!r.uri.startsWith(pre)) throw new Error(`URI does not start with "${pre}"`);
        code = r.prefix;
        text = r.uri.slice(pre.length);
      }
      const body = utf8Bytes(text);
      const payload = new Uint8Array(1 + body.length);
      payload[0] = code;
      payload.set(body, 1);
      return ndefRecord(1, utf8Bytes('U'), payload, first, last, opts);
    }
    if (r.kind === 'text') {
      if (r.lang.length > 63 || !/^[\x00-\x7f]*$/.test(r.lang)) throw new Error('Language must be ASCII, 0-63 characters');
      const lang = utf8Bytes(r.lang);
      let body = utf8Bytes(r.text);
      if (r.utf16) {
        body = new Uint8Array(r.text.length * 2);
        for (let k = 0; k < r.text.length; k++) {
          body[2 * k] = r.text.charCodeAt(k) >> 8;
          body[2 * k + 1] = r.text.charCodeAt(k) & 0xff;
        }
      }
      const payload = new Uint8Array(1 + lang.length + body.length);
      payload[0] = lang.length | (r.utf16 ? 0x80 : 0);
      payload.set(lang, 1);
      payload.set(body, 1 + lang.length);
      return ndefRecord(1, utf8Bytes('T'), payload, first, last, opts);
    }
    return ndefRecord(r.tnf, hex('Record type', r.typeHex), hex('Record payload', r.payloadHex), first, last, opts);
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
      const body = r.payload.slice(1 + (r.payload[0] & 0x3f));
      if (r.payload[0] & 0x80) {
        const le = body[0] === 0xff && body[1] === 0xfe;
        const bom = le || (body[0] === 0xfe && body[1] === 0xff);
        text = new TextDecoder(le ? 'utf-16le' : 'utf-16be').decode(bom ? body.slice(2) : body);
      } else text = new TextDecoder().decode(body);
    }
    const idHex = r.id ? bytesToHex(r.id) : null;
    return { tnf: r.tnf, typeHex: bytesToHex(r.type), payloadHex: bytesToHex(r.payload), idHex, uri, text };
  });
  return { nlen, fileHex: bytesToHex(image.slice(0, 2 + nlen)), records };
}
