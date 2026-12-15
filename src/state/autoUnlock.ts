// As soon as a tag is placed, tries the factory key on every key, so the chip
// shows at once which keys are still factory and which are its own, leaves
// key 0 unlocked when it is the factory key (what it opens is read at once),
// and reads the files only another known key can read (file 03 with key 2).
// One attempt per key and per placed tag, never repeated: a refused key counts
// as one wrong try on the tag. Off in Settings (autoUnlockFactory).

import { effectScope, watch } from 'vue';
import { unlock, summary } from '../chip/chipState';
import { useTagSummary } from './summary';
import { app, syncSession } from './app';
import { settings } from './settings';

let installed = false;
/** The card generation of the last attempt: one per placed tag. */
let triedFor = -1;

/** Waits until the chip is not reading (what the unlocked key opens), at most 5 s. */
async function untilRead(): Promise<void> {
  for (let i = 0; i < 100 && summary.loading; i++) await new Promise((r) => setTimeout(r, 50));
}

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
        const generation = app.cardGeneration;
        triedFor = generation;
        // Keys 1-4: check and lock again (one session at a time), skipping the ones already known.
        const { checkKey, readWithKnownKeys } = useTagSummary();
        for (const keyNo of [1, 2, 3, 4]) {
          if (app.cardGeneration !== generation || !settings.autoUnlockFactory) return;
          if (summary.keyStates[keyNo] === 'unknown') await checkKey(keyNo);
        }
        // Then key 0, left unlocked: what it opens is read at once. The checks
        // above locked their keys again: read the session state afresh first.
        await syncSession();
        if (app.cardGeneration !== generation || app.session || app.modal || app.authOpen) return;
        if (summary.keyStates[0] !== 'custom') await unlock(0, { kind: 'default' });
        // Files only another known key can read (file 03 with key 2 at delivery): read them too.
        await untilRead();
        if (app.cardGeneration === generation && !app.modal && !app.authOpen) await readWithKnownKeys();
      },
      { immediate: true },
    );
  });
}
