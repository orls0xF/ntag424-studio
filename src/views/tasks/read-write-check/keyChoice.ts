// Where the user says a tag's keys come from, in the guided tasks: saved in
// "Your keys" (the vault), the factory keys, or typed/pasted by hand.

import type { KeyRef, VaultEntry } from '../../../lib/types';

/** The user's choice of keys. */
export type KeyChoice =
  /** Keys saved in the vault. `uid` = the saved tag to use; null = try every saved tag. */
  | { source: 'vault'; uid: string | null }
  /** The factory keys (16 zero bytes). */
  | { source: 'factory' }
  /** Typed keys (32 hex digits). `second` is a different key for the signature, when given. */
  | { source: 'paste'; first: string; second: string | null };

/** Display name of a saved tag: its label, or its serial number. */
export function entryName(e: VaultEntry): string {
  return e.label.trim() || `Tag ${e.uid}`;
}

/** Key numbers that have a usable (active or pending) key saved for this tag. */
export function savedSlots(e: VaultEntry): number[] {
  const slots = new Set(e.keys.filter((k) => k.status === 'active' || k.status === 'pending').map((k) => k.keyNo));
  return [...slots].sort((a, b) => a - b);
}

/** A key reference for one key number of a fixed (non-vault) choice. `second` picks the signature key of a pasted pair. */
export function fixedKeyRef(choice: KeyChoice, second = false): KeyRef | null {
  if (choice.source === 'factory') return { kind: 'default' };
  if (choice.source === 'paste') return { kind: 'hex', hex: (second && choice.second) || choice.first };
  return null;
}

/** A key reference to a saved key. */
export function vaultKeyRef(uid: string, keyNo: number): KeyRef {
  return { kind: 'vault', uid, keyNo };
}
