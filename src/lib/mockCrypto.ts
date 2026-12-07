// AES-128 primitives for the browser demo mode, built on WebCrypto.
// WebCrypto has no raw ECB mode, so single blocks are processed with AES-CBC and
// a zero IV, and the PKCS#7 padding it insists on is handled explicitly.
// Used only by the in-memory mock (src/lib/mock.ts); the real app does all
// cryptography in Rust.

const subtle = (): SubtleCrypto => {
  if (!globalThis.crypto?.subtle) {
    throw new Error('WebCrypto is not available (the demo needs a secure context such as localhost)');
  }
  return globalThis.crypto.subtle;
};

const ZERO_IV = new Uint8Array(16);

async function importKey(key: Uint8Array): Promise<CryptoKey> {
  return subtle().importKey('raw', key as BufferSource, { name: 'AES-CBC' }, false, ['encrypt', 'decrypt']);
}

/** AES-CBC encryption of data whose length is a multiple of 16 (no padding added). */
export async function aesCbcEncrypt(key: Uint8Array, iv: Uint8Array, data: Uint8Array): Promise<Uint8Array> {
  if (data.length % 16 !== 0) throw new Error('AES-CBC input must be a multiple of 16 bytes');
  const k = await importKey(key);
  const out = new Uint8Array(
    await subtle().encrypt({ name: 'AES-CBC', iv: iv as BufferSource }, k, data as BufferSource),
  );
  // WebCrypto always appends one PKCS#7 block; drop it.
  return out.slice(0, data.length);
}

/** Encrypts one 16-byte block (AES-ECB). */
export async function aesEncryptBlock(key: Uint8Array, block: Uint8Array): Promise<Uint8Array> {
  return aesCbcEncrypt(key, ZERO_IV, block);
}

/**
 * AES-CBC decryption of data whose length is a multiple of 16 (no padding removed).
 * A synthetic final block is appended so that WebCrypto sees valid PKCS#7 padding.
 */
export async function aesCbcDecrypt(key: Uint8Array, iv: Uint8Array, data: Uint8Array): Promise<Uint8Array> {
  if (data.length % 16 !== 0 || data.length === 0) throw new Error('AES-CBC input must be a non-empty multiple of 16 bytes');
  const last = data.slice(data.length - 16);
  // Choose C' so that D(C') XOR last = 16 x 0x10, a full padding block.
  const pad = new Uint8Array(16).fill(0x10);
  const extra = await aesEncryptBlock(key, xor(pad, last));
  const k = await importKey(key);
  const joined = new Uint8Array(data.length + 16);
  joined.set(data);
  joined.set(extra, data.length);
  const out = new Uint8Array(
    await subtle().decrypt({ name: 'AES-CBC', iv: iv as BufferSource }, k, joined as BufferSource),
  );
  return out.slice(0, data.length);
}

/** XOR of two equal-length arrays. */
export function xor(a: Uint8Array, b: Uint8Array): Uint8Array {
  const out = new Uint8Array(a.length);
  for (let i = 0; i < a.length; i++) out[i] = a[i] ^ b[i];
  return out;
}

function shiftLeft1(b: Uint8Array): Uint8Array {
  const out = new Uint8Array(16);
  for (let i = 0; i < 16; i++) out[i] = ((b[i] << 1) | (i < 15 ? b[i + 1] >> 7 : 0)) & 0xff;
  return out;
}

function subkey(l: Uint8Array): Uint8Array {
  const k = shiftLeft1(l);
  if (l[0] & 0x80) k[15] ^= 0x87;
  return k;
}

/** AES-CMAC (RFC 4493), full 16-byte tag. */
export async function cmac(key: Uint8Array, msg: Uint8Array): Promise<Uint8Array> {
  const l = await aesEncryptBlock(key, new Uint8Array(16));
  const k1 = subkey(l);
  const k2 = subkey(k1);
  const n = Math.max(1, Math.ceil(msg.length / 16));
  const complete = msg.length > 0 && msg.length % 16 === 0;
  const lastBlock = new Uint8Array(16);
  const tail = msg.slice((n - 1) * 16);
  if (complete) {
    lastBlock.set(xor(tail, k1));
  } else {
    const padded = new Uint8Array(16);
    padded.set(tail);
    padded[tail.length] = 0x80;
    lastBlock.set(xor(padded, k2));
  }
  const full = new Uint8Array(n * 16);
  full.set(msg.slice(0, (n - 1) * 16));
  full.set(lastBlock, (n - 1) * 16);
  const enc = await aesCbcEncrypt(key, ZERO_IV, full);
  return enc.slice(enc.length - 16);
}

/** NTAG 424 truncated MAC: the odd-indexed bytes (1, 3, …, 15) of the CMAC. */
export function macTruncate(full: Uint8Array): Uint8Array {
  const out = new Uint8Array(8);
  for (let i = 0; i < 8; i++) out[i] = full[2 * i + 1];
  return out;
}

/** Cryptographically secure random bytes. */
export function randomBytes(n: number): Uint8Array {
  const out = new Uint8Array(n);
  globalThis.crypto.getRandomValues(out);
  return out;
}
