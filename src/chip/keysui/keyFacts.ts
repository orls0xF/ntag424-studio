// What the key inspector knows about each key slot, beyond its state
// (factory / yours / unknown, from src/state/summary.ts):
//
//   keyEvidence[n]       how the state was learned: which attempt, when (never any key bytes)
//   evidenceText(n)      that, in one plain sentence
//   keyVersions[n]       the key version read from the tag ({ value, note, loading }), undefined = not read
//   readKeyVersion(n)    reads it (GetKeyVersion: read-only, needs no key, keeps the unlocked key)
//   savedKey(n)          what "Your keys" holds for this tag and slot (records only, no bytes)
//
// Everything is forgotten when the tag leaves the reader or is replaced
// (app.cardGeneration), and per slot when that key is changed (api.onTagChange).

import { effectScope, reactive, watch } from 'vue';
import * as api from '../../lib/api';
import type { VaultKeyMeta } from '../../lib/types';
import { plainError } from '../../lib/plainErrors';
import { app, call, cardReady, tagVaultEntry } from '../../state/app';
import { useTagSummary } from '../../state/summary';
import { isKeyNo, keyLabel, type KeyNo } from '../keys';

/** How a key slot's state was learned. */
export type EvidenceKind =
  /** The tag accepted the factory key. */
  | 'factory-accepted'
  /** The tag refused the factory key (wrong key). */
  | 'factory-refused'
  /** The tag accepted a key typed or pasted by hand that is not the factory key. */
  | 'own-accepted'
  /** The tag accepted the key saved in "Your keys" (its bytes never reach the screen). */
  | 'vault-accepted'
  /** The key was replaced in this session and the tag accepted the new one. */
  | 'replaced';

export interface Evidence {
  kind: EvidenceKind;
  /** The new key put in by a replacement is the factory key (only for 'replaced'). */
  factory: boolean;
  /** When (ms since epoch). */
  at: number;
}

/** A key version read from the tag. */
export interface VersionRead {
  value: number | null;
  /** Plain message when it could not be read. */
  note: string | null;
  loading: boolean;
}

export const keyEvidence = reactive<Record<KeyNo, Evidence | null>>({ 0: null, 1: null, 2: null, 3: null, 4: null });
export const keyVersions = reactive<Partial<Record<KeyNo, VersionRead>>>({});

/** Slots whose key change just ended (the verifying authentication follows right after). */
const changedAt: Partial<Record<KeyNo, number>> = {};

function clearAll(): void {
  for (const n of [0, 1, 2, 3, 4] as KeyNo[]) {
    keyEvidence[n] = null;
    delete keyVersions[n];
    delete changedAt[n];
  }
}

function learn(o: api.AuthOutcome): void {
  if (!isKeyNo(o.keyNo) || !cardReady.value) return;
  const n = o.keyNo;
  const now = Date.now();
  if (o.ok) {
    const replaced = changedAt[n] !== undefined && now - changedAt[n]! < 4000;
    delete changedAt[n];
    let kind: EvidenceKind;
    if (replaced) kind = 'replaced';
    else if (o.factory === true) kind = 'factory-accepted';
    else if (o.factory === false) kind = 'own-accepted';
    else kind = 'vault-accepted';
    keyEvidence[n] = { kind, factory: replaced && o.factory === true, at: now };
  } else {
    delete changedAt[n];
    if (o.sw === 0x91ae && o.factory === true) keyEvidence[n] = { kind: 'factory-refused', factory: false, at: now };
  }
}

let installed = false;
function install(): void {
  if (installed) return;
  installed = true;
  useTagSummary();
  effectScope(true).run(() => {
    watch(() => app.cardGeneration, clearAll);
    api.onAuthOutcome(learn);
    api.onTagChange((change, detail) => {
      if (isKeyNo(detail.keyNo)) {
        const n = detail.keyNo;
        keyEvidence[n] = null;
        delete keyVersions[n];
        changedAt[n] = Date.now();
      } else if (change === 'keys') {
        clearAll();
      }
    });
  });
}
install();

function clock(at: number): string {
  return new Date(at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
}

/**
 * How the state of key `n` is known, in one plain sentence, or null when
 * nothing was tried yet (`state` is the summary's state for the slot).
 */
export function evidenceText(n: KeyNo, state: string): string | null {
  const e = keyEvidence[n];
  if (!e) {
    if (state === 'factory') return 'A guided task found the factory key here.';
    if (state === 'custom') return 'A guided task found that this tag has its own key here.';
    return null;
  }
  const at = ` (at ${clock(e.at)})`;
  switch (e.kind) {
    case 'factory-accepted':
      return `The tag accepted the factory key here${at}.`;
    case 'factory-refused':
      return `The tag refused the factory key here${at}, so it holds a key of its own.`;
    case 'own-accepted':
      return `The tag accepted a key you pasted${at}, and it is not the factory key.`;
    case 'vault-accepted':
      return state === 'factory'
        ? `The tag accepted the key saved in Your keys${at}. It was already known to be the factory key.`
        : `The tag accepted the key saved in Your keys${at}.`;
    case 'replaced':
      return e.factory ? `You put the factory key back here${at}, and the tag accepted it.` : `You replaced this key${at}, and the tag accepted the new one.`;
  }
}

/** True when nothing may talk to the tag from the chip screen now (a dialog, the console or the unlock dialog owns it). */
function busyElsewhere(): boolean {
  return !!app.modal || app.drawer === 'console' || app.authOpen;
}

/**
 * Reads the version of key `n` from the tag (GetKeyVersion). Read-only, needs
 * no key, and keeps the unlocked key. Does nothing while a dialog owns the tag.
 */
export async function readKeyVersion(n: KeyNo): Promise<void> {
  if (!cardReady.value || busyElsewhere() || keyVersions[n]?.loading) return;
  const gen = app.cardGeneration;
  keyVersions[n] = { value: keyVersions[n]?.value ?? null, note: null, loading: true };
  try {
    const v = await call(() => api.keyGetVersion(n));
    if (gen === app.cardGeneration) keyVersions[n] = { value: v, note: null, loading: false };
  } catch (e) {
    if (gen === app.cardGeneration) keyVersions[n] = { value: null, note: plainError(e), loading: false };
  }
}

/** The versions known for the five slots (null = not read), e.g. for the change-key wizard. */
export function knownVersions(): (number | null)[] {
  return ([0, 1, 2, 3, 4] as KeyNo[]).map((n) => keyVersions[n]?.value ?? null);
}

/** What "Your keys" holds for one slot of the tag on the reader. */
export interface SavedKey {
  /** The record a plain vault reference resolves to: the active key, else the newest pending one. */
  current: VaultKeyMeta | null;
  /** A pending record newer than the active one: a replacement may have been cut short. */
  newerPending: VaultKeyMeta | null;
  /** Older keys kept as history. */
  retired: number;
}

/** What "Your keys" holds for slot `n` of the tag on the reader (empty when the vault is locked or the tag unknown). */
export function savedKey(n: KeyNo): SavedKey {
  const keys = tagVaultEntry.value?.keys.filter((k) => k.keyNo === n) ?? [];
  const newest = (s: VaultKeyMeta['status']) => keys.filter((k) => k.status === s).sort((a, b) => b.createdAt.localeCompare(a.createdAt))[0] ?? null;
  const active = newest('active');
  const pending = newest('pending');
  return {
    current: active ?? pending,
    newerPending: active && pending && pending.createdAt > active.createdAt ? pending : null,
    retired: keys.filter((k) => k.status === 'retired').length,
  };
}

/** Name of the key for sentences: 'the master key' / 'Key 2'. */
export function keyName(n: KeyNo): string {
  return n === 0 ? 'the master key' : keyLabel(n);
}
