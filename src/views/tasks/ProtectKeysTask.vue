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
  { id: 'why', title: 'Overview' },
  { id: 'vault', title: 'Your keys', description: 'New keys are saved here first.' },
  { id: 'check', title: 'Check' },
  { id: 'review', title: 'Review' },
  { id: 'run', title: 'Replace' },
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
  { id: 'none', label: 'No failure' },
  { id: 'key3-before', label: 'Remove tag before Key 3' },
  { id: 'key3-after', label: 'Remove tag after Key 3' },
  { id: 'master-after', label: 'Remove tag after Key 0' },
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
      if (check.result === 'none') return 'Check';
      if (check.result === 'custom') return refused.value.length ? 'Try other saved key' : 'Use saved keys';
      return 'Continue';
    case 'review':
      return 'Replace 5 keys';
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
  <TaskPage :title="task.title" subtitle="Five random keys, saved first" :refresh-on-back="touched">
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
          <p class="max-w-2xl text-[14px] leading-6">
            Replaces the <Explain term="factory keys">factory keys</Explain> with random keys. Each is saved in <Explain term="vault">Your keys</Explain> before it is written.
          </p>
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
            <p>Place the tag on the reader.</p>
          </div>

          <template v-else-if="check.result === 'none'">
            <p v-if="summary.keys === 'custom'">Own keys known: factory key not tried.</p>
            <p v-else>Tries the factory <Explain term="master key">master key</Explain> once.</p>
          </template>

          <div v-else-if="check.result === 'factory'" class="banner banner-info">
            <Info :size="18" class="mt-0.5 shrink-0 text-info" />
            <div>
              <p class="font-semibold">Factory keys</p>
            </div>
          </div>

          <template v-else-if="check.result === 'custom'">
            <RiskNotice variant="warning" title="Already has own keys" />
            <p v-if="!check.uid"><Explain term="random UID">Random ID</Explain>: saved keys not found. Replace keys one by one from the key ring.</p>
            <p v-else-if="refused.length">Newest saved Key 0 refused. One older saved Key 0 left.</p>
            <p v-else-if="savedMaster">Saved keys found. Saved <Explain term="master key">Key 0</Explain> is tried first.</p>
            <p v-else>No saved keys for this tag. Nothing changed.</p>
          </template>

          <div v-else-if="check.result === 'saved-ok'" class="banner banner-ok">
            <CircleCheck :size="18" class="mt-0.5 shrink-0 text-ok" />
            <div>
              <p class="font-semibold">Saved Key 0 accepted</p>
            </div>
          </div>

          <RiskNotice v-else-if="check.result === 'saved-wrong'" variant="warning" title="Saved Key 0 refused">Nothing changed.</RiskNotice>
        </div>
      </template>

      <!-- 4. Review -->
      <template #review>
        <div class="space-y-4">
          <template v-if="!vaultUnlocked">
            <p class="font-medium">Unlock Your keys</p>
            <VaultGate ref="gate" />
          </template>
          <template v-else>
            <KeyList :rows="rs.rows" mode="review" />
            <p class="text-muted">Key 0 last. Keep the tag still.</p>
            <RiskNotice variant="warning" title="Only copy of the new keys">
              <span class="mono break-all">{{ app.vault?.path }}</span>. Lose it or its password: keys can never change again.
            </RiskNotice>
            <label class="flex items-center gap-2">
              <input v-model="understood" type="checkbox" class="checkbox" />
              I will keep the keys file and password safe
            </label>
            <div v-if="!cardReady" class="banner banner-info">
              <Nfc :size="18" class="mt-0.5 shrink-0 text-info" />
              <p>Place the tag on the reader.</p>
            </div>
            <div v-if="isDemo" class="rounded-lg border border-violet/30 bg-violet-soft px-3 py-2 text-xs text-violet">
              <label class="flex flex-wrap items-center gap-2">
                <span class="font-medium">Demo failure</span>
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
              <template v-if="rs.failure.tagGone">{{ cardReady ? 'Tag is back.' : 'Put the tag back.' }}</template>
            </p>
            <ul class="list-disc space-y-1 pl-5 text-fg/90">
              <li v-if="replaced.length">Replaced: {{ listLabels(replaced) }}</li>
              <li v-for="r in unsure" :key="r.keyNo">
                {{ keyLabel(r.keyNo) }}: saved, {{ r.written ? 'written, not verified' : 'maybe not written' }}
              </li>
              <li v-if="notYet.length">Unchanged: {{ listLabels(notYet) }}</li>
            </ul>
            <p class="font-medium">All new keys are saved in Your keys.</p>
            <p v-if="!rs.failure.vaultLocked" class="text-muted">
              Try again resumes from {{ failedRow ? keyLabel(failedRow.keyNo) : 'the first unfinished key' }}.
            </p>
            <button v-if="isDemo && !cardReady" type="button" class="btn btn-sm" @click="placeDemoTag"><Nfc :size="13" /> Demo: place tag</button>
          </div>

          <template v-if="!vaultUnlocked">
            <p class="font-medium">Unlock Your keys</p>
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
              <p class="text-[15px] font-semibold">5 keys replaced, verified and saved</p>
            </div>
          </div>
          <KeyList :rows="rs.rows" mode="progress" />
          <RiskNotice v-if="!backup.path" variant="warning" title="Back up Your keys now" />
          <div v-else class="banner banner-ok">
            <CircleCheck :size="18" class="mt-0.5 shrink-0 text-ok" />
            <p>Backup: <span class="mono break-all">{{ backup.path }}</span></p>
          </div>
          <p v-if="backup.error" class="field-error" role="alert">{{ backup.error }}</p>
          <RiskNotice v-if="linkKeys" title="Secure link uses the new keys">Update your server with the new {{ linkKeys }}.</RiskNotice>
          <p v-if="summary.writeProtection === 'open'" class="text-muted">Link is still writable by anyone.</p>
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
