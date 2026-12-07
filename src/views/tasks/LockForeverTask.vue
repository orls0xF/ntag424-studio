<script setup lang="ts">
// Guided task "Lock forever": makes the tag's link and its settings permanent.
//
//   1. What locking means        plain explanation, nothing is read or written
//   2. Before you lock           checklist with live status (keys, link, secure link test, backup)
//   3. What changes              new settings of the link file built from the current ones, before/after
//   4. Confirm                   exact CONFIRM.lockForever phrase; authenticate; ChangeFileSettings
//   5. Check                     read the settings back and say whether the tag is locked
//
// Only read access, the communication mode and the secure-link (SDM) settings
// are kept; write, read-write and change become "never" (F). Keys are not touched.
import { computed, ref, watch } from 'vue';
import { CircleAlert, CircleCheck, CircleX, LoaderCircle, Lock, LockOpen, Nfc } from '@lucide/vue';
import * as api from '../../lib/api';
import type { FileSettings, FileSettingsInput } from '../../lib/types';
import { isCardGone, toAppError } from '../../lib/errors';
import { plainError } from '../../lib/plainErrors';
import { app, call, tagUid } from '../../state/app';
import { useTagSummary } from '../../state/summary';
import Explain from '../../components/Explain.vue';
import RiskNotice from '../../components/RiskNotice.vue';
import SettingsDiff from '../../components/SettingsDiff.vue';
import TaskPage from '../../components/TaskPage.vue';
import WizardShell, { type WizardStep } from '../../components/wizard/WizardShell.vue';
import LockChecklist from './lock/LockChecklist.vue';
import LockConfirm from './lock/LockConfirm.vue';
import LockDone from './lock/LockDone.vue';
import LockReview from './lock/LockReview.vue';
import { useLockChecklist } from './lock/checklist';
import {
  LINK_FILE, buildLockInput, changeAccepted, changeKeyNo, isFullyLocked, keyName, matchesPlan, settingsFrozen, vaultHasKey,
  type KeyPlan,
} from './lock/lockPlan';
import { taskById } from './tasks';
import { settingsToInput } from '../../lib/fileSettings';

const task = taskById('lock-forever');
const { summary, refresh } = useTagSummary();
const list = useLockChecklist();

const STEPS: WizardStep[] = [
  { id: 'about', title: 'What it means', description: 'Read this first. Nothing changes on the tag until the last step.' },
  { id: 'checklist', title: 'Before you lock', description: 'Check that the tag is ready to stay exactly as it is.' },
  { id: 'review', title: 'What changes', description: 'The exact change, before and after. Nothing has changed yet.' },
  { id: 'confirm', title: 'Confirm', description: 'The last step before the change. It cannot be undone.' },
  { id: 'verify', title: 'Check', description: 'The app reads the tag again to make sure it is locked.' },
];
const S = { about: 0, checklist: 1, review: 2, confirm: 3, verify: 4 } as const;

const step = ref(0);
const busy = ref(false);
const error = ref<string | null>(null);
const done = ref(false);
/** True once the lock command was sent: going back to Home then re-reads the tag. */
const sent = ref(false);

/** Settings of the link file as read when the plan was made, and the locked version of them. */
const current = ref<FileSettings | null>(null);
const planned = ref<FileSettingsInput | null>(null);
const planUid = ref<string | null>(null);
const typed = ref('');

type Verify =
  | { state: 'checking' }
  | { state: 'locked'; fs: FileSettings }
  | { state: 'locked-different'; fs: FileSettings }
  | { state: 'not-locked' }
  | { state: 'unreadable'; accepted: boolean; note: string }
  | { state: 'other-tag' };
const verify = ref<Verify>({ state: 'checking' });
/** The tag answered that it accepted the change (only the read-back failed). */
const accepted = ref(false);

watch(step, () => (error.value = null));

// ---- state of the tag, for step 1
const fs = computed(() => summary.fileSettings);
const alreadyLocked = computed(() => !!fs.value && isFullyLocked(fs.value));
/** Settings frozen earlier with the link still rewritable: nothing can be done any more. */
const frozenOpen = computed(() => !!fs.value && settingsFrozen(fs.value) && !isFullyLocked(fs.value));

// ---- the key that opens the tag for the change
const keyPlan = computed<KeyPlan>(() => {
  const n = current.value ? changeKeyNo(current.value) : 0;
  if (n === null) return { kind: 'none' };
  const uid = tagUid.value;
  if (app.vault?.unlocked && vaultHasKey(app.vaultEntries, uid, n)) return { kind: 'vault', keyNo: n };
  if (summary.keys === 'factory') return { kind: 'factory', keyNo: n };
  if (!uid) {
    return {
      kind: 'missing',
      keyNo: n,
      reason: 'This tag hides its serial number, so the app cannot tell which of your keys belong to it. Use Advanced → Files to lock it.',
    };
  }
  if (!app.vault?.unlocked) return { kind: 'unlock', keyNo: n };
  return {
    kind: 'missing',
    keyNo: n,
    reason: `Your keys have no ${keyName(n)} for this tag. If the tag still has its factory keys, check the keys in step 2 (“Before you lock”).`,
  };
});

// ---- buttons
const canContinue = computed(() => {
  switch (step.value) {
    case S.about:
      return summary.present && !!fs.value && !alreadyLocked.value && !frozenOpen.value;
    case S.checklist:
      return summary.present && list.ready.value;
    case S.review:
      return summary.present && !!planned.value;
    case S.confirm:
      return summary.present && typed.value === api.CONFIRM.lockForever && ['none', 'vault', 'factory'].includes(keyPlan.value.kind);
    default:
      return verify.value.state !== 'checking';
  }
});
const continueLabel = computed(() => {
  if (step.value === S.confirm) return 'Lock forever';
  if (step.value === S.verify) return verify.value.state === 'not-locked' ? 'Try again' : 'Check again';
  return 'Continue';
});

async function onContinue(at: number) {
  if (at === S.about) step.value = S.checklist;
  else if (at === S.checklist) await makePlan();
  else if (at === S.review) {
    typed.value = '';
    step.value = S.confirm;
  } else if (at === S.confirm) await lock();
  else if (verify.value.state === 'not-locked') {
    typed.value = '';
    step.value = S.confirm;
  } else await readBack();
}

/** Reads the current settings of the link file and builds the locked version of them. */
async function makePlan() {
  busy.value = true;
  error.value = null;
  try {
    const now = await call(() => api.fileGetSettings(LINK_FILE));
    if (settingsFrozen(now)) {
      error.value = isFullyLocked(now) ? 'This tag is already locked forever.' : 'The settings of this tag were frozen earlier, so it cannot be locked any more.';
      return;
    }
    current.value = now;
    planned.value = buildLockInput(now);
    planUid.value = tagUid.value;
    step.value = S.review;
  } catch (e) {
    error.value = plainError(e);
  } finally {
    busy.value = false;
  }
}

/** Authenticates with the key that may change the settings, then sends the lock. */
async function lock() {
  if (!current.value || !planned.value) return;
  busy.value = true;
  error.value = null;
  let sending = false;
  try {
    // The tag must still be the one the user reviewed, with the same settings.
    const now = await call(() => api.fileGetSettings(LINK_FILE));
    if (now.raw !== current.value.raw || (planUid.value !== null && tagUid.value !== planUid.value)) {
      current.value = now;
      planned.value = settingsFrozen(now) ? null : buildLockInput(now);
      planUid.value = tagUid.value;
      step.value = S.review;
      error.value = 'The tag changed since you reviewed it (or it is another tag). Look at the changes again before you lock it.';
      return;
    }
    const plan = keyPlan.value;
    const uid = tagUid.value;
    if (plan.kind === 'vault' && uid) await call(() => api.auth(plan.keyNo, { kind: 'vault', uid, keyNo: plan.keyNo }));
    else if (plan.kind === 'factory') await call(() => api.auth(plan.keyNo, { kind: 'default' }));
    else if (plan.kind !== 'none') return;
    sending = true;
    sent.value = true;
    const input = JSON.parse(JSON.stringify(planned.value)) as FileSettingsInput;
    const result = await call(() => api.fileChangeSettings(LINK_FILE, input, typed.value));
    accepted.value = true;
    step.value = S.verify;
    judge(result);
    void logout();
  } catch (e) {
    const err = toAppError(e);
    if (sending && changeAccepted(err)) {
      // The tag holds the new settings: only reading them back failed.
      accepted.value = true;
      step.value = S.verify;
      await readBack();
    } else if (sending && err.code !== 'card' && err.code !== 'confirmation_required' && err.code !== 'input') {
      // No clear answer from the tag (it moved away, or the reply was garbled): read it to find out.
      accepted.value = false;
      step.value = S.verify;
      verify.value = { state: 'unreadable', accepted: false, note: isCardGone(err) ? '' : plainError(err) };
      if (!isCardGone(err)) await readBack();
    } else {
      // The tag refused (or the app stopped before sending): nothing changed.
      error.value = plainError(e) + (sending ? ' Nothing changed on the tag.' : '');
    }
  } finally {
    busy.value = false;
  }
}

/** Decides the outcome from settings read from the tag. */
function judge(now: FileSettings) {
  if (planned.value && matchesPlan(now, planned.value)) {
    verify.value = { state: 'locked', fs: now };
    done.value = true;
  } else if (settingsFrozen(now)) verify.value = { state: 'locked-different', fs: now };
  else verify.value = { state: 'not-locked' };
}

/** Reads the settings back from the tag. */
async function readBack() {
  verify.value = { state: 'checking' };
  if (!summary.present) {
    verify.value = { state: 'unreadable', accepted: accepted.value, note: '' };
    return;
  }
  if (planUid.value !== null && tagUid.value !== null && tagUid.value !== planUid.value) {
    verify.value = { state: 'other-tag' };
    return;
  }
  try {
    judge(await call(() => api.fileGetSettings(LINK_FILE)));
    void logout();
  } catch (e) {
    verify.value = { state: 'unreadable', accepted: accepted.value, note: isCardGone(toAppError(e)) ? '' : plainError(e) };
  }
}

/** Ends the session opened for the change (the tag drops it anyway when it leaves). */
async function logout() {
  try {
    await call(() => api.authLogout());
  } catch {
    /* nothing to do */
  }
}

/** The link as it will stay; for a secure link, the address without its one-time code. */
const linkUrl = computed(() => {
  if (summary.link.status !== 'link' || !summary.link.url) return null;
  return summary.link.dynamic ? summary.link.url.split('?')[0] : summary.link.url;
});
const secure = computed(() => !!(planned.value?.sdmEnabled ?? fs.value?.sdmEnabled));
const locked = computed(() => (verify.value.state === 'locked' || verify.value.state === 'locked-different' ? verify.value.fs : null));

// When the tag comes back after a failed read-back, check it again on its own.
watch(
  () => summary.identified,
  (ok) => {
    if (ok && step.value === S.verify && !done.value && (verify.value.state === 'unreadable' || verify.value.state === 'other-tag')) void readBack();
  },
);

// Load the settings when the task opens on a tag that was not read yet.
if (summary.present && !summary.fileSettings && !summary.loading) void refresh();
</script>

<template>
  <TaskPage :title="task.title" subtitle="Make the tag’s link and its settings permanent, so nobody can ever change them." :refresh-on-back="sent">
    <WizardShell
      v-model:step="step"
      :steps="STEPS"
      :can-continue="canContinue"
      :busy="busy"
      :continue-label="continueLabel"
      :danger="step === S.confirm"
      :can-go-back="step !== S.verify"
      :error="error"
      :done="done"
      @continue="onContinue"
      @dismiss-error="error = null"
    >
      <!-- 1. What locking means -->
      <template #about>
        <div class="space-y-4">
          <p class="max-w-2xl text-[14px]">
            Locking makes the tag’s link and its
            <Explain text="Who can read and rewrite the link, and how the secure link is built. They are stored on the tag next to the link.">settings</Explain>
            permanent. After this, <span class="font-semibold">nobody, not even you,</span> can change them.
          </p>
          <div class="grid grid-cols-2 gap-3">
            <div class="rounded-xl border border-line p-4">
              <p class="flex items-center gap-2 font-semibold"><Lock :size="15" class="text-danger" /> What can never change again</p>
              <ul class="mt-2 list-disc space-y-1 pl-5 text-muted">
                <li>The link on the tag: nobody can rewrite or erase it.</li>
                <li>The settings: who can read the link and how the <Explain term="secure link">secure link</Explain> works.</li>
              </ul>
            </div>
            <div class="rounded-xl border border-line p-4">
              <p class="flex items-center gap-2 font-semibold"><LockOpen :size="15" class="text-ok" /> What keeps working</p>
              <ul class="mt-2 list-disc space-y-1 pl-5 text-muted">
                <li>Phones read the link with a tap, as today.</li>
                <li>A secure link keeps changing at every tap, and you can still check it.</li>
                <li>Your keys: you can still change them with the <Explain term="master key">master key</Explain>.</li>
              </ul>
            </div>
          </div>
          <p class="max-w-2xl text-muted">
            Why lock? So nobody can replace your link with another one, for example a fake website, and nobody can switch the secure link off.
          </p>

          <!-- Tag state -->
          <div v-if="!summary.present" class="banner banner-info">
            <Nfc :size="18" class="mt-0.5 shrink-0 text-info" />
            <p>Place the tag you want to lock on the reader to continue.</p>
          </div>
          <p v-else-if="!fs" class="flex items-center gap-2 text-muted">
            <template v-if="summary.loading"><LoaderCircle :size="14" class="spin" /> Reading the tag…</template>
            <template v-else>
              <CircleAlert :size="14" class="text-warn" /> The tag could not be read. Keep it still on the reader and
              <button type="button" class="text-accent hover:underline" @click="refresh">read it again</button>.
            </template>
          </p>
          <RiskNotice v-else-if="alreadyLocked" variant="info" title="This tag is already locked forever">
            Nobody can rewrite its link or change its settings. There is nothing more to do here.
          </RiskNotice>
          <RiskNotice v-else-if="frozenOpen" variant="warning" title="This tag cannot be locked any more">
            Its settings were frozen earlier while the link could still be rewritten, and frozen settings can never change again. Its link will
            always stay rewritable.
          </RiskNotice>
          <RiskNotice v-else variant="warning" title="This cannot be undone">
            You will see exactly what changes, and type a confirmation, before anything happens to the tag.
          </RiskNotice>
        </div>
      </template>

      <!-- 2. Checklist -->
      <template #checklist>
        <LockChecklist :list="list" />
      </template>

      <!-- 3. What changes -->
      <template #review>
        <LockReview v-if="current && planned" :current="current" :planned="planned" />
      </template>

      <!-- 4. Confirm -->
      <template #confirm>
        <LockConfirm v-model="typed" :key-plan="keyPlan" :link-url="linkUrl" :secure="secure" />
      </template>

      <!-- 5. Check -->
      <template #verify>
        <div class="space-y-4">
          <p v-if="verify.state === 'checking'" class="flex items-center gap-2 text-muted"><LoaderCircle :size="16" class="spin" /> Reading the tag…</p>

          <template v-else-if="verify.state === 'unreadable'">
            <RiskNotice v-if="verify.accepted" variant="info" title="The tag is locked, but the app could not read it back">
              The tag answered that it accepted the lock, so it is now locked forever. Only reading the settings back failed, usually because the
              tag moved. Put the tag back on the reader and press “Check again” to see it.
            </RiskNotice>
            <RiskNotice v-else variant="warning" title="The app cannot tell yet whether the tag is locked">
              The tag did not answer clearly while the lock was being sent, usually because it moved. It may be locked, or nothing may have changed.
              Put the same tag back on the reader and press “Check again”.
            </RiskNotice>
            <p v-if="verify.note" class="text-xs text-muted">Details: {{ verify.note }}</p>
            <p v-if="!summary.present" class="flex items-center gap-2 text-muted"><Nfc :size="14" /> Waiting for the tag on the reader…</p>
          </template>

          <RiskNotice v-else-if="verify.state === 'other-tag'" variant="warning" title="This is a different tag">
            Put back the tag you locked, then press “Check again”.
          </RiskNotice>

          <template v-else-if="verify.state === 'not-locked'">
            <div class="banner banner-warn">
              <CircleX :size="18" class="mt-0.5 shrink-0 text-warn" />
              <div>
                <p class="font-semibold">The tag is not locked</p>
                <p class="text-muted">The app read the tag again and its settings are as before. Nothing changed. You can try again.</p>
              </div>
            </div>
          </template>

          <template v-else-if="verify.state === 'locked-different' && locked && planned">
            <div class="banner banner-warn">
              <CircleCheck :size="18" class="mt-0.5 shrink-0 text-warn" />
              <div>
                <p class="font-semibold">The tag is locked forever, but not exactly as planned</p>
                <p class="text-muted">
                  Its settings can never change again{{ isFullyLocked(locked) ? ' and nobody can rewrite the link' : ', but the link can still be rewritten with a key' }}.
                  Some details differ from the plan; they are listed below.
                </p>
              </div>
            </div>
            <SettingsDiff :file-no="LINK_FILE" :before="planned" :after="settingsToInput(locked)" only-changed />
          </template>
        </div>
      </template>

      <template #done>
        <LockDone :secure="secure" :link-url="linkUrl" />
      </template>
    </WizardShell>
  </TaskPage>
</template>
