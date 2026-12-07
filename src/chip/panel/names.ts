// The real technical names used in the inspector, the wizards and the drawers
// (no metaphors): "File 02 · NDEF", "Key 0", "SDM", "R / W / RW / C".
//
//   fileName(2)        'File 02 · NDEF'
//   RIGHT_SHORT.read   'R'
//   RIGHT_NAME.change  'Change'

import type { FileNo } from '../../state/summary';
import type { Right } from '../keys';

/** Name of each file: number and type. */
export const FILE_NAMES: Record<FileNo, string> = {
  1: 'File 01 · CC',
  2: 'File 02 · NDEF',
  3: 'File 03 · Data',
};

/** 'File 02 · NDEF' */
export function fileName(n: FileNo): string {
  return FILE_NAMES[n];
}

/** Short name of an access right, as on the permission badges. */
export const RIGHT_SHORT: Record<Right, string> = { read: 'R', write: 'W', readWrite: 'RW', change: 'C' };

/** Full name of an access right. */
export const RIGHT_NAME: Record<Right, string> = { read: 'Read', write: 'Write', readWrite: 'Read & write', change: 'Change' };

/** Key state words. */
export const KEY_STATE: Record<string, string> = {
  factory: 'factory',
  custom: 'own',
  unknown: 'unknown',
  checking: 'checking…',
};
