// Key values this app run already has in hand for the tag on the reader: the
// factory key once the tag accepted it, a key typed to unlock, or a key set
// with Replace. Memory only, never written anywhere; forgotten when another tag
// is placed. "Your keys" (the encrypted vault file) is the separate, optional
// backup: see KeyInspector's "Save to Your keys".

import { reactive, watch } from 'vue';
import { tagUid } from './app';

/** Where the value came from. */
export type KnownSource = 'factory' | 'typed' | 'replaced';

export interface KnownKey {
  hex: string;
  source: KnownSource;
}

const known = reactive<Record<number, KnownKey>>({});

/** The factory key: 16 × 00. */
export const FACTORY_KEY_HEX = '0'.repeat(32);

export function rememberKey(keyNo: number, hex: string, source: KnownSource): void {
  known[keyNo] = { hex: hex.toUpperCase(), source };
}

export function knownKey(keyNo: number): KnownKey | null {
  return known[keyNo] ?? null;
}

/** Note of a Your keys record that holds the factory key: the explicit "factory" state (a version number says nothing). */
export const FACTORY_NOTE = 'factory';

/** True when a saved record was filed as the factory key. */
export function isFactoryRecord(rec: { note: string | null } | null | undefined): boolean {
  return rec?.note === FACTORY_NOTE;
}

/** The note to file a key value with: FACTORY_NOTE for the factory key, else `note`. */
export function noteForKey(hex: string, note: string | null): string | null {
  return hex.replace(/\s+/g, '').toUpperCase() === FACTORY_KEY_HEX ? FACTORY_NOTE : note;
}

/** A fresh random AES-128 key, uppercase hex (Web Crypto CSPRNG). */
export function randomKeyHex(): string {
  const b = new Uint8Array(16);
  crypto.getRandomValues(b);
  return Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('').toUpperCase();
}

watch(tagUid, (uid, old) => {
  if (uid !== null && old !== null && uid !== old) for (const k of Object.keys(known)) delete known[Number(k)];
});
