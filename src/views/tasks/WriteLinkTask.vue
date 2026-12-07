<script setup lang="ts">
// Guided task "Write a simple link": 1) type a web address, 2) see what the
// write changes (and give a key when rewriting needs one), 3) write one link
// record, read it back to confirm. Never changes the tag's settings or keys.
import { computed, ref, watch } from 'vue';
import { CircleCheck, Globe, LoaderCircle, Nfc, Smartphone } from '@lucide/vue';
import * as api from '../../lib/api';
import type { FileSettings, KeyRef } from '../../lib/types';
import { plainError } from '../../lib/plainErrors';
import { linkIsDynamic, mirrorStart } from '../../lib/secureLink';
import { toAppError } from '../../lib/errors';
import { app, call, tagUid } from '../../state/app';
import { useTagSummary } from '../../state/summary';
import EmptyState from '../../components/EmptyState.vue';
import Explain from '../../components/Explain.vue';
import RiskNotice from '../../components/RiskNotice.vue';
import TaskPage from '../../components/TaskPage.vue';
import WizardShell, { type WizardStep } from '../../components/wizard/WizardShell.vue';
import BigLink from './read-write-check/BigLink.vue';
import KeySource from './read-write-check/KeySource.vue';
import { checkAddress } from './read-write-check/address';
import { keyName, rewriteAccess } from './read-write-check/access';
import { fixedKeyRef, vaultKeyRef, type KeyChoice } from './read-write-check/keyChoice';
import { openTask, taskById } from './tasks';

const task = taskById('write-link');
const { summary, refresh, noteKeys } = useTagSummary();

const STEPS: WizardStep[] = [
  { id: 'address', title: 'Web address', description: 'Type the page a phone should open when it taps the tag.' },
  { id: 'check', title: 'Before writing', description: 'What will change on the tag, and what is needed to change it.' },
  { id: 'write', title: 'Write', description: 'Write the link to the tag, then read it back to make sure it is right.' },
];

const step = ref(0);
const busy = ref(false);
const error = ref<string | null>(null);
const done = ref(false);
const wrote = ref(false);

// ---- step 1: address
const address = ref('');
const capacity = computed(() => settings.value?.size ?? summary.fileSettings?.size ?? null);
const check = computed(() => checkAddress(address.value, capacity.value));

// ---- step 2: checks (settings read fresh from the tag)
const settings = ref<FileSettings | null>(null);
const settingsGen = ref(-1);
const loadingSettings = ref(false);

async function loadSettings(): Promise<boolean> {
  if (!summary.present) return false;
  loadingSettings.value = true;
  // Never decide with the settings of a previous tag.
  settings.value = null;
  try {
    settings.value = await call(() => api.fileGetSettings(2));
    settingsGen.value = app.cardGeneration;
    return true;
  } catch (e) {
    settings.value = null;
    error.value = plainError(e);
    return false;
  } finally {
    loadingSettings.value = false;
  }
}
// A tag placed (back) on the reader during the checks: read its settings again.
// On the last step, go back to the checks so the warnings and the key choice are for this tag.
watch(
  () => [summary.identified, app.cardGeneration] as const,
  ([identified, gen]) => {
    if (done.value || step.value < 1 || gen === settingsGen.value) return;
    if (step.value === 2) step.value = 1;
    if (identified) void loadSettings();
  },
);

const access = computed(() => rewriteAccess(settings.value));
const needsKey = computed(() => access.value.kind === 'key');
const writeKeyNo = computed(() => (access.value.kind === 'key' ? access.value.keyNo : 0));
const nowDynamic = computed(() => linkIsDynamic(settings.value, summary.ndef?.nlen ?? null));
/** Where the tag would write its per-tap codes into the new link, if it would overlap it. */
const overlap = computed(() => {
  const start = settings.value?.sdmEnabled ? mirrorStart(settings.value.sdm) : null;
  const len = check.value.fileLength;
  return start !== null && len !== null && len > start ? len - start : 0;
});
const keyChoice = ref<KeyChoice | null>(null);
const keyRef = computed<KeyRef | null>(() => {
  const c = keyChoice.value;
  if (!c) return null;
  if (c.source !== 'vault') return fixedKeyRef(c);
  const uid = c.uid ?? tagUid.value;
  return uid ? vaultKeyRef(uid, writeKeyNo.value) : null;
});
const blocked = computed(() => access.value.kind === 'off' || overlap.value > 0);

const current = computed(() => {
  switch (summary.link.status) {
    case 'link':
      return summary.link.url ?? '';
    case 'empty':
      return 'Nothing (the tag is empty)';
    case 'other':
      return 'Something other than a link';
    default:
      return 'Unknown';
  }
});

// ---- navigation
const canContinue = computed(() => {
  switch (step.value) {
    case 0:
      return !!check.value.url;
    default:
      // The checks of step 2 must hold for the tag on the reader now, also when writing.
      return (
        summary.present &&
        !!settings.value &&
        !loadingSettings.value &&
        settingsGen.value === app.cardGeneration &&
        !blocked.value &&
        (!needsKey.value || !!keyRef.value)
      );
  }
});
const continueLabel = computed(() => (step.value === 2 ? 'Write the link' : 'Continue'));

async function onContinue(s: number) {
  error.value = null;
  if (s === 0) {
    busy.value = true;
    try {
      if (summary.present) await loadSettings();
    } finally {
      busy.value = false;
    }
    step.value = 1;
  } else if (s === 1) {
    step.value = 2;
  } else {
    await write();
  }
}

// ---- step 3: write and read back
const readBack = ref<string | null>(null);
const readBackNote = ref<string | null>(null);

async function write() {
  const url = check.value.url;
  if (!url) return;
  busy.value = true;
  error.value = null;
  let session = false;
  try {
    if (needsKey.value) {
      const ref = keyRef.value;
      if (!ref) return;
      try {
        await call(() => api.auth(writeKeyNo.value, ref));
      } catch (e) {
        error.value =
          toAppError(e).sw === 0x91ae
            ? `The tag refused the key: it is not ${keyName(writeKeyNo.value)} of this tag. Choose another key and try again. Each wrong key counts as a failed attempt.`
            : plainError(e);
        step.value = 1;
        return;
      }
      session = true;
      if (writeKeyNo.value === 0 && ref.kind === 'default') noteKeys('factory');
    }
    await call(() => api.ndefWrite([{ kind: 'uri', uri: url }]));
    wrote.value = true;
    try {
      const info = await call(() => api.ndefRead());
      readBack.value = info.records.find((r) => r.uri)?.uri ?? null;
      if (readBack.value !== url) {
        error.value = `The link was written, but reading it back gave ${readBack.value ? `“${readBack.value}”` : 'no link'}. Keep the tag still on the reader and try again.`;
        return;
      }
    } catch (e) {
      readBackNote.value = `The link was written, but it could not be read back to confirm it (${plainError(e)}).`;
    }
    done.value = true;
  } catch (e) {
    error.value = wrote.value ? plainError(e) : `Nothing was written. ${plainError(e)}`;
  } finally {
    if (session) {
      try {
        await call(() => api.authLogout());
      } catch {
        /* the session ends anyway when the tag leaves the reader */
      }
    }
    busy.value = false;
  }
}

/** Opens "Read the tag" with a fresh read, so it shows the new link. */
function openRead() {
  void refresh();
  openTask('read');
}

const wasDynamic = ref(false);
watch(step, (s) => {
  if (s === 2) wasDynamic.value = nowDynamic.value;
});
</script>

<template>
  <TaskPage :title="task.title" subtitle="Put a web address on the tag. A phone opens it with a tap. The keys and the tag’s settings stay as they are." :refresh-on-back="wrote">
    <WizardShell
      v-model:step="step"
      :steps="STEPS"
      :can-continue="canContinue"
      :busy="busy"
      :continue-label="continueLabel"
      :error="error"
      :done="done"
      @continue="onContinue"
      @back="error = null"
      @dismiss-error="error = null"
    >
      <!-- Step 1 -->
      <template #address>
        <div class="max-w-2xl space-y-3">
          <div>
            <label class="label" for="wl-url">Web address</label>
            <input
              id="wl-url"
              v-model="address"
              class="input text-[14px]"
              :class="{ invalid: !!check.problem }"
              placeholder="https://example.com/page"
              autocomplete="off"
              spellcheck="false"
              autofocus
            />
            <p v-if="check.problem" class="field-error">
              {{ check.problem }}
              <button v-if="check.fix" type="button" class="ml-1 text-accent underline-offset-2 hover:underline" @click="address = check.fix">
                Use {{ check.fix }}
              </button>
            </p>
            <p v-else class="help">Copy it from the browser’s address bar to be sure it is right.</p>
          </div>

          <RiskNotice v-if="summary.link.dynamic" variant="warning" title="This tag has a secure link">
            A simple link replaces it: the link no longer changes at every tap, so copies can no longer be spotted. You can set up a secure link again later.
          </RiskNotice>

          <div v-if="check.url" aria-label="Preview">
            <p class="section-label mb-2">How it will look on a phone</p>
            <div class="flex max-w-md items-start gap-3 rounded-2xl border border-line bg-surface-2 p-3 shadow-sm">
              <span class="flex size-9 shrink-0 items-center justify-center rounded-xl bg-accent-soft text-accent"><Globe :size="18" /></span>
              <div class="min-w-0">
                <p class="font-semibold">Open {{ check.host }}?</p>
                <p class="truncate text-muted">{{ check.url }}</p>
              </div>
            </div>
            <p class="help flex items-center gap-1"><Smartphone :size="12" /> A phone that taps the tag offers to open this page.</p>
          </div>
        </div>
      </template>

      <!-- Step 2 -->
      <template #check>
        <EmptyState v-if="!summary.present" :icon="Nfc" title="Place the tag on the reader" text="Put the tag you want to write on the reader. The app checks it on its own." />
        <p v-else-if="loadingSettings || !settings" class="flex items-center gap-2 text-muted">
          <LoaderCircle v-if="loadingSettings" :size="14" class="spin" /> {{ loadingSettings ? 'Checking the tag…' : 'The tag could not be checked.' }}
        </p>
        <div v-else class="max-w-3xl space-y-4">
          <dl class="grid grid-cols-[110px_1fr] gap-x-4 gap-y-2">
            <dt class="text-muted">Now on the tag</dt>
            <dd class="font-mono text-[12.5px] break-all">{{ current }}</dd>
            <template v-if="access.kind !== 'off'">
              <dt class="text-muted">After writing</dt>
              <dd class="font-mono text-[12.5px] font-semibold break-all">{{ check.url }}</dd>
            </template>
          </dl>

          <!-- Cannot be rewritten -->
          <RiskNotice v-if="access.kind === 'off' && access.forever" variant="warning" title="This tag is locked forever">
            Nothing on it can ever be changed, so a new link cannot be written. You can still read it and check its links.
          </RiskNotice>
          <RiskNotice v-else-if="access.kind === 'off'" variant="warning" title="Rewriting is switched off on this tag">
            A new link cannot be written. Someone with the master key can switch rewriting back on: click the Link file on the chip, then Change rules.
          </RiskNotice>

          <template v-else>
            <!-- Replaces a secure link -->
            <RiskNotice v-if="nowDynamic && overlap === 0" variant="warning" title="This replaces the secure link">
              The tag now has a <Explain term="secure link">secure link</Explain> that changes at every tap. After writing, it shows your simple link
              instead, the same at every tap. The secure part stops working until you set up a secure link again.
            </RiskNotice>
            <RiskNotice v-if="overlap > 0" variant="warning" title="The secure link writes its codes at a fixed place in the link">
              That place falls inside this address, so the tag would overwrite part of it at every tap. Turn the secure link off first:
              close this dialog, click the Link file on the chip, then “Turn the secure link off” (it needs the master key). Or make the
              address {{ overlap }} characters shorter.
            </RiskNotice>

            <!-- Key -->
            <div v-if="needsKey && overlap === 0" class="space-y-2">
              <p class="font-semibold">
                Rewriting this tag needs
                <Explain v-if="writeKeyNo === 0" term="master key">the master key</Explain>
                <template v-else>its key {{ writeKeyNo }}</template>. Where is it?
              </p>
              <KeySource
                v-model="keyChoice"
                name="wl-key"
                :tag-uid="tagUid"
                :key-no="writeKeyNo"
                :initial="summary.keys === 'factory' ? 'factory' : 'vault'"
              />
              <p class="text-xs text-subtle">The key is only used to unlock rewriting. If it is wrong, the tag counts one failed attempt.</p>
            </div>
            <RiskNotice v-else-if="access.kind === 'anyone' && overlap === 0">No key is needed: anyone can rewrite this tag.</RiskNotice>
          </template>
        </div>
      </template>

      <!-- Step 3 -->
      <template #write>
        <EmptyState v-if="!summary.present" :icon="Nfc" title="Place the tag on the reader" text="Put the tag back on the reader to write the link." />
        <div v-else class="max-w-2xl space-y-3">
          <p class="text-muted">This link will be written to the tag{{ tagUid ? ` with serial number ${tagUid}` : '' }}:</p>
          <p class="rounded-xl border border-line bg-surface-2 px-4 py-3 font-mono text-[15px] break-all">{{ check.url }}</p>
          <p class="text-muted">
            Only the link changes. Keep the tag still on the reader until it is done.
            <template v-if="wasDynamic">The secure link is replaced.</template>
          </p>
        </div>
      </template>

      <!-- Done -->
      <template #done>
        <div class="flex flex-col items-center gap-3 py-4 text-center">
          <div class="flex size-12 items-center justify-center rounded-full bg-ok-soft text-ok"><CircleCheck :size="26" /></div>
          <div>
            <p class="text-[15px] font-semibold">The link is on the tag</p>
            <p class="mx-auto mt-1 max-w-lg text-muted">
              A phone that taps the tag now opens this page.{{ readBackNote ? '' : ' The app read it back to make sure.' }}
            </p>
          </div>
          <div class="w-full max-w-2xl text-left">
            <BigLink v-if="check.url" :url="check.url" />
          </div>
          <p v-if="readBackNote" class="max-w-lg text-warn">{{ readBackNote }}</p>
          <p v-if="wasDynamic" class="max-w-lg text-muted">
            The secure link is no longer used. To have a link that changes at every tap again, use “Set up a secure link”.
          </p>
        </div>
      </template>
      <template #done-actions>
        <button type="button" class="btn" @click="openRead">Read the tag</button>
      </template>
    </WizardShell>
  </TaskPage>
</template>
