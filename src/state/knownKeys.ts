// Key values this app run already has in hand for the tag on the reader: the
// factory key once the tag accepted it, a key typed to unlock, or a key set
// with Replace. Memory only, never written anywhere; forgotten when another tag
// is placed. "Your keys" (the encrypted vault file) is the separate, optional
// backup: see KeyInspector's "Save to Your keys".

import { reactive, watch } from 'vue';
import type { KeyRef } from '../lib/types';
import { app, tagUid } from './app';

/** Where the value came from. */
export type KnownSource = 'factory' | 'typed' | 'replaced';

export interface KnownKey {
  hex: string;
  source: KnownSource;
}

const known = reactive<Record<number, KnownKey>>({});
/** How each key was last unlocked on this tag (factory, typed, or a saved key): to open it again without asking. */
const unlocked = reactive<Record<number, KeyRef>>({});

/** The factory key: 16 × 00. */
export const FACTORY_KEY_HEX = '0'.repeat(32);

export function rememberKey(keyNo: number, hex: string, source: KnownSource): void {
  known[keyNo] = { hex: hex.toUpperCase(), source };
  // A new value on the tag: how the key was unlocked before no longer opens it.
  if (source === 'replaced') delete unlocked[keyNo];
}

export function knownKey(keyNo: number): KnownKey | null {
  return known[keyNo] ?? null;
}

/** The tag accepted `ref` for key `keyNo`: remember how, and the value when it is not a saved key. */
export function rememberUnlock(keyNo: number, ref: KeyRef): void {
  if (ref.kind === 'default') rememberKey(keyNo, FACTORY_KEY_HEX, 'factory');
  else if (ref.kind === 'hex') {
    const hex = ref.hex.replace(/\s+/g, '').toUpperCase();
    if (known[keyNo]?.hex !== hex) rememberKey(keyNo, hex, 'typed');
  }
  unlocked[keyNo] = { ...ref };
}

/**
 * A key reference that opens key `keyNo` again with nothing asked: how it was
 * unlocked before (a saved key only while Your keys is unlocked), else its known value.
 */
export function reopenRef(keyNo: number): KeyRef | null {
  const k = known[keyNo];
  if (k) return k.source === 'factory' ? { kind: 'default' } : { kind: 'hex', hex: k.hex };
  const u = unlocked[keyNo];
  return u && (u.kind !== 'vault' || app.vault?.unlocked) ? u : null;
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

/** Forgets every key value (another tag; or the demo swapped the simulated tag for a fresh one with the same serial number). */
export function forgetKnownKeys(): void {
  for (const k of Object.keys(known)) delete known[Number(k)];
  for (const k of Object.keys(unlocked)) delete unlocked[Number(k)];
}
watch(tagUid, (uid, old) => {
  if (uid !== null && old !== null && uid !== old) forgetKnownKeys();
});
