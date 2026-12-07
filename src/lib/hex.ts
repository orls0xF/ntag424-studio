// Small, dependency-free helpers for hex strings and byte arrays.
// Hex strings exchanged with the backend are uppercase with no spaces.

/** Removes whitespace, colons and dashes and uppercases the result. */
export function normalizeHex(input: string): string {
  return input.replace(/[\s:-]/g, '').toUpperCase();
}

/** True when `input` (after normalisation) is an even-length hex string. Empty is valid. */
export function isHex(input: string): boolean {
  const h = normalizeHex(input);
  return /^[0-9A-F]*$/.test(h) && h.length % 2 === 0;
}

/** Converts a hex string to bytes. Throws on invalid input. */
export function hexToBytes(input: string): Uint8Array {
  const h = normalizeHex(input);
  if (!/^[0-9A-F]*$/.test(h) || h.length % 2 !== 0) {
    throw new Error('Invalid hex string');
  }
  const out = new Uint8Array(h.length / 2);
  for (let i = 0; i < out.length; i++) out[i] = parseInt(h.slice(i * 2, i * 2 + 2), 16);
  return out;
}

/** Converts bytes to an uppercase hex string without separators. */
export function bytesToHex(bytes: ArrayLike<number>): string {
  let s = '';
  for (let i = 0; i < bytes.length; i++) s += (bytes[i] & 0xff).toString(16).padStart(2, '0');
  return s.toUpperCase();
}

/** Formats a hex string with a space between bytes, e.g. `90 60 00 00 00`. */
export function spacedHex(hex: string, group = 1): string {
  const h = normalizeHex(hex);
  const parts: string[] = [];
  for (let i = 0; i < h.length; i += 2 * group) parts.push(h.slice(i, i + 2 * group));
  return parts.join(' ');
}

/** Two-digit uppercase hex of a byte. */
export function byteHex(n: number): string {
  return (n & 0xff).toString(16).toUpperCase().padStart(2, '0');
}

/** Four-digit uppercase hex of a status word. */
export function swHex(sw: number): string {
  return (sw & 0xffff).toString(16).toUpperCase().padStart(4, '0');
}

/** Encodes a number as `len` bytes, least significant first. */
export function leBytes(value: number, len: number): number[] {
  const out: number[] = [];
  for (let i = 0; i < len; i++) out.push((value >>> (8 * i)) & 0xff);
  return out;
}

/** Decodes `len` bytes starting at `pos`, least significant first. */
export function readLe(bytes: ArrayLike<number>, pos: number, len: number): number {
  let v = 0;
  for (let i = len - 1; i >= 0; i--) v = v * 256 + (bytes[pos + i] ?? 0);
  return v;
}

/** Printable ASCII for a byte, `.` otherwise. */
export function asciiChar(b: number): string {
  return b >= 0x20 && b < 0x7f ? String.fromCharCode(b) : '.';
}

/** Printable ASCII rendering of a byte array. */
export function bytesToAscii(bytes: ArrayLike<number>): string {
  let s = '';
  for (let i = 0; i < bytes.length; i++) s += asciiChar(bytes[i]);
  return s;
}

/** Encodes a string as UTF-8 bytes. */
export function utf8Bytes(text: string): Uint8Array {
  return new TextEncoder().encode(text);
}

/** Byte length of a hex string (after normalisation). */
export function hexLength(hex: string): number {
  return Math.floor(normalizeHex(hex).length / 2);
}
