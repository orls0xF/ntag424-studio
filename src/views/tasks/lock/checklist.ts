// State of the "Before you lock" checklist of the Lock forever task. Created
// once by the task (so it survives Back/Continue between steps) and passed to
// LockChecklist.vue.

import { computed, reactive, watch } from 'vue';
import * as api from '../../../lib/api';
import { pickBackupPath } from '../../../lib/dialogs';
import { plainError } from '../../../lib/plainErrors';
import { app, call, tagUid } from '../../../state/app';
import { useTagSummary } from '../../../state/summary';
import { LINK_FILE, keyRefFor, vaultHasKey } from './lockPlan';
import { testedRecently } from '../secure-link/lastTest';

export type ItemId = 'keys' | 'link' | 'test' | 'backup';
/** ok = done; fail = known problem; todo = not checked yet; busy = being checked. */
export type ItemStatus = 'ok' | 'fail' | 'todo' | 'busy';

/** Outcome of the quick secure-link test. */
export type TestState = 'idle' | 'running' | 'valid' | 'invalid' | 'unsure';

export function useLockChecklist() {
  const { summary, checkKeys } = useTagSummary();

  const recent = testedRecently(tagUid.value);
  const state = reactive({
    test: (recent ? 'valid' : 'idle') as TestState,
    /** Plain explanation of the last test result. */
    testNote: (recent ? 'Tested a few minutes ago, in “Set up a secure link”.' : null) as string | null,
    /** The link read during the test. */
    testUrl: null as string | null,
    /** True when the test used keys from the vault (false: factory keys). */
    testUsedVault: false,
    backup: 'none' as 'none' | 'made' | 'confirmed',
    backupBusy: false,
    backupError: null as string | null,
    /** Items the user chose to skip ("continue anyway"). */
    skip: { keys: false, link: false, test: false, backup: false } as Record<ItemId, boolean>,
  });

  // A different tag: everything learned about the previous one is void.
  watch(
    () => app.cardGeneration,
    () => {
      state.test = 'idle';
      state.testNote = null;
      state.testUrl = null;
      state.skip = { keys: false, link: false, test: false, backup: state.skip.backup };
    },
  );

  const status = computed<Record<ItemId, ItemStatus>>(() => {
    const keys: ItemStatus = summary.keys === 'custom' ? 'ok' : summary.keys === 'factory' ? 'fail' : summary.keys === 'checking' ? 'busy' : 'todo';
    const link: ItemStatus =
      summary.link.status === 'link' ? 'ok' : summary.loading && summary.link.status === 'unknown' ? 'busy' : 'fail';
    let test: ItemStatus;
    if (summary.loading && summary.link.status === 'unknown') test = 'busy';
    else if (!summary.link.dynamic) test = 'fail';
    else test = ({ idle: 'todo', running: 'busy', valid: 'ok', invalid: 'fail', unsure: 'todo' } as const)[state.test];
    const backup: ItemStatus = state.backup === 'none' ? 'todo' : 'ok';
    return { keys, link, test, backup };
  });

  /** Every item is done or explicitly skipped. */
  const ready = computed(() => (Object.keys(status.value) as ItemId[]).every((id) => status.value[id] === 'ok' || state.skip[id]));

  /**
   * Reads the link like a phone and checks its one-time code with the keys
   * (from the vault when it has them, else the factory keys). The check itself
   * happens on this computer; reading moves the tap counter on by one.
   */
  async function runTest(): Promise<void> {
    if (state.test === 'running') return;
    state.test = 'running';
    state.testNote = null;
    state.testUrl = null;
    const gen = app.cardGeneration;
    try {
      const fs = summary.fileSettings ?? (await call(() => api.fileGetSettings(LINK_FILE)));
      const sdm = fs.sdm;
      if (!fs.sdmEnabled || !sdm) {
        state.test = 'unsure';
        state.testNote = 'This tag has no secure link to test.';
        return;
      }
      const info = await call(() => api.ndefRead());
      const url = info.records.find((r) => r.uri)?.uri ?? null;
      if (gen !== app.cardGeneration) return;
      state.testUrl = url;
      if (!url) {
        state.test = 'unsure';
        state.testNote = 'The tag holds no link, so there is nothing to check.';
        return;
      }
      const uid = tagUid.value;
      const entries = app.vaultEntries;
      const metaNo = sdm.metaRead <= 4 ? sdm.metaRead : null;
      const fileNo = sdm.fileRead <= 4 ? sdm.fileRead : null;
      state.testUsedVault = [metaNo, fileNo].some((n) => n !== null && vaultHasKey(entries, uid, n));
      const r = await call(() =>
        api.sunVerify({
          url,
          sdm: JSON.parse(JSON.stringify(sdm)),
          metaReadKey: metaNo !== null ? keyRefFor(entries, uid, metaNo) : null,
          fileReadKey: fileNo !== null ? keyRefFor(entries, uid, fileNo) : null,
          lastCounter: null,
        }),
      );
      if (gen !== app.cardGeneration) return;
      if (r.verdict === 'valid' || r.verdict === 'replay') {
        state.test = 'valid';
        state.testNote = `It works: the code in the link matches ${state.testUsedVault ? 'your keys' : 'the factory keys'}${r.counter !== null ? ` (tap number ${r.counter})` : ''}.`;
      } else if (r.verdict === 'invalid' && !state.testUsedVault && !app.vault?.unlocked && summary.keys !== 'factory') {
        state.test = 'unsure';
        state.testNote = 'The link could not be checked without your keys. Unlock your keys and test again.';
      } else if (r.verdict === 'invalid') {
        state.test = 'invalid';
        state.testNote = 'The code in the link does not match your keys. A website could not tell this tag from a fake one.';
      } else {
        state.test = 'unsure';
        state.testNote = fileNo === null
          ? 'This secure link has no check code, so a website cannot verify it.'
          : 'The link does not contain everything needed for a check.';
      }
    } catch (e) {
      if (gen !== app.cardGeneration) return;
      state.test = 'unsure';
      state.testNote = plainError(e);
    } finally {
      if (state.test === 'running') state.test = 'idle';
    }
  }

  /** Writes a copy of the keys file where the user chooses. */
  async function backupNow(): Promise<void> {
    if (state.backupBusy) return;
    state.backupError = null;
    const dest = await pickBackupPath();
    if (!dest) return;
    state.backupBusy = true;
    try {
      await call(() => api.vaultBackup(dest));
      state.backup = 'made';
    } catch (e) {
      state.backupError = plainError(e);
    } finally {
      state.backupBusy = false;
    }
  }

  return { state, status, ready, runTest, backupNow, checkKeys };
}

export type LockChecklist = ReturnType<typeof useLockChecklist>;
