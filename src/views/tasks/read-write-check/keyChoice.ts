// Where the user says a tag's keys come from, in the guided tasks: saved in
// "Your keys" (the vault), the factory keys, typed/pasted by hand, a value
// already known in this window (state/knownKeys.ts), or the key unlocked now.

import * as api from '../../../lib/api';
import type { KeyRef, VaultEntry } from '../../../lib/types';
import { app, call } from '../../../state/app';
import { reopenRef, rememberUnlock } from '../../../state/knownKeys';

/** The user's choice of keys. */
export type KeyChoice =
  /** Keys saved in the vault. `uid` = the saved tag to use; null = try every saved tag. */
  | { source: 'vault'; uid: string | null }
  /** The factory keys (16 zero bytes). */
  | { source: 'factory' }
  /** Typed keys (32 hex digits). `second` is a different key for the signature, when given. */
  | { source: 'paste'; first: string; second: string | null }
  /** A value known in this window (typed or set with Replace earlier). */
  | { source: 'known'; hex: string }
  /** The key unlocked now (the open session): no new authentication. */
  | { source: 'session' };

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
  if (choice.source === 'known') return { kind: 'hex', hex: choice.hex };
  return null;
}

/** The key reference of a choice for key `keyNo` of tag `uid` (vault: the chosen saved tag, else `uid`). Null for the session. */
export function choiceKeyRef(choice: KeyChoice | null, keyNo: number, uid: string | null): KeyRef | null {
  if (!choice) return null;
  if (choice.source === 'vault') {
    const u = choice.uid ?? uid;
    return u ? vaultKeyRef(u, keyNo) : null;
  }
  return fixedKeyRef(choice);
}

/**
 * Opens key `keyNo` for the next commands: nothing when the choice is the
 * session already unlocked with that key, else one authentication. A typed
 * or factory key the tag accepted is remembered for this window.
 */
export async function openWith(keyNo: number, choice: KeyChoice, uid: string | null): Promise<void> {
  if (choice.source === 'session' && app.session?.keyNo === keyNo) return;
  // The unlocked key was closed since (e.g. by reading a secure link): open it again the way it was opened.
  const ref = choice.source === 'session' ? reopenRef(keyNo) : choiceKeyRef(choice, keyNo, uid);
  if (!ref) throw { code: 'input', message: choice.source === 'session' ? `Key ${keyNo} not unlocked` : `Key ${keyNo}: no key chosen`, sw: null };
  await call(() => api.auth(keyNo, ref));
  rememberUnlock(keyNo, ref);
}

/** A key reference to a saved key. */
export function vaultKeyRef(uid: string, keyNo: number): KeyRef {
  return { kind: 'vault', uid, keyNo };
}
