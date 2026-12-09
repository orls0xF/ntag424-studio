// Reveal / copy of a key saved in "Your keys", the same flow as the vault
// drawer (src/views/VaultView.vue): masked by default, revealed on request with
// vault_reveal_key, masked again by itself after settings.revealSeconds (0 = never), when the vault
// locks, when the tag changes, and when the component goes away. Copying puts
// the key on the clipboard and says so.
//
//   const r = useReveal();
//   r.shown.value      the revealed hex (or null)   r.left.value   seconds before it is masked again
//   r.toggle(uid, rec) r.hide()   r.copy(uid, rec)

import { onBeforeUnmount, ref, watch } from 'vue';
import * as api from '../../lib/api';
import type { VaultKeyMeta } from '../../lib/types';
import { copyText } from '../../lib/clipboard';
import { app, run } from '../../state/app';
import { toast } from '../../state/toasts';
import { settings } from '../../state/settings';

/** Default; the live value is settings.revealSeconds. */
export const REVEAL_SECONDS = 20;

export function useReveal() {
  const shown = ref<string | null>(null);
  const shownId = ref<string | null>(null);
  const left = ref(0);
  const busy = ref(false);
  let ticker: ReturnType<typeof setInterval> | undefined;

  function hide(): void {
    shown.value = null;
    shownId.value = null;
    left.value = 0;
    if (ticker) clearInterval(ticker);
    ticker = undefined;
  }

  async function toggle(uid: string, rec: VaultKeyMeta): Promise<void> {
    if (shown.value !== null && shownId.value === rec.id) {
      hide();
      return;
    }
    busy.value = true;
    try {
      const hex = await run(() => api.vaultRevealKey(uid, rec.keyNo, rec.id), { context: 'Reveal key', noSessionSync: true });
      if (!hex) return;
      hide();
      shown.value = hex;
      shownId.value = rec.id;
      left.value = settings.revealSeconds;
      if (left.value > 0) ticker = setInterval(() => {
        left.value -= 1;
        if (left.value <= 0) hide();
      }, 1000);
    } finally {
      busy.value = false;
    }
  }

  async function copy(uid: string, rec: VaultKeyMeta): Promise<void> {
    const hex = await run(() => api.vaultRevealKey(uid, rec.keyNo, rec.id), { context: 'Copy key', noSessionSync: true });
    if (!hex) return;
    if (await copyText(hex)) toast('ok', `Key ${rec.keyNo} copied`, 'Clear the clipboard when done.');
    else toast('error', 'Copy failed', 'Clipboard unavailable.');
  }

  watch(
    () => [app.vault?.unlocked, app.cardGeneration],
    () => hide(),
  );
  onBeforeUnmount(hide);

  return { shown, shownId, left, busy, toggle, hide, copy };
}
