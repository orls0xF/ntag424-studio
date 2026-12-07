<script setup lang="ts">
// Guided task "Protect with keys": replaces the five keys of the tag (factory
// keys, or the user's saved keys) with new secret random keys. Steps: why,
// unlock or create "Your keys" (the vault), check which keys the tag has,
// review, then replace keys 1..4 and the master key last, with live progress.
// The vault must be unlocked for the whole run: every new key is saved there
// before it is written (the backend refuses otherwise; NO BACKUP is never sent).
// The orchestration lives in ./protect/replaceKeys.ts.
import { computed, reactive, ref, watch } from 'vue';
import { ArrowRight, CircleCheck, DatabaseBackup, Info, KeyRound, LoaderCircle, Nfc, ShieldCheck } from '@lucide/vue';
import * as api from '../../lib/api';
import type { KeyRef } from '../../lib/types';
import { isDemo, loadMock } from '../../lib/bridge';
import { pickBackupPath } from '../../lib/dialogs';
import { toAppError } from '../../lib/errors';
import { plainError } from '../../lib/plainErrors';
import { app, call, cardReady, refreshVault, tagUid } from '../../state/app';
import { useTagSummary } from '../../state/summary';
import Explain from '../../components/Explain.vue';
import RiskNotice from '../../components/RiskNotice.vue';
import TaskPage from '../../components/TaskPage.vue';
import WizardShell, { type WizardStep } from '../../components/wizard/WizardShell.vue';
import KeyList from './protect/KeyList.vue';
import VaultGate from './protect/VaultGate.vue';
import { currentRecord, keyLabel, listLabels, newerPending, useKeyReplacement, vaultEntryFor } from './protect/replaceKeys';
import { goHome, openTask, taskById } from './tasks';

const task = taskById('protect-keys');
const { summary, noteKeys } = useTagSummary();
/** The tag has a secure link: the keys that make its codes ("Key 1 and Key 2"), else null. */
const linkKeys = computed(() => {
  const sdm = summary.fileSettings?.sdmEnabled ? summary.fileSettings.sdm : null;
  if (!sdm) return null;
  const ks = [...new Set([sdm.metaRead, sdm.fileRead].filter((k) => typeof k === 'number' && k <= 4))].sort();
  return ks.length ? ks.map((k) => `Key ${k}`).join(' and ') : null;
});
const { state: rs, finished, touched, prepare, resume } = useKeyReplacement();

const STEPS: WizardStep[] = [
  { id: 'why', title: 'Why do this' },
  { id: 'vault', title: 'Your keys file', description: 'The new keys are saved here first, so they can never be lost.' },
  { id: 'check', title: 'Check the tag', description: 'The app checks which keys the tag has now. Nothing on the tag changes.' },
  { id: 'review', title: 'Review', description: 'These five keys will be replaced with new secret keys.' },
  { id: 'run', title: 'Replace the keys', description: 'Keep the tag still on the reader until all five keys are done.' },
];
const step = ref(0);
const stepId = computed(() => STEPS[step.value].id);
const error = ref<string | null>(null);
const gate = ref<InstanceType<typeof VaultGate> | null>(null);
const vaultUnlocked = computed(() => !!app.vault?.unlocked);
const tagReady = computed(() => cardReady.value && !summary.loading);

// ---- Step 3: check the tag
type CheckResult = 'none' | 'factory' | 'custom' | 'saved-ok' | 'saved-wrong';
const check = reactive({ busy: false, result: 'none' as CheckResult, uid: null as string | null, master: null as KeyRef | null });
/** The saved master key of this tag, if the vault has one. */
const savedMaster = computed(() => currentRecord(vaultEntryFor(check.uid), 0));
/** Saved master key records the tag refused in this check. */
const refused = ref<string[]>([]);
/**
 * Saved master key records still to try, one per press: a newer pending one
 * first (an interrupted change most likely left the tag with it), then the active one.
 */
const masterCandidates = computed(() => {
  const entry = vaultEntryFor(check.uid);
  const active = currentRecord(entry, 0, true);
  return [newerPending(entry, 0, active), active].filter((r): r is NonNullable<typeof r> => !!r && !refused.value.includes(r.id));
});

function resetCheck() {
  Object.assign(check, { result: 'none', uid: null, master: null });
  refused.value = [];
}

/** Uses what is already known about the master key (from the chip or another task), so the tag is not tried again. */
function useKnownKeys() {
  if (stepId.value !== 'check' || check.result !== 'none' || check.busy || !cardReady.value) return;
  const uid = tagUid.value;
  if (summary.keys === 'factory' && uid) Object.assign(check, { uid, master: { kind: 'default' }, result: 'factory' });
  else if (summary.keys === 'custom') Object.assign(check, { uid, master: null, result: 'custom' });
}
watch([stepId, () => summary.keys, () => check.result], useKnownKeys);

// Another tag (or the same one put back) before the run started: check again.
watch(
  () => app.cardGeneration,
  () => {
    if (!rs.started) resetCheck();
  },
);

async function runCheck() {
  check.busy = true;
  error.value = null;
  try {
    // A tag already known to have its own keys is not tried with the factory key (it would count as a wrong try).
    if (summary.keys !== 'custom') {
      try {
        await call(() => api.auth(0, { kind: 'default' }));
        // The serial number is needed to file the keys; a tag that hides it gives it once the key is accepted.
        const uid = tagUid.value ?? (await call(() => api.tagGetCardUid()));
        // Remembered for this tag, so the "different tag" checks work even when it hides its serial number.
        app.realUid = uid;
        await call(() => api.authLogout()).catch(() => undefined);
        Object.assign(check, { uid, master: { kind: 'default' }, result: 'factory' });
        noteKeys('factory');
        return;
      } catch (e) {
        if (toAppError(e).sw !== 0x91ae) {
          error.value = plainError(e);
          return;
        }
        noteKeys('custom');
      }
    }
    Object.assign(check, { uid: tagUid.value, master: null, result: 'custom' });
  } finally {
    check.busy = false;
  }
}

/**
 * Tries one saved master key per press (see masterCandidates). The record that
 * works is marked active. A refused key counts as one wrong try on the tag.
 */
async function useSavedKeys() {
  const uid = check.uid;
  const rec = masterCandidates.value[0];
  if (!uid || !rec) return;
  check.busy = true;
  error.value = null;
  try {
    const master: KeyRef = { kind: 'vault', uid, keyNo: 0, id: rec.id };
    try {
      await call(() => api.auth(0, master));
    } catch (e) {
      if (toAppError(e).sw !== 0x91ae) {
        error.value = plainError(e);
        return;
      }
      refused.value = [...refused.value, rec.id];
      if (!masterCandidates.value.length) check.result = 'saved-wrong';
      return;
    }
    if (rec.status === 'pending') {
      await call(() => api.vaultSetKeyStatus(uid, 0, rec.id, 'active'));
      await refreshVault();
    }
    await call(() => api.authLogout()).catch(() => undefined);
    Object.assign(check, { master, result: 'saved-ok' });
  } catch (e) {
    error.value = plainError(e);
  } finally {
    check.busy = false;
  }
}

// ---- Step 4: review
const understood = ref(false);
type DemoFailure = 'none' | 'key3-before' | 'key3-after' | 'master-after';
const demoFailure = ref<DemoFailure>('none');
const DEMO_FAILURES: { id: DemoFailure; label: string }[] = [
  { id: 'none', label: 'Everything goes well' },
  { id: 'key3-before', label: 'Lift the tag just before Key 3 is written' },
  { id: 'key3-after', label: 'Lift the tag right after Key 3 is written' },
  { id: 'master-after', label: 'Lift the tag right after the master key is written' },
];

async function armDemoFailure() {
  if (!isDemo) return;
  const m = await loadMock();
  const f = demoFailure.value;
  if (f === 'none') m.demoControls.liftTagDuringKeyChange(null);
  else m.demoControls.liftTagDuringKeyChange(f === 'master-after' ? 0 : 3, f === 'key3-before' ? 'before-write' : 'after-write');
}
async function placeDemoTag() {
  const m = await loadMock();
  m.demoControls.setCardPresent(true);
}

// ---- Step 5: run
const failedRow = computed(() => rs.rows.find((r) => r.keyNo === rs.failure?.keyNo) ?? null);
const replaced = computed(() => rs.rows.filter((r) => r.phase === 'done').map((r) => keyLabel(r.keyNo)));
/** Keys whose new value is saved (pending) and may already be on the tag. */
const unsure = computed(() => rs.rows.filter((r) => r.phase !== 'done' && r.pendingId));
const notYet = computed(() => rs.rows.filter((r) => r.phase !== 'done' && !r.pendingId).map((r) => keyLabel(r.keyNo)));

async function startRun() {
  await armDemoFailure();
  await resume();
}

// ---- Done: backup
const backup = reactive({ busy: false, path: null as string | null, error: null as string | null });
async function backupNow() {
  backup.error = null;
  const dest = await pickBackupPath();
  if (!dest) return;
  backup.busy = true;
  try {
    await call(() => api.vaultBackup(dest));
    backup.path = dest;
  } catch (e) {
    backup.error = plainError(e);
  } finally {
    backup.busy = false;
  }
}

// ---- Wizard wiring
const needsVaultAgain = computed(() => !vaultUnlocked.value && (stepId.value === 'review' || stepId.value === 'run'));

const canContinue = computed(() => {
  if (needsVaultAgain.value) return !!gate.value?.canSubmit;
  switch (stepId.value) {
    case 'vault':
      return !!gate.value?.canSubmit;
    case 'check':
      if (!tagReady.value) return false;
      if (check.result === 'none' || check.result === 'factory' || check.result === 'saved-ok') return true;
      return check.result === 'custom' && masterCandidates.value.length > 0;
    case 'review':
      return understood.value && tagReady.value;
    case 'run':
      return !rs.running && !!rs.failure && tagReady.value;
    default:
      return true;
  }
});

const continueLabel = computed(() => {
  if (needsVaultAgain.value) return gate.value?.actionLabel ?? 'Unlock';
  switch (stepId.value) {
    case 'vault':
      return gate.value?.actionLabel ?? 'Continue';
    case 'check':
      if (check.result === 'none') return 'Check the tag';
      if (check.result === 'custom') return refused.value.length ? 'Try the other saved key' : 'Use my saved keys';
      return 'Continue';
    case 'review':
      return 'Replace the 5 keys';
    case 'run':
      return rs.running ? 'Working…' : 'Try again';
    default:
      return 'Continue';
  }
});

const busy = computed(() => check.busy || !!gate.value?.busy || rs.running);
const canGoBack = computed(() => stepId.value !== 'run');
const showStop = computed(
  () =>
    (stepId.value === 'check' && (check.result === 'saved-wrong' || (check.result === 'custom' && !masterCandidates.value.length))) ||
    (stepId.value === 'run' && !!rs.failure && !rs.running),
);

async function onContinue() {
  error.value = null;
  if (needsVaultAgain.value) {
    await gate.value?.submit();
    return;
  }
  switch (stepId.value) {
    case 'why':
      step.value = 1;
      break;
    case 'vault':
      if (await gate.value?.submit()) step.value = 2;
      break;
    case 'check':
      if (check.result === 'none') await runCheck();
      else if (check.result === 'custom') await useSavedKeys();
      else if (check.uid && check.master) {
        prepare(check.uid, check.result === 'factory' ? 'factory' : 'saved', check.master);
        step.value = 3;
      }
      break;
    case 'review':
      step.value = 4;
      await startRun();
      break;
    case 'run':
      await resume();
      break;
  }
}

function onBack(from: number) {
  error.value = null;
  // Leaving the check step backwards: the next visit checks again.
  if (STEPS[from].id === 'check') resetCheck();
  if (STEPS[from].id === 'review') understood.value = false;
}
</script>

<template>
  <TaskPage :title="task.title" subtitle="Replace the factory keys with new secret keys, saved first in Your keys file." :refresh-on-back="touched">
    <WizardShell
      v-model:step="step"
      :steps="STEPS"
      :can-continue="canContinue"
      :busy="busy"
      :continue-label="continueLabel"
      :can-go-back="canGoBack"
      :error="error"
      :done="finished"
      @continue="onContinue"
      @back="onBack"
      @dismiss-error="error = null"
    >
      <!-- 1. Why -->
      <template #why>
        <div class="flex items-start gap-4">
          <div class="flex size-11 shrink-0 items-center justify-center rounded-xl bg-accent-soft text-accent">
            <KeyRound :size="22" />
          </div>
          <ul class="max-w-2xl space-y-2 text-[14px] leading-6">
            <li>Every new tag comes with the same <Explain term="factory keys">factory keys</Explain>, and anyone can look them up.</li>
            <li>New secret <Explain term="keys">keys</Explain> make the tag yours: only you can change its protected settings.</li>
            <li>Each new key is saved in <Explain term="vault">Your keys file</Explain> before it is written to the tag, so it cannot be lost.</li>
          </ul>
        </div>
      </template>

      <!-- 2. Your keys file -->
      <template #vault>
        <VaultGate ref="gate" />
      </template>

      <!-- 3. Check the tag -->
      <template #check>
        <div class="space-y-4">
          <div v-if="!cardReady" class="banner banner-info">
            <Nfc :size="18" class="mt-0.5 shrink-0 text-info" />
            <p>Place the tag on the reader to continue.</p>
          </div>

          <template v-else-if="check.result === 'none'">
            <p>
              It tries the <Explain term="master key">master key</Explain> that every new tag comes with. If the tag accepts it, the tag still has its
              factory keys.
            </p>
            <p v-if="summary.keys === 'custom'" class="text-muted">
              This tag is already known to have its own keys, so the app will not try the factory key again.
            </p>
            <p v-else class="text-xs text-subtle">If the tag already has its own keys, this counts as one <Explain term="wrong try">wrong try</Explain>.</p>
          </template>

          <div v-else-if="check.result === 'factory'" class="banner banner-info">
            <Info :size="18" class="mt-0.5 shrink-0 text-info" />
            <div>
              <p class="font-semibold">The tag still has its factory keys</p>
              <p class="text-muted">Anyone could use them to take control of it. Continue to replace them.</p>
            </div>
          </div>

          <template v-else-if="check.result === 'custom'">
            <RiskNotice variant="warning" title="This tag already has its own keys">
              Someone, maybe you, already replaced its factory keys.
            </RiskNotice>
            <p v-if="!check.uid">
              This tag hides its <Explain term="random UID">serial number</Explain>, so the app cannot find its saved keys here. Replace the keys one by one instead:
              click a key on the chip, then Replace this key.
            </p>
            <p v-else-if="refused.length">
              The tag refused the newest master key saved for it. Your keys file has one more saved master key for this tag. Trying it counts as
              one more <Explain term="wrong try">wrong try</Explain>.
            </p>
            <p v-else-if="savedMaster">
              Your keys file has keys for this tag. The app can use them to replace the keys with new ones. It first checks that your saved
              <Explain term="master key">master key</Explain> works on the tag.
            </p>
            <p v-else>Your keys file has no keys for this tag, so they cannot be replaced here. You can stop now: nothing was changed.</p>
          </template>

          <div v-else-if="check.result === 'saved-ok'" class="banner banner-ok">
            <CircleCheck :size="18" class="mt-0.5 shrink-0 text-ok" />
            <div>
              <p class="font-semibold">Your saved master key works on this tag</p>
              <p class="text-muted">Continue to replace the keys with new ones.</p>
            </div>
          </div>

          <RiskNotice v-else-if="check.result === 'saved-wrong'" variant="warning" title="Your saved master key does not match this tag">
            The tag refused it, so its keys cannot be replaced here. Nothing was changed. If you have the right key somewhere else, add it in “Your
            keys” and start again.
          </RiskNotice>
        </div>
      </template>

      <!-- 4. Review -->
      <template #review>
        <div class="space-y-4">
          <template v-if="!vaultUnlocked">
            <p class="font-medium">The keys can only be replaced while Your keys file is unlocked.</p>
            <VaultGate ref="gate" />
          </template>
          <template v-else>
            <KeyList :rows="rs.rows" mode="review" />
            <p class="text-muted">
              The master key is changed last, because it is needed to change the others. This takes a few seconds: keep the tag still on the reader
              until all five are done.
            </p>
            <RiskNotice variant="warning" title="Keep Your keys file safe">
              After this, the tag only accepts the new keys, and they exist only in <span class="mono break-all">{{ app.vault?.path }}</span>. If
              that file is lost, or you forget its password, nobody can ever change this tag’s keys or protected settings again.
            </RiskNotice>
            <label class="flex items-center gap-2">
              <input v-model="understood" type="checkbox" class="checkbox" />
              I understand. I will keep my keys file and its password safe.
            </label>
            <div v-if="!cardReady" class="banner banner-info">
              <Nfc :size="18" class="mt-0.5 shrink-0 text-info" />
              <p>Place the tag on the reader to continue.</p>
            </div>
            <div v-if="isDemo" class="rounded-lg border border-violet/30 bg-violet-soft px-3 py-2 text-xs text-violet">
              <label class="flex flex-wrap items-center gap-2">
                <span class="font-medium">Demo: simulate a problem</span>
                <select v-model="demoFailure" class="select h-7 w-auto border-violet/30 bg-transparent text-xs text-violet">
                  <option v-for="f in DEMO_FAILURES" :key="f.id" :value="f.id">{{ f.label }}</option>
                </select>
              </label>
            </div>
          </template>
        </div>
      </template>

      <!-- 5. Replace the keys -->
      <template #run>
        <div class="space-y-4">
          <KeyList :rows="rs.rows" mode="progress" />

          <div v-if="rs.failure && !rs.running" class="space-y-3 rounded-xl border border-warn/40 bg-warn-soft px-4 py-3" role="alert">
            <p class="font-semibold">Stopped at {{ keyLabel(rs.failure.keyNo) }}</p>
            <p>
              {{ rs.failure.message }}
              <template v-if="rs.failure.tagGone">{{ cardReady ? 'It is back on the reader now.' : 'Put it back on the reader.' }}</template>
            </p>
            <ul class="list-disc space-y-1 pl-5 text-fg/90">
              <li v-if="replaced.length">Already replaced: {{ listLabels(replaced) }}.</li>
              <li v-for="r in unsure" :key="r.keyNo">
                {{ keyLabel(r.keyNo) }}: the new key is saved{{ r.written ? ' and the tag took it, but it is not checked yet' : ', but the tag may not have it yet' }}.
                “Try again” checks this first.
              </li>
              <li v-if="notYet.length">Not changed yet: {{ listLabels(notYet) }}.</li>
            </ul>
            <p class="font-medium">Every new key is safe in Your keys file, so nothing is lost.</p>
            <p v-if="!rs.failure.vaultLocked" class="text-muted">
              “Try again” carries on from {{ failedRow ? keyLabel(failedRow.keyNo) : 'the first unfinished key' }}.
            </p>
            <button v-if="isDemo && !cardReady" type="button" class="btn btn-sm" @click="placeDemoTag"><Nfc :size="13" /> Demo: put the tag back</button>
          </div>

          <template v-if="!vaultUnlocked">
            <p class="font-medium">The keys can only be replaced while Your keys file is unlocked.</p>
            <VaultGate ref="gate" />
          </template>
        </div>
      </template>

      <template #footer-start>
        <button v-if="showStop" type="button" class="btn btn-ghost" @click="goHome({ refresh: touched })">
          {{ stepId === 'run' ? 'Stop for now' : 'Stop' }}
        </button>
      </template>

      <!-- Done -->
      <template #done>
        <div class="space-y-5">
          <div class="flex flex-col items-center gap-3 pt-2 text-center">
            <div class="flex size-12 items-center justify-center rounded-full bg-ok-soft text-ok">
              <ShieldCheck :size="26" />
            </div>
            <div>
              <p class="text-[15px] font-semibold">Your tag now has its own keys</p>
              <p class="mx-auto mt-1 max-w-lg text-muted">
                All five keys were replaced with new secret keys and checked on the tag. They are saved in Your keys file.
              </p>
            </div>
          </div>
          <KeyList :rows="rs.rows" mode="progress" />
          <RiskNotice v-if="!backup.path" variant="warning" title="Back up Your keys file now">
            Copy it to another drive or a USB stick. Without it, nobody can change this tag’s keys again.
          </RiskNotice>
          <div v-else class="banner banner-ok">
            <CircleCheck :size="18" class="mt-0.5 shrink-0 text-ok" />
            <p>Backup saved to <span class="mono break-all">{{ backup.path }}</span>. Keep it away from this computer.</p>
          </div>
          <p v-if="backup.error" class="field-error" role="alert">{{ backup.error }}</p>
          <RiskNotice v-if="linkKeys" title="Your secure link now uses your new keys">
            Its codes are now made with your new {{ linkKeys }}. If a website checks the link, give your web developer the new keys
            (see Set up a secure link › What your web developer needs), or it will reject every tap.
          </RiskNotice>
          <p v-if="summary.writeProtection === 'open'" class="text-muted">
            Anyone can still rewrite the link on the tag. Next: “Set up a secure link” makes rewriting need your master key.
          </p>
        </div>
      </template>
      <template #done-actions>
        <button type="button" class="btn" :disabled="backup.busy" @click="backupNow">
          <LoaderCircle v-if="backup.busy" :size="14" class="spin" />
          <DatabaseBackup v-else :size="14" />
          {{ backup.path ? 'Back up again…' : 'Back up now…' }}
        </button>
        <button v-if="summary.writeProtection === 'open'" type="button" class="btn" @click="openTask('secure-link')">
          Set up a secure link <ArrowRight :size="14" />
        </button>
      </template>
    </WizardShell>
  </TaskPage>
</template>
