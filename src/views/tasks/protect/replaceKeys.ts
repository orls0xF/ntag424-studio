// Orchestration of the "Replace all keys" task: replaces the chosen keys of the
// tag on the reader (each row can be skipped; new value random by default and
// editable, version and old value editable), one key_change call per key,
// keys 1..4 first and the master key (key 0) last.
//
// With Your keys unlocked every call is save-first in the backend: the new key
// is written to the vault as pending before ChangeKey, then verified and marked
// active. Without it the new values exist only in this window (state/knownKeys):
// keys 1–4 go through as they are, Key 0 needs the typed NO BACKUP (Ack
// no_backup). When something fails it stops at once and
// records, per key, what is known: saved to the vault, written to the tag
// (true, false, or null = unknown) and verified. `resume()` carries on from the
// first unfinished key: a key whose new value may be on the tag is first tested
// with its pending vault record, so the tag is never sent a key it already has.

import { verifyKeyChange } from '../../../state/settings';
import { computed, reactive } from 'vue';
import * as api from '../../../lib/api';
import type { ChangeKeyRequest, KeyRef, VaultEntry, VaultKeyMeta } from '../../../lib/types';
import { isCardGone, toAppError } from '../../../lib/errors';
import { plainError } from '../../../lib/plainErrors';
import { app, call, cardReady, refreshVault, tagUid } from '../../../state/app';
import { useTagSummary } from '../../../state/summary';
import { isFactoryRecord, knownKey, randomKeyHex, rememberKey } from '../../../state/knownKeys';
import { keyVersions } from '../../../chip/keysui/keyFacts';

/** Order of the key changes: the master key last, because it is needed to change the others. */
export const KEY_ORDER = [1, 2, 3, 4, 0] as const;

/** Name of a key slot: 'Key 0'. */
export function keyLabel(keyNo: number): string {
  return `Key ${keyNo}`;
}

/** Joins labels as "A, B and C". */
export function listLabels(labels: string[]): string {
  if (labels.length <= 1) return labels.join('');
  return `${labels.slice(0, -1).join(', ')} and ${labels[labels.length - 1]}`;
}

/** Where the keys the tag holds now come from. */
export type KeySource = 'factory' | 'saved';

/** Progress of one key. */
export interface KeyRow {
  keyNo: number;
  /** The key the tag holds now, as best known: the old key (keys 1..4) or the master key used to authenticate (key 0). */
  current: KeyRef;
  /** The current key is a factory key (for the review text). */
  currentIsFactory: boolean;
  /** Replace this key (false = skip it). */
  include: boolean;
  /** The new value, 32 hex (random by default, editable). */
  newHex: string;
  /** Typed old value (keys 1..4), overrides `current` when it is 32 hex. */
  oldHex: string;
  /** Version number given to the new key (0–255). */
  version: number;
  phase: 'waiting' | 'working' | 'done' | 'stopped';
  /** The new key is in the vault. */
  saved: boolean;
  /** The tag accepted the new key: true, false, or null when it is not known. */
  written: boolean | null;
  /** The app authenticated with the new key. */
  verified: boolean;
  /** Vault record of the new key while it is not verified (pending). */
  pendingId: string | null;
}

/** Why the run stopped. */
export interface RunFailure {
  keyNo: number;
  message: string;
  /** The vault is locked: it must be unlocked before trying again. */
  vaultLocked: boolean;
  /** The tag on the reader is not the one the task started with. */
  otherTag: boolean;
  /** The tag left the reader: `message` then only says so, the view adds what to do. */
  tagGone: boolean;
}

const NOTE = 'Replace all keys';
const HEX32 = /^[0-9A-F]{32}$/;

/** The old key a row sends: the typed value when given, else what is known. */
export function oldKeyOf(row: KeyRow): KeyRef {
  const h = row.oldHex.replace(/\s+/g, '').toUpperCase();
  return HEX32.test(h) ? { kind: 'hex', hex: h } : row.current;
}

/** Why a row cannot be sent as it is, or null. */
export function rowProblem(row: KeyRow): string | null {
  if (!row.include) return null;
  if (!HEX32.test(row.newHex.replace(/\s+/g, '').toUpperCase())) return 'New value: 32 hex';
  if (!Number.isInteger(row.version) || row.version < 0 || row.version > 255) return 'Version: 0–255';
  const o = row.oldHex.replace(/\s+/g, '');
  if (o && !HEX32.test(o.toUpperCase())) return 'Old value: 32 hex';
  return null;
}

/** The record a vault reference without id resolves to: the active one, else the newest pending one. */
export function currentRecord(entry: VaultEntry | null | undefined, keyNo: number, activeOnly = false): VaultKeyMeta | null {
  const keys = entry?.keys.filter((k) => k.keyNo === keyNo) ?? [];
  const active = keys.find((k) => k.status === 'active');
  if (active || activeOnly) return active ?? null;
  return keys.filter((k) => k.status === 'pending').sort((a, b) => b.createdAt.localeCompare(a.createdAt))[0] ?? null;
}

/** The newest pending record of a key when it is newer than `than` (or there is no `than`): an interrupted change may have put it on the tag. */
export function newerPending(entry: VaultEntry | null | undefined, keyNo: number, than: VaultKeyMeta | null): VaultKeyMeta | null {
  const p = entry?.keys
    .filter((k) => k.keyNo === keyNo && k.status === 'pending')
    .sort((a, b) => b.createdAt.localeCompare(a.createdAt))[0];
  return p && (!than || p.createdAt > than.createdAt) ? p : null;
}

/** The vault entry of a tag, if any. */
export function vaultEntryFor(uid: string | null): VaultEntry | null {
  return uid ? (app.vaultEntries.find((e) => e.uid === uid) ?? null) : null;
}

/**
 * Builds the plan. The master key is the factory key or the saved one, as found
 * by the check step (`master`). For keys 1..4 the old value is the active vault
 * record when there is one (it may hold a key changed by an earlier run), else
 * the factory key.
 */
export function buildRows(uid: string, source: KeySource, master: KeyRef): KeyRow[] {
  const entry = vaultEntryFor(uid);
  return KEY_ORDER.map((n) => {
    const rec = currentRecord(entry, n, n !== 0);
    // Keys 1..4: a newer pending record means an earlier change was interrupted; the run tests it first.
    const pending = n === 0 ? null : newerPending(entry, n, rec);
    const known = knownKey(n);
    let current: KeyRef;
    let currentIsFactory: boolean;
    if (n === 0) {
      current = master;
      currentIsFactory = source === 'factory';
    } else if (known) {
      current = { kind: 'hex', hex: known.hex };
      currentIsFactory = known.source === 'factory';
    } else if (rec) {
      current = { kind: 'vault', uid, keyNo: n, id: rec.id };
      currentIsFactory = isFactoryRecord(rec);
    } else {
      current = { kind: 'default' };
      currentIsFactory = true;
    }
    // The next version after the one read from the tag (else the saved one).
    const base = keyVersions[n]?.value ?? rec?.version ?? 0;
    return {
      keyNo: n,
      current,
      currentIsFactory,
      include: true,
      newHex: randomKeyHex(),
      oldHex: '',
      version: Math.min(255, base + 1),
      phase: 'waiting',
      saved: !!pending,
      written: pending ? null : false,
      verified: false,
      pendingId: pending?.id ?? null,
    };
  });
}

/** Ids of the pending vault records of one key of a tag. */
function pendingIds(uid: string, keyNo: number): Set<string> {
  return new Set(vaultEntryFor(uid)?.keys.filter((k) => k.keyNo === keyNo && k.status === 'pending').map((k) => k.id) ?? []);
}

/** The runner of one task opening. */
export function useKeyReplacement() {
  const { noteKeys } = useTagSummary();

  const state = reactive({
    uid: null as string | null,
    rows: [] as KeyRow[],
    /** Typed NO BACKUP for Key 0 when Your keys is locked. */
    phrase: '',
    running: false,
    started: false,
    failure: null as RunFailure | null,
    /** Card generation of the tag known to be the right one (see confirmSameTag). */
    gen: -1,
  });

  const finished = computed(() => state.rows.some((r) => r.include) && state.rows.every((r) => !r.include || r.phase === 'done'));
  /** Something may have been written to the tag or the vault. */
  const touched = computed(() => state.rows.some((r) => r.saved || r.written !== false || r.phase === 'done'));

  function prepare(uid: string, source: KeySource, master: KeyRef): void {
    state.uid = uid;
    state.rows = buildRows(uid, source, master);
    state.started = false;
    state.failure = null;
    state.gen = app.cardGeneration;
  }

  /**
   * The tag left the reader since the run was prepared (or last confirmed) and
   * hides its serial number: authenticate with a key this tag is known to hold
   * (a key already replaced in this run, else the master key, which is changed
   * last) and read its real serial number. Returns false when it is another tag.
   */
  async function confirmSameTag(uid: string, master: KeyRef): Promise<boolean> {
    const doneRow = state.rows.find((r) => r.include && r.phase === 'done');
    const keyNo = doneRow ? doneRow.keyNo : 0;
    const key: KeyRef = doneRow ? { kind: 'hex', hex: doneRow.newHex.toUpperCase() } : master;
    try {
      await call(() => api.auth(keyNo, key));
    } catch (e) {
      if (toAppError(e).sw === 0x91ae) return false;
      throw e;
    }
    const real = await call(() => api.tagGetCardUid());
    await call(() => api.authLogout()).catch(() => undefined);
    if (real !== uid) return false;
    app.realUid = real;
    state.gen = app.cardGeneration;
    return true;
  }

  function stop(row: KeyRow, message: string, extra: Partial<RunFailure> = {}): void {
    if (row.phase === 'working') row.phase = 'stopped';
    state.failure = { keyNo: row.keyNo, message, vaultLocked: false, otherTag: false, tagGone: false, ...extra };
  }

  /**
   * A new key may be on the tag (pending in the vault): authenticate with it.
   * Accepted: the tag holds it, so it is marked active and the key is done.
   * Refused as a wrong key: the tag kept the old key, so the pending record is
   * retired (kept in the history) and the key is changed again. Any other error is thrown.
   */
  async function settlePending(row: KeyRow, uid: string): Promise<boolean> {
    const id = row.pendingId;
    if (!id) return false;
    try {
      await call(() => api.auth(row.keyNo, { kind: 'vault', uid, keyNo: row.keyNo, id }));
    } catch (e) {
      if (toAppError(e).sw !== 0x91ae) throw e;
      await call(() => api.vaultSetKeyStatus(uid, row.keyNo, id, 'retired'));
      Object.assign(row, { pendingId: null, saved: false, written: false, verified: false });
      return false;
    }
    await call(() => api.vaultSetKeyStatus(uid, row.keyNo, id, 'active'));
    try {
      await call(() => api.authLogout());
    } catch {
      /* the session ends with the next command anyway */
    }
    Object.assign(row, { pendingId: null, saved: true, written: true, verified: true, phase: 'done' });
    return true;
  }

  /** Changes one key. Returns false when the run must stop (the failure is recorded). */
  async function changeOne(row: KeyRow, uid: string, master: KeyRef): Promise<boolean> {
    const before = pendingIds(uid, row.keyNo);
    const hex = row.newHex.replace(/\s+/g, '').toUpperCase();
    const vaultOpen = !!app.vault?.unlocked;
    const req: ChangeKeyRequest = {
      keyNo: row.keyNo,
      newKey: { kind: 'hex', hex },
      oldKey: row.keyNo === 0 ? null : oldKeyOf(row),
      newKeyVersion: row.version,
      masterKey: master,
      note: NOTE,
    };
    try {
      // Without Your keys: Key 1–4 go through, Key 0 only with the typed NO BACKUP.
      const allow = vaultOpen ? [] : row.keyNo === 0 ? api.ackFor(state.phrase) : (['no_backup'] as api.Ack[]);
      const r = await call(() => api.keyChange(req, allow, verifyKeyChange.value));
      rememberKey(row.keyNo, hex, 'replaced'); // ChangeKey answered OK: the tag holds it (verified or not)
      row.saved = r.savedToVault;
      row.written = true;
      row.verified = r.verified;
      row.pendingId = r.pendingKeyId;
      if (r.verified && r.savedToVault && r.pendingKeyId) {
        // The tag holds the new key, but the backend could not mark it as in use: do it here,
        // or every later use of "the saved key" would pick the old one.
        try {
          await call(() => api.vaultSetKeyStatus(uid, row.keyNo, r.pendingKeyId!, 'active'));
          await refreshVault();
          row.pendingId = null;
        } catch {
          stop(
            row,
            `New ${keyLabel(row.keyNo)} works but is still pending in Your keys. Try again.`,
          );
          return false;
        }
      }
      if (r.verified) {
        row.phase = 'done';
        return true;
      }
      stop(row, 'Tag removed before verification.', { tagGone: true });
      return false;
    } catch (e) {
      const err = toAppError(e);
      await refreshVault();
      const fresh = [...pendingIds(uid, row.keyNo)].find((id) => !before.has(id)) ?? null;
      if (err.sw === 0x911e && fresh) {
        // The tag rejected the old value: it did not take the new key. Keep the record, but not as pending.
        await call(() => api.vaultSetKeyStatus(uid, row.keyNo, fresh, 'retired')).catch(() => undefined);
        Object.assign(row, { saved: false, written: false, pendingId: null });
        stop(row, `Old ${keyLabel(row.keyNo)} refused. Nothing changed for it.`);
        return false;
      }
      Object.assign(row, { saved: !!fresh, written: fresh ? null : false, pendingId: fresh });
      if (err.code === 'confirmation_required') {
        stop(row, `Type ${api.CONFIRM.noBackup}. Nothing changed.`);
      } else if (err.code === 'vault' && /locked/i.test(err.message)) {
        stop(row, 'Your keys locked. Nothing changed.', { vaultLocked: true });
      } else if (isCardGone(err)) {
        stop(row, 'Tag removed.', { tagGone: true });
      } else {
        stop(row, plainError(err));
      }
      return false;
    }
  }

  /** Runs, or resumes, from the first key that is not done. */
  async function resume(): Promise<void> {
    const uid = state.uid;
    if (!uid || state.running || finished.value) return;
    state.running = true;
    state.started = true;
    state.failure = null;
    const master = state.rows.find((r) => r.keyNo === 0)!.current;
    try {
      for (const row of state.rows) {
        if (!row.include || row.phase === 'done') continue;
        await refreshVault();
        if (!cardReady.value) {
          stop(row, 'No tag.', { tagGone: true });
          return;
        }
        const otherTag = () => stop(row, 'Different tag. Put the original back.', { otherTag: true });
        if (tagUid.value && tagUid.value !== uid) {
          otherTag();
          return;
        }
        row.phase = 'working';
        try {
          if (!tagUid.value && app.cardGeneration !== state.gen && !(await confirmSameTag(uid, master))) {
            otherTag();
            return;
          }
          if (row.pendingId && (await settlePending(row, uid))) continue;
        } catch (e) {
          if (isCardGone(toAppError(e))) stop(row, 'Tag removed.', { tagGone: true });
          else stop(row, plainError(e));
          return;
        }
        if (!(await changeOne(row, uid, master))) return;
      }
      if (state.rows.every((r) => r.include)) noteKeys('custom', 'all');
    } finally {
      state.running = false;
      void refreshVault();
    }
  }

  return { state, finished, touched, prepare, resume };
}
