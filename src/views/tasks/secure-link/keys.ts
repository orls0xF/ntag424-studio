// Whether the secure link can use the tag's own keys: the master key must no
// longer be the factory key, and the keys it needs (master, p and c keys) must
// be saved in the unlocked vault ("Your keys") for this tag.

import { computed, type ComputedRef } from 'vue';
import { app, tagUid, tagVaultEntry } from '../../../state/app';
import { useTagSummary } from '../../../state/summary';
import { LINK_KEYS } from './secureLink';

/** Where the keys prerequisite stands. */
export type KeysReadiness =
  | { state: 'no-tag' }
  | { state: 'unknown' }
  | { state: 'checking' }
  /** The tag still has the factory keys. */
  | { state: 'factory' }
  /** Own keys, but the tag hides its serial number, so its saved keys cannot be found. */
  | { state: 'hidden-uid' }
  /** Own keys, but there is no vault on this computer. */
  | { state: 'no-vault' }
  | { state: 'vault-locked' }
  /** Own keys, but the master key of this tag is not in the vault. */
  | { state: 'missing-master' }
  /** Own keys and the master key is saved, but not both keys the secure link uses. */
  | { state: 'missing-link-keys' }
  /** Own keys, all saved: ready. */
  | { state: 'ready'; uid: string };

const NEEDED = [LINK_KEYS.master, LINK_KEYS.picc, LINK_KEYS.mac];

/** True when the unlocked vault has active (in use) records of every key the secure link needs for `uid`. */
function hasActive(uid: string | null): boolean {
  if (!uid || !app.vault?.unlocked) return false;
  const active = new Set((tagVaultEntry.value?.keys ?? []).filter((k) => k.status === 'active' && k.version > 0).map((k) => k.keyNo));
  return NEEDED.every((n) => active.has(n));
}

/** Reactive readiness of the keys for the secure link. */
export function useKeysReadiness(): ComputedRef<KeysReadiness> {
  const { summary } = useTagSummary();
  return computed<KeysReadiness>(() => {
    if (!summary.present) return { state: 'no-tag' };
    // Keys already saved as in use for this tag: no need to try the factory key (it would count as a wrong try).
    if (summary.keys === 'unknown') return hasActive(tagUid.value) ? { state: 'ready', uid: tagUid.value! } : { state: 'unknown' };
    if (summary.keys === 'checking') return { state: 'checking' };
    if (summary.keys === 'factory') return { state: 'factory' };
    const uid = tagUid.value;
    if (!uid) return { state: 'hidden-uid' };
    if (!app.vault?.exists) return { state: 'no-vault' };
    if (!app.vault.unlocked) return { state: 'vault-locked' };
    const saved = new Set((tagVaultEntry.value?.keys ?? []).filter((k) => k.status !== 'retired').map((k) => k.keyNo));
    if (!saved.has(LINK_KEYS.master)) return { state: 'missing-master' };
    if (!NEEDED.every((n) => saved.has(n))) return { state: 'missing-link-keys' };
    return { state: 'ready', uid };
  });
}
