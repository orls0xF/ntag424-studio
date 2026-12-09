// NDEF and SUN logic for the browser demo mock: URI record encoding, the SUN
// template builder, SDM mirroring on read and the offline verifier. Mirrors the
// behaviour documented in docs/ARCHITECTURE.md; the Rust core is authoritative.

import type { SdmSettings, SunTemplate, SunTemplateInput, SunVerifyResult, TtState } from './types';
import { FREE, NEVER, sdmFieldPresence, ttInEnc } from './fileSettings';
import { bytesToHex, hexToBytes, leBytes, utf8Bytes } from './hex';
import { URI_PREFIXES, splitUri, uriFile } from './ndef';
import { aesCbcDecrypt, aesCbcEncrypt, aesEncryptBlock, cmac, macTruncate, randomBytes } from './mockCrypto';

const TOKEN_RE = /\{(PICC|UID|CTR|MAC|MACSTART|TT|ENC:(\d+)(:TT)?)\}/g;

/** An input error, as the Rust builder raises it. */
function inputError(message: string): never {
  throw { code: 'input', message, sw: null };
}

/** Builds a SUN template (demo implementation of `sun_build_template`; errors where the Rust builder errors). */
export function buildSunTemplate(input: SunTemplateInput): SunTemplate {
  const warnings: string[] = [];
  const tpl = input.urlTemplate.trim();
  if (!tpl) inputError('The URL template is empty');
  const unknown = tpl.replace(TOKEN_RE, '').match(/\{[^}]*\}?/);
  if (unknown) inputError(`Unknown token ${unknown[0]}`);
  const has = (re: RegExp) => re.test(tpl);
  if (has(/\{PICC\}/) && (has(/\{UID\}/) || has(/\{CTR\}/))) inputError('{PICC} already carries the UID and counter (encrypted): do not combine it with {UID} or {CTR}');
  if (has(/\{ENC:\d+\}/) && !has(/\{MAC\}/)) inputError('{ENC:n} needs {MAC}: encrypted file data is always MACed');
  if (has(/\{ENC:\d+\}/) && !has(/\{PICC\}/) && !(has(/\{UID\}/) && has(/\{CTR\}/))) inputError('{ENC:n} needs the UID and the counter: add {PICC} (or both {UID} and {CTR})');
  if (has(/\{MACSTART\}/) && !has(/\{MAC\}/)) inputError('{MACSTART} needs {MAC}');
  if (has(/\{MACSTART\}/) && tpl.indexOf('{MACSTART}') > tpl.indexOf('{MAC}')) inputError('{MACSTART} must come before {MAC}');
  if (has(/\{PICC\}/) && !(input.metaReadKey >= 0 && input.metaReadKey <= 4)) inputError('SDMMetaRead key must be 0-4');
  if (has(/\{MAC\}/) && !(input.fileReadKey >= 0 && input.fileReadKey <= 4)) inputError('SDMFileRead key must be 0-4');
  if (input.readCtrLimit !== null && input.readCtrLimit > 0xffffff) inputError(`SDMReadCtrLimit must be at most 16777215; got ${input.readCtrLimit}`);
  const { code } = splitUri(tpl.replace(TOKEN_RE, ''));
  const prefix = URI_PREFIXES[code];
  if (!tpl.startsWith(prefix)) inputError('Token is inside the URI prefix: put tokens after the scheme and host start');
  const body = tpl.slice(prefix.length);

  // Walk the body, expanding tokens into zero placeholders and recording positions.
  type Tok = { kind: string; pos: number; len: number };
  const toks: Tok[] = [];
  let text = '';
  let last = 0;
  for (const m of body.matchAll(TOKEN_RE)) {
    text += body.slice(last, m.index);
    last = (m.index ?? 0) + m[0].length;
    const kind = m[2] ? 'ENC' : m[1];
    let len = 0;
    if (kind === 'PICC') len = 32;
    else if (kind === 'UID') len = 14;
    else if (kind === 'CTR') len = 6;
    else if (kind === 'MAC') len = 16;
    else if (kind === 'TT') len = 2;
    else if (kind === 'ENC') {
      len = parseInt(m[2] ?? '0', 10);
      if (m[3]) toks.push({ kind: 'ENCTT', pos: text.length, len: 2 });
      if (len < 32 || len % 32 !== 0) warnings.push(`{ENC:${m[2]}} length must be a positive multiple of 32.`);
    }
    if (toks.some((t) => t.kind === kind)) warnings.push(`Token {${m[1]}} is used more than once; only the first one is mirrored.`);
    toks.push({ kind, pos: text.length, len });
    text += '0'.repeat(len);
  }
  text += body.slice(last);

  const { file, textStart } = uriFile(prefix + text);
  const at = (k: string) => toks.find((t) => t.kind === k) ?? null;
  const off = (t: Tok | null) => (t ? textStart + t.pos : null);
  const picc = at('PICC');
  const uid = at('UID');
  const ctr = at('CTR');
  const mac = at('MAC');
  const enc = at('ENC');
  const macStart = at('MACSTART');
  const tt = at('TT') ?? (enc && mac ? at('ENCTT') : null);
  if (at('TT') && at('ENCTT')) inputError('Use {TT} or {ENC:n:TT}, not both: the tag mirrors the TagTamper status once');
  const sdmEnabled = !!(picc || uid || ctr || mac || enc || tt);

  let metaRead = NEVER;
  if (picc) {
    metaRead = input.metaReadKey;
    if (metaRead > 4) warnings.push('{PICC} needs a MetaRead key between 0 and 4.');
    if (uid || ctr) warnings.push('{UID}/{CTR} are ignored when {PICC} is present (plain mirroring needs MetaRead = E).');
  } else if (uid || ctr) {
    metaRead = FREE;
  }
  const fileRead = mac ? input.fileReadKey : NEVER;
  if (mac && fileRead > 4) warnings.push('{MAC} needs a FileRead key between 0 and 4.');
  if (enc && !mac) warnings.push('{ENC:n} requires {MAC}.');
  if (enc && !picc && !(uid && ctr)) warnings.push('{ENC:n} requires UID and counter mirroring: add {PICC}, or both {UID} and {CTR}.');
  if (!mac && sdmEnabled) warnings.push('Without {MAC} anyone can forge a valid-looking link.');
  if (!sdmEnabled) warnings.push('No dynamic tokens: SDM will be disabled on file 02.');

  const macInputOffset = mac ? (macStart ? textStart + macStart.pos : textStart) : null;
  if (mac && macStart && macStart.pos > mac.pos) warnings.push('{MACSTART} must come before {MAC}.');

  const sdm: SdmSettings | null = sdmEnabled
    ? {
        uidMirror: picc ? true : !!uid,
        readCtrMirror: picc ? true : !!ctr,
        readCtrLimitEnabled: input.readCtrLimit !== null,
        encFileData: !!(enc && mac),
        ttStatus: !!tt,
        asciiEncoding: true,
        metaRead,
        fileRead,
        // Datasheet Table 71: CtrRet must be Never while SDMReadCtr is disabled.
        ctrRet: picc || ctr ? input.ctrRetKey : NEVER,
        uidOffset: !picc && uid ? off(uid) : null,
        readCtrOffset: !picc && ctr ? off(ctr) : null,
        piccDataOffset: picc ? off(picc) : null,
        ttStatusOffset: off(tt),
        macInputOffset,
        encOffset: enc && mac ? off(enc) : null,
        encLength: enc && mac ? enc.len : null,
        macOffset: mac ? off(mac) : null,
        readCtrLimit: input.readCtrLimit,
      }
    : null;
  if (sdm) {
    const p = sdmFieldPresence(sdm);
    if (!p.uidOffset) sdm.uidOffset = null;
    if (!p.readCtrOffset) sdm.readCtrOffset = null;
  }

  if (file.length > 256) warnings.push(`The NDEF file is ${file.length} bytes but file 02 holds 256.`);
  if (input.access.read !== FREE) warnings.push('Read access is not free: the NDEF file needs a key.');
  if (input.access.write === FREE) warnings.push('Write access is free: anyone can overwrite the NDEF message.');
  if (input.access.change === NEVER) warnings.push('Change access Never makes these settings permanent.');
  if (input.commMode !== 'plain') warnings.push('Comm mode must be Plain for keyless NDEF reads.');
  if (sdm && !picc && !ctr && input.ctrRetKey !== NEVER)
    warnings.push('No counter in the template ({PICC} or {CTR}): SDMReadCtr stays disabled, so SDMCtrRet is set to Never (F) as the tag requires.');

  const offsets: SunTemplate['offsets'] = [{ name: 'URIText', offset: textStart, length: file.length - textStart }];
  if (sdm?.piccDataOffset != null) offsets.push({ name: 'PICCData', offset: sdm.piccDataOffset, length: 32 });
  if (sdm?.uidOffset != null) offsets.push({ name: 'UID', offset: sdm.uidOffset, length: 14 });
  if (sdm?.readCtrOffset != null && sdm.readCtrOffset !== 0xffffff) offsets.push({ name: 'SDMReadCtr', offset: sdm.readCtrOffset, length: 6 });
  if (sdm?.ttStatusOffset != null) offsets.push({ name: 'TTStatus', offset: sdm.ttStatusOffset, length: 2 });
  if (at('TT') && !(mac && macInputOffset !== null && tt!.pos + textStart >= macInputOffset && tt!.pos + textStart + 2 <= textStart + mac.pos))
    warnings.push('{TT} is outside the MAC input: anyone can change the TagTamper status in the link.');
  if (sdm?.encOffset != null) offsets.push({ name: 'SDMENCFileData', offset: sdm.encOffset, length: sdm.encLength ?? 0 });
  if (sdm?.macInputOffset != null && sdm.macOffset != null)
    offsets.push({ name: 'SDMMACInput', offset: sdm.macInputOffset, length: sdm.macOffset - sdm.macInputOffset });
  if (sdm?.macOffset != null) offsets.push({ name: 'SDMMAC', offset: sdm.macOffset, length: 16 });

  return {
    urlPreview: prefix + text,
    ndefFileHex: bytesToHex(file),
    fileLength: file.length,
    settings: { commMode: input.commMode, access: { ...input.access }, sdmEnabled, sdm },
    offsets,
    warnings,
  };
}

function svBlock(prefix: number[], uid: Uint8Array | null, ctr: Uint8Array | null): Uint8Array {
  const parts = [...prefix, ...(uid ?? []), ...(ctr ?? [])];
  while (parts.length % 16) parts.push(0);
  return Uint8Array.from(parts);
}

/** Session MAC key for SDMMAC: CMAC(FileReadKey, SV2). */
async function sdmMacKey(key: Uint8Array, uid: Uint8Array | null, ctr: Uint8Array | null) {
  return cmac(key, svBlock([0x3c, 0xc3, 0x00, 0x01, 0x00, 0x80], uid, ctr));
}

/** Session ENC key for SDMENCFileData: CMAC(FileReadKey, SV1). */
async function sdmEncKey(key: Uint8Array, uid: Uint8Array | null, ctr: Uint8Array | null) {
  return cmac(key, svBlock([0xc3, 0x3c, 0x00, 0x01, 0x00, 0x80], uid, ctr));
}

const ascii = (s: string) => utf8Bytes(s);

/**
 * Applies SDM mirroring to a static file image, as the tag does on a read.
 * `keyFor(n)` returns application key n.
 */
export async function mirrorSdm(
  image: Uint8Array,
  sdm: SdmSettings,
  uid: Uint8Array,
  counter: number,
  keyFor: (n: number) => Uint8Array,
  tt: string | null = null,
): Promise<Uint8Array> {
  const out = image.slice();
  const ctr = Uint8Array.from(leBytes(counter, 3));
  const put = (pos: number | null, text: string) => {
    if (pos === null || pos < 0 || pos + text.length > out.length) return;
    out.set(ascii(text), pos);
  };
  const p = sdmFieldPresence(sdm);
  const useUid = sdm.uidMirror ? uid : null;
  const useCtr = sdm.readCtrMirror ? ctr : null;
  if (p.uidOffset) put(sdm.uidOffset, bytesToHex(uid));
  if (p.readCtrOffset && sdm.readCtrOffset !== 0xffffff) put(sdm.readCtrOffset, bytesToHex([...ctr].reverse()));
  if (p.piccDataOffset) {
    const tag = (sdm.uidMirror ? 0x80 : 0) | (sdm.readCtrMirror ? 0x40 : 0) | (sdm.uidMirror ? 0x07 : 0);
    const block = new Uint8Array(16);
    block.set(randomBytes(16));
    block[0] = tag;
    let q = 1;
    if (useUid) {
      block.set(useUid, q);
      q += 7;
    }
    if (useCtr) block.set(useCtr, q);
    put(sdm.piccDataOffset, bytesToHex(await aesEncryptBlock(keyFor(sdm.metaRead), block)));
  }
  // NT4H2421Tx §9.3.5: TTPermStatus || TTCurrStatus, already ASCII; inside ENC data it replaces plaintext before encryption.
  const src = image.slice();
  if (tt && p.ttStatusOffset && sdm.ttStatusOffset != null) {
    src.set(ascii(tt), sdm.ttStatusOffset);
    put(sdm.ttStatusOffset, tt);
  }
  if (p.encOffset && sdm.encOffset !== null && sdm.encLength) {
    const encKey = await sdmEncKey(keyFor(sdm.fileRead), useUid, useCtr);
    const iv = await aesEncryptBlock(encKey, svBlock([...ctr], null, null));
    const plain = src.slice(sdm.encOffset, sdm.encOffset + sdm.encLength / 2);
    put(sdm.encOffset, bytesToHex(await aesCbcEncrypt(encKey, iv, plain)));
  }
  if (p.macOffset && sdm.macOffset !== null && sdm.macInputOffset !== null) {
    const macKey = await sdmMacKey(keyFor(sdm.fileRead), useUid, useCtr);
    const input = out.slice(sdm.macInputOffset, sdm.macOffset);
    put(sdm.macOffset, bytesToHex(macTruncate(await cmac(macKey, input))));
  }
  return out;
}

/**
 * Offline SUN verification (demo implementation of `sun_verify`).
 * Keys are already resolved to bytes; `null` means "not provided".
 */
export async function verifySun(
  url: string,
  sdm: SdmSettings,
  metaKey: Uint8Array | null,
  fileKey: Uint8Array | null,
  lastCounter: number | null,
): Promise<SunVerifyResult> {
  const notes: string[] = [];
  const res: SunVerifyResult = {
    piccDataTag: null,
    uid: null,
    counter: null,
    macInput: '',
    macExpected: null,
    macReceived: null,
    macValid: null,
    encPlainHex: null,
    ttStatus: null,
    counterFresh: null,
    verdict: 'incomplete',
    notes,
  };
  const { text } = splitUri(url.trim());
  const { textStart } = uriFile(url.trim());
  const slice = (off: number | null, len: number): string | null => {
    if (off === null) return null;
    const s = text.slice(off - textStart, off - textStart + len);
    return s.length === len && /^[0-9A-Fa-f]+$/.test(s) ? s.toUpperCase() : null;
  };
  const p = sdmFieldPresence(sdm);
  let uid: Uint8Array | null = null;
  let ctr: Uint8Array | null = null;
  let broken = false;

  if (p.piccDataOffset) {
    const enc = slice(sdm.piccDataOffset, 32);
    if (!enc) notes.push('PICCData not found at the configured offset.');
    else if (!metaKey) notes.push('No MetaRead key given: PICCData cannot be decrypted.');
    else {
      const plain = await aesCbcDecrypt(metaKey, new Uint8Array(16), hexToBytes(enc));
      res.piccDataTag = plain[0];
      let q = 1;
      if (plain[0] & 0x80) {
        const len = plain[0] & 0x0f;
        if (len !== 7) {
          notes.push('PICCDataTag is not consistent: wrong MetaRead key?');
          broken = true;
        } else {
          uid = plain.slice(q, q + 7);
          q += 7;
        }
      }
      if (!broken && plain[0] & 0x40) ctr = plain.slice(q, q + 3);
      if ((plain[0] & 0x30) !== 0) {
        notes.push('PICCDataTag has reserved bits set: wrong MetaRead key?');
        broken = true;
      }
    }
  } else {
    if (p.uidOffset) {
      const u = slice(sdm.uidOffset, 14);
      if (u) uid = hexToBytes(u);
      else notes.push('UID not found at the configured offset.');
    }
    if (p.readCtrOffset && sdm.readCtrOffset !== 0xffffff) {
      const c = slice(sdm.readCtrOffset, 6);
      if (c) ctr = hexToBytes(c).reverse();
      else notes.push('Counter not found at the configured offset.');
    }
  }
  if (uid && !broken) res.uid = bytesToHex(uid);
  if (ctr && !broken) {
    res.counter = ctr[0] | (ctr[1] << 8) | (ctr[2] << 16);
    if (lastCounter !== null) {
      res.counterFresh = res.counter > lastCounter;
      if (!res.counterFresh) notes.push(`Counter ${res.counter} is not greater than the last accepted ${lastCounter}.`);
    }
  }

  if (p.macOffset && sdm.macOffset !== null && sdm.macInputOffset !== null) {
    res.macReceived = slice(sdm.macOffset, 16);
    res.macInput = text.slice(sdm.macInputOffset - textStart, sdm.macOffset - textStart);
    if (!res.macReceived) notes.push('SDMMAC not found at the configured offset.');
    if (!fileKey) notes.push('No FileRead key given: the MAC cannot be checked.');
    if (fileKey && !broken) {
      if (p.encOffset && sdm.encOffset !== null && sdm.encLength) {
        const e = slice(sdm.encOffset, sdm.encLength);
        if (e && ctr) {
          const encKey = await sdmEncKey(fileKey, uid, ctr);
          const iv = await aesEncryptBlock(encKey, svBlock([...ctr], null, null));
          res.encPlainHex = bytesToHex(await aesCbcDecrypt(encKey, iv, hexToBytes(e)));
        }
      }
      const macKey = await sdmMacKey(fileKey, uid, ctr);
      res.macExpected = bytesToHex(macTruncate(await cmac(macKey, ascii(res.macInput))));
      if (res.macReceived) res.macValid = res.macExpected === res.macReceived;
    }
  } else {
    notes.push('SDMMAC is not configured: the link cannot be authenticated.');
  }

  if (p.ttStatusOffset && sdm.ttStatusOffset != null) {
    const state = (c: string): TtState => (c === 'C' ? 'close' : c === 'O' ? 'open' : c === 'I' ? 'invalid' : 'unknown');
    let tt: string | null = null;
    if (ttInEnc(sdm)) {
      const rel = sdm.ttStatusOffset - (sdm.encOffset ?? 0);
      if (res.encPlainHex) tt = String.fromCharCode(...hexToBytes(res.encPlainHex).slice(rel, rel + 2));
      else notes.push('The TagTamper status is encrypted: decrypt SDMENCFileData to read it.');
    } else {
      const s = text.slice(sdm.ttStatusOffset - textStart, sdm.ttStatusOffset - textStart + 2);
      if (s.length === 2) tt = s;
    }
    if (tt) {
      res.ttStatus = { perm: state(tt[0]), curr: state(tt[1]), raw: bytesToHex(ascii(tt)) };
      notes.push(`TagTamper status: permanent ${res.ttStatus.perm}, current ${res.ttStatus.curr}.`);
    }
  }

  if (broken || res.macValid === false) res.verdict = 'invalid';
  else if (res.macValid === true && res.counterFresh === false) res.verdict = 'replay';
  else if (res.macValid === true) res.verdict = 'valid';
  else res.verdict = 'incomplete';
  if (res.macValid === false) notes.push('MAC mismatch: wrong FileRead key, tampered link or wrong offsets.');
  return res;
}
