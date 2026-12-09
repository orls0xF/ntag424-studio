// Decoder hints for raw command APDUs typed into the console.

import { byteHex, hexToBytes, isHex, normalizeHex, readLe } from './hex';

/** Risk level of a raw command. */
export type ApduRisk = 'info' | 'write' | 'danger';

/** Decoded hint about a command APDU. */
export interface ApduHint {
  name: string;
  description: string;
  risk: ApduRisk;
  /** True when the backend requires the `RAW RISK` phrase (native C4, 5F, 5C). */
  needsConfirm: boolean;
  details: string[];
}

/** Validation result for a raw APDU input. */
export interface ApduValidation {
  ok: boolean;
  error: string | null;
  warning: string | null;
  bytes: number;
}

interface NativeInfo {
  name: string;
  description: string;
  risk: ApduRisk;
}

const NATIVE: Record<number, NativeInfo> = {
  0x60: { name: 'GetVersion', description: 'Returns vendor, hardware and software info (3 frames).', risk: 'info' },
  0xaf: { name: 'AdditionalFrame', description: 'Requests the next frame of a multi-frame response.', risk: 'info' },
  0x71: { name: 'AuthenticateEV2First', description: 'Starts an AES authentication; the result is not usable by the app session.', risk: 'info' },
  0x77: { name: 'AuthenticateEV2NonFirst', description: 'Re-authentication keeping TI and counters.', risk: 'info' },
  0x51: { name: 'GetCardUID', description: 'Returns the real UID (Full mode, needs a session).', risk: 'info' },
  0x64: { name: 'GetKeyVersion', description: 'Returns the version byte of a key.', risk: 'info' },
  0xf5: { name: 'GetFileSettings', description: 'Returns the settings of a file.', risk: 'info' },
  0xf6: { name: 'GetFileCounters', description: 'Returns the SDM read counter (Full mode).', risk: 'info' },
  0xad: { name: 'ReadData', description: 'Reads bytes from a file.', risk: 'info' },
  0x8d: { name: 'WriteData', description: 'Writes bytes to a file.', risk: 'write' },
  0x3c: { name: 'Read_Sig', description: 'Reads the 56-byte originality signature.', risk: 'info' },
  0xf7: { name: 'GetTTStatus', description: 'Measures the tamper loop; returns permanent and current status (TagTamper only).', risk: 'info' },
  0x6f: { name: 'GetFileIDs', description: 'Lists file numbers.', risk: 'info' },
  0x61: { name: 'GetISOFileIDs', description: 'Lists ISO file identifiers.', risk: 'info' },
  0xc4: { name: 'ChangeKey', description: 'Changes a key. A wrong value can lock you out of the tag permanently.', risk: 'danger' },
  0x5f: { name: 'ChangeFileSettings', description: 'Changes access rights and SDM. Setting Change to F is permanent.', risk: 'danger' },
  0x5c: { name: 'SetConfiguration', description: 'Changes PICC configuration. Random ID, LRP and Tag Tamper are permanent.', risk: 'danger' },
};

const ISO_INS: Record<number, NativeInfo> = {
  0xa4: { name: 'ISOSelectFile', description: 'Selects an application or file.', risk: 'info' },
  0xb0: { name: 'ISOReadBinary', description: 'Reads from the selected file.', risk: 'info' },
  0xd6: { name: 'ISOUpdateBinary', description: 'Writes to the selected file.', risk: 'write' },
};

/** Validates a raw APDU input (hex, length, Lc consistency). */
export function validateApdu(input: string): ApduValidation {
  const h = normalizeHex(input);
  if (!h.length) return { ok: false, error: null, warning: null, bytes: 0 };
  if (!/^[0-9A-F]*$/.test(h)) return { ok: false, error: 'Only hex digits and spaces are allowed.', warning: null, bytes: 0 };
  if (h.length % 2) return { ok: false, error: 'Odd number of hex digits.', warning: null, bytes: Math.floor(h.length / 2) };
  const b = hexToBytes(h);
  if (b.length < 4) return { ok: false, error: 'An APDU needs at least CLA INS P1 P2 (4 bytes).', warning: null, bytes: b.length };
  if (b.length > 261) return { ok: false, error: 'Short APDUs are limited to 261 bytes.', warning: null, bytes: b.length };
  let warning: string | null = null;
  if (b.length > 5) {
    const lc = b[4];
    if (b.length !== 5 + lc && b.length !== 6 + lc) {
      warning = `Lc is ${lc} (0x${byteHex(lc)}) but ${b.length - 5} bytes follow the header.`;
    }
  }
  return { ok: true, error: null, warning, bytes: b.length };
}

/** Returns a decoder hint for a command APDU, or `null` when unknown or invalid. */
export function decodeApdu(input: string): ApduHint | null {
  if (!isHex(input)) return null;
  const b = hexToBytes(input);
  if (b.length < 4) return null;
  const [cla, ins, p1, p2] = b;
  const data = b.length > 5 ? b.slice(5, 5 + b[4]) : new Uint8Array();
  const details: string[] = [];

  if (cla === 0x90) {
    const info = NATIVE[ins];
    if (!info) {
      return { name: `Native 0x${byteHex(ins)}`, description: 'Unknown native command.', risk: 'info', needsConfirm: false, details };
    }
    if ((ins === 0xad || ins === 0x8d) && data.length >= 7) {
      details.push(`File ${byteHex(data[0])}, offset ${readLe(data, 1, 3)}, length ${readLe(data, 4, 3)}`);
    } else if ((ins === 0xf5 || ins === 0xf6 || ins === 0x5f) && data.length >= 1) {
      details.push(`File ${byteHex(data[0])}`);
    } else if ((ins === 0x71 || ins === 0x77 || ins === 0x64 || ins === 0xc4) && data.length >= 1) {
      details.push(`Key ${data[0]}`);
    } else if (ins === 0x5c && data.length >= 1) {
      const opt: Record<number, string> = { 0x00: 'PICC configuration (Random ID)', 0x04: 'Secure messaging config', 0x05: 'Capability data (LRP)', 0x0a: 'Failed-auth counter', 0x0b: 'HW configuration' };
      details.push(`Option ${byteHex(data[0])}: ${opt[data[0]] ?? 'unknown'}`);
    }
    if (p1 !== 0 || p2 !== 0) details.push('P1/P2 should be 00 00 for wrapped native commands.');
    const needsConfirm = ins === 0xc4 || ins === 0x5f || ins === 0x5c;
    return { ...info, needsConfirm, details };
  }

  if (cla === 0x00 && ISO_INS[ins]) {
    const info = ISO_INS[ins];
    if (ins === 0xa4) {
      const aid = Array.from(data).map(byteHex).join('');
      if (aid === 'D2760000850101') details.push('NDEF application (D2760000850101)');
      else if (aid === 'E103') details.push('Capability Container file (E103)');
      else if (aid === 'E104') details.push('NDEF file (E104)');
      else if (aid === 'E105') details.push('Proprietary file (E105)');
      else if (aid) details.push(`Target ${aid}`);
    } else {
      details.push(`Offset ${(p1 << 8) | p2}`);
    }
    return { ...info, needsConfirm: false, details };
  }

  if (cla === 0xff && ins === 0xca) {
    return { name: 'Reader GetData (UID)', description: 'PC/SC pseudo-APDU returning the anticollision UID.', risk: 'info', needsConfirm: false, details };
  }
  return null;
}
