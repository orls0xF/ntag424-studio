// Opens key 0 with the factory key as soon as a tag is placed, so a new tag
// shows what it holds without pressing Unlock. One attempt per placed tag,
// never repeated: a refused key counts as one wrong try on the tag, and a tag
// with its own key 0 is left alone. Off in Settings (autoUnlockFactory).

import { effectScope, watch } from 'vue';
import { unlock, summary } from '../chip/chipState';
import { app } from './app';
import { settings } from './settings';

let installed = false;
/** The card generation of the last attempt: one per placed tag. */
let triedFor = -1;

export function installAutoUnlock(): void {
  if (installed) return;
  installed = true;
  effectScope(true).run(() => {
    watch(
      () =>
        [
          settings.autoUnlockFactory,
          app.cardGeneration,
          summary.identified,
          summary.loading,
          summary.keys,
          app.session,
          app.modal,
          app.authOpen,
        ] as const,
      async () => {
        if (!settings.autoUnlockFactory || triedFor === app.cardGeneration) return;
        if (!summary.identified || summary.loading || app.session) return;
        // A dialog or task owns the tag meanwhile; a known own key is never tried.
        if (app.modal || app.authOpen || summary.keys === 'custom') return;
        triedFor = app.cardGeneration;
        await unlock(0, { kind: 'default' });
      },
      { immediate: true },
    );
  });
}
