// Status word descriptions (ISO 7816-4 and NTAG 424 DNA native 91xx codes).

import { swHex } from './hex';

const NATIVE: Record<number, string> = {
  0x00: 'Successful operation',
  0x0c: 'No change',
  0x90: 'Successful operation (Read_Sig)',
  0x0e: 'Out of EEPROM / memory',
  0x1c: 'Illegal command code',
  0x1e: 'Integrity error (CRC or MAC)',
  0x40: 'No such key',
  0x7e: 'Length error',
  0x9d: 'Permission denied',
  0x9e: 'Parameter error',
  0xad: 'Authentication delay',
  0xae: 'Authentication error',
  0xaf: 'Additional frame expected',
  0xbe: 'Boundary error',
  0xca: 'Command aborted',
  0xee: 'Memory error',
  0xf0: 'File not found',
};

const ISO: Record<number, string> = {
  0x9000: 'Success',
  0x6700: 'Wrong length',
  0x6581: 'Memory failure',
  0x6982: 'Security status not satisfied',
  0x6985: 'Conditions of use not satisfied',
  0x6a80: 'Incorrect parameters in the data field',
  0x6a82: 'File or application not found',
  0x6a86: 'Incorrect P1 or P2',
  0x6a87: 'Lc inconsistent with P1-P2',
  0x6c00: 'Wrong Le field',
  0x6d00: 'Instruction not supported',
  0x6e00: 'Class not supported',
  0x6f00: 'No precise diagnosis',
};

/** Short English description of a status word, or `null` when unknown. */
export function describeSw(sw: number): string | null {
  if ((sw & 0xff00) === 0x9100) return NATIVE[sw & 0xff] ?? null;
  if (ISO[sw]) return ISO[sw];
  if ((sw & 0xff00) === 0x6100) return `${sw & 0xff} more bytes available`;
  if ((sw & 0xff00) === 0x6c00) return `Wrong Le, expected ${sw & 0xff}`;
  return null;
}

/** True for 9000 and 9100, and 9190 (how a real chip answers Read_Sig). */
export function isSuccessSw(sw: number | null): boolean {
  return sw === 0x9000 || sw === 0x9100 || sw === 0x9190;
}

/** True for 91AF (more frames). */
export function isMoreFramesSw(sw: number | null): boolean {
  return sw === 0x91af;
}

/** `91AE · Authentication error` */
export function swLabel(sw: number): string {
  const d = describeSw(sw);
  return d ? `${swHex(sw)} · ${d}` : swHex(sw);
}
