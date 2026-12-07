<script setup lang="ts">
// Guided task "Set up a secure link": configures the tag so that its link
// carries codes that change at every tap and can be checked with the keys.
//
// Steps: what it is → keys (own keys saved in the vault, or factory keys for
// testing after an explicit opt-in) → web address (the app builds the full
// link) → write to the tag (session on the master key, write the link, then
// change the link file settings) → test (read like a phone, verify with the
// keys) → done. The recipe itself is in ./secure-link/secureLink.ts.
import { computed, ref, watch } from 'vue';
import { Check, CircleX, LoaderCircle, Nfc, SearchCheck } from '@lucide/vue';
import * as api from '../../lib/api';
import type { FileSettings, SunTemplate } from '../../lib/types';
import { plainError } from '../../lib/plainErrors';
import { linkBase } from '../../lib/secureLink';
import { app, call, tagUid } from '../../state/app';
import { useTagSummary } from '../../state/summary';
import Explain from '../../components/Explain.vue';
import RiskNotice from '../../components/RiskNotice.vue';
import TaskPage from '../../components/TaskPage.vue';
import WizardShell, { type WizardStep } from '../../components/wizard/WizardShell.vue';
import { checkThisLink } from './read-write-check/handoff';
import { openTask, taskById } from './tasks';
import { useKeysReadiness } from './secure-link/keys';
import KeysStep from './secure-link/KeysStep.vue';
import LinkText from './secure-link/LinkText.vue';
import { keyColor, keyInk, keyShort } from '../../chip/keys';
import { rememberTest } from './secure-link/lastTest';
import PhonePreview from './secure-link/PhonePreview.vue';
import TestStep from './secure-link/TestStep.vue';
import {
  DEFAULT_FILE_SIZE, LINK_KEYS, addressProblem, authFailure, exampleLink, fileBlocker, keyRef, settingsFailure,
  templateInput, writeFailure, type KeyMode,
} from './secure-link/secureLink';

const task = taskById('secure-link');
const { summary, noteKeys, refresh } = useTagSummary();

const STEPS: WizardStep[] = [
  { id: 'intro', title: 'Overview' },
  { id: 'keys', title: 'Keys' },
  { id: 'address', title: 'Address' },
  { id: 'apply', title: 'Write' },
  { id: 'test', title: 'Test' },
  { id: 'done', title: 'Done' },
];
const step = ref(0);
const stepId = computed(() => STEPS[step.value]?.id);
const done = ref(false);
const error = ref<string | null>(null);
const busy = ref(false);
/** Something was written to the tag: the chip re-reads it when the dialog closes. */
const wrote = ref(false);

// ---------------------------------------------------------------- step 1: intro

const DEMO_BASE = 'https://verify.example.com/t';
const introExamples = [exampleLink(DEMO_BASE), exampleLink(DEMO_BASE)];

const introBlock = computed<string | null>(() => {
  if (!summary.present) return null;
  return fileBlocker(summary.fileSettings);
});

// ---------------------------------------------------------------- step 2: keys

const readiness = useKeysReadiness();
const factoryOk = ref(false);
/** The keys chosen when leaving step 2: used for writing and for the test. */
const keys = ref<{ mode: KeyMode; uid: string | null } | null>(null);

const keysReady = computed(() => readiness.value.state === 'ready' || (readiness.value.state === 'factory' && factoryOk.value));

// ---------------------------------------------------------------- step 3: web address

/** Base address of the current secure link, if the tag has one (to start from it). */
function currentBase(): string {
  const url = summary.link.dynamic ? summary.link.url : null;
  return url ? linkBase(url, true) : '';
}
const base = ref(currentBase());
const baseTrim = computed(() => base.value.trim());
const baseProblem = computed(() => addressProblem(base.value));
const touched = ref(false);

const template = ref<SunTemplate | null>(null);
const building = ref(false);
const buildError = ref<string | null>(null);
const examples = ref<[string, string] | null>(null);

let timer: ReturnType<typeof setTimeout> | undefined;
let seq = 0;
watch(
  baseTrim,
  (b) => {
    clearTimeout(timer);
    template.value = null;
    buildError.value = null;
    examples.value = null;
    if (addressProblem(b)) return;
    building.value = true;
    timer = setTimeout(async () => {
      const my = ++seq;
      try {
        const t = await api.sunBuildTemplate(templateInput(b));
        if (my !== seq) return;
        template.value = t;
        examples.value = [exampleLink(b), exampleLink(b)];
      } catch (e) {
        if (my === seq) buildError.value = plainError(e);
      } finally {
        if (my === seq) building.value = false;
      }
    }, 250);
  },
  { immediate: true },
);

const fileSize = computed(() => summary.fileSettings?.size ?? DEFAULT_FILE_SIZE);
const tooLong = computed(() => (template.value ? Math.max(0, template.value.fileLength - fileSize.value) : 0));
const addressError = computed(() => {
  if (baseProblem.value) return touched.value || base.value ? baseProblem.value : null;
  if (buildError.value) return buildError.value;
  if (tooLong.value) return `Too long by ${tooLong.value} characters`;
  return null;
});
const addressReady = computed(() => !baseProblem.value && !!template.value && !building.value && !tooLong.value && !buildError.value);

// ---------------------------------------------------------------- step 4: write

type Phase = 'idle' | 'running' | 'done' | 'failed';
const progress = ref<{ connect: Phase; write: Phase; settings: Phase }>({ connect: 'idle', write: 'idle', settings: 'idle' });
const started = computed(() => progress.value.connect !== 'idle');
const failed = computed(() => Object.values(progress.value).includes('failed'));
/** Settings of the link file after a successful set-up. */
const applied = ref<FileSettings | null>(null);

const PROGRESS = [
  { id: 'connect', text: 'Authenticate with Key 0' },
  { id: 'write', text: 'Write link' },
  { id: 'settings', text: 'Enable SUN' },
] as const;

const currentLink = computed(() => (summary.link.status === 'link' ? summary.link.url : null));
/** Keys that make the codes of the link on the tag now (for their colours). */
const currentKeys = computed(() => {
  const sdm = summary.fileSettings?.sdmEnabled ? summary.fileSettings.sdm : null;
  return { picc: typeof sdm?.metaRead === 'number' && sdm.metaRead <= 4 ? sdm.metaRead : LINK_KEYS.picc, mac: typeof sdm?.fileRead === 'number' && sdm.fileRead <= 4 ? sdm.fileRead : LINK_KEYS.mac };
});
function codeTint(k: number) {
  return { color: keyInk(k), background: `color-mix(in srgb, ${keyColor(k)} 14%, transparent)` };
}

async function apply(): Promise<boolean> {
  const k = keys.value;
  const t = template.value;
  if (!k || !t) return false;
  error.value = null;
  progress.value = { connect: 'running', write: 'idle', settings: 'idle' };
  const fail = (at: keyof typeof progress.value, msg: string) => {
    progress.value[at] = 'failed';
    error.value = msg;
    return false;
  };

  if (k.mode === 'own' && tagUid.value !== k.uid) {
    return fail('connect', 'Different tag. Put the original back.');
  }
  // Read the current settings (read-only) to be sure the change is still possible.
  let before: FileSettings;
  try {
    before = await call(() => api.fileGetSettings(2));
  } catch (e) {
    return fail('connect', authFailure(e));
  }
  const blocker = fileBlocker(before);
  if (blocker) return fail('connect', blocker);
  if (t.fileLength > before.size) return fail('connect', 'Link too long for this tag.');

  try {
    await call(() => api.auth(LINK_KEYS.master, keyRef(k.mode, k.uid, LINK_KEYS.master)));
  } catch (e) {
    return fail('connect', authFailure(e));
  }
  noteKeys(k.mode === 'own' ? 'custom' : 'factory');
  progress.value.connect = 'done';

  progress.value.write = 'running';
  try {
    await call(() => api.fileWrite(2, 0, t.ndefFileHex));
  } catch (e) {
    return fail('write', writeFailure(e));
  }
  wrote.value = true;
  progress.value.write = 'done';

  progress.value.settings = 'running';
  try {
    const settings = JSON.parse(JSON.stringify(t.settings)) as typeof t.settings;
    applied.value = await call(() => api.fileChangeSettings(2, settings, null));
    app.fileSettings = { ...app.fileSettings, 2: applied.value };
  } catch (e) {
    return fail('settings', settingsFailure(e, before.sdmEnabled));
  }
  progress.value.settings = 'done';
  try {
    await call(() => api.authLogout());
  } catch {
    /* the test read closes the session anyway */
  }
  // The chip and the other tasks show the new link from now on.
  await refresh();
  return true;
}

// ---------------------------------------------------------------- step 5: test

const tested = ref(false);
const testOk = ref(false);
/** The last link read in the test, handed to "Check a link". */
const testedUrl = ref<string | null>(null);
function onChecked(ok: boolean, url: string | null) {
  if (ok) rememberTest(tagUid.value);
  tested.value = true;
  testOk.value = ok;
  testedUrl.value = url;
}

/** Opens "Check a link" with the link the test just read. */
function checkLink() {
  if (testedUrl.value) checkThisLink(testedUrl.value);
  else openTask('check-link');
}

// ---------------------------------------------------------------- wizard

const canContinue = computed(() => {
  switch (stepId.value) {
    case 'intro':
      return summary.present && !introBlock.value;
    case 'keys':
      return keysReady.value;
    case 'address':
      return addressReady.value;
    case 'apply':
      return summary.present && !!template.value;
    case 'test':
      return tested.value;
    default:
      return true;
  }
});

const continueLabel = computed(() => {
  if (stepId.value === 'apply') return failed.value ? 'Try again' : 'Write';
  if (stepId.value === 'test') return 'Finish';
  return 'Continue';
});

async function onContinue() {
  error.value = null;
  switch (stepId.value) {
    case 'intro':
      step.value = 1;
      break;
    case 'keys': {
      const r = readiness.value;
      keys.value = r.state === 'ready' ? { mode: 'own', uid: r.uid } : { mode: 'factory', uid: tagUid.value };
      step.value = 2;
      break;
    }
    case 'address':
      touched.value = true;
      if (addressReady.value) step.value = 3;
      break;
    case 'apply':
      busy.value = true;
      try {
        if (await apply()) {
          tested.value = false;
          testOk.value = false;
          step.value = 4;
        }
      } finally {
        busy.value = false;
      }
      break;
    case 'test':
      step.value = 5;
      done.value = true;
      break;
  }
}

function onBack() {
  error.value = null;
  if (stepId.value === 'apply' || stepId.value === 'test') progress.value = { connect: 'idle', write: 'idle', settings: 'idle' };
}
</script>

<template>
  <TaskPage :title="task.title" subtitle="SUN: new code at every tap" :refresh-on-back="wrote">
    <WizardShell
      v-model:step="step"
      :steps="STEPS"
      :can-continue="canContinue"
      :busy="busy"
      :continue-label="continueLabel"
      :error="error"
      :done="done"
      @continue="onContinue"
      @back="onBack"
      @dismiss-error="error = null"
    >
      <!-- 1 · What it is -->
      <template #intro>
        <div class="grid grid-cols-1 items-start gap-6 lg:grid-cols-[1fr_auto]">
          <div class="space-y-3">
            <p>Each tap adds new <span class="mono">p</span> and <span class="mono">c</span> codes. Your server verifies them.</p>

            <div v-if="!summary.present" class="banner banner-info">
              <Nfc :size="18" class="mt-0.5 shrink-0 text-info" />
              <p>Place the tag on the reader.</p>
            </div>
            <RiskNotice v-else-if="introBlock" variant="warning" title="Not possible on this tag">{{ introBlock }}</RiskNotice>
            <RiskNotice v-else-if="summary.link.dynamic" title="Replaces the current secure link">Tap count resets to 0.</RiskNotice>
          </div>
          <div class="flex flex-col items-center gap-3">
            <PhonePreview :url="introExamples[0]" label="First tap" />
            <PhonePreview :url="introExamples[1]" label="Next tap" />
          </div>
        </div>
      </template>

      <!-- 2 · Keys -->
      <template #keys>
        <KeysStep v-model:factory-ok="factoryOk" :readiness="readiness" />
      </template>

      <!-- 3 · Web address -->
      <template #address>
        <div class="grid grid-cols-1 items-start gap-6 lg:grid-cols-[1fr_auto]">
          <div class="space-y-4">
            <div>
              <label class="label" for="sl-base">Web address</label>
              <input
                id="sl-base"
                v-model="base"
                class="input mono h-9"
                :class="{ invalid: !!addressError }"
                :placeholder="DEMO_BASE"
                spellcheck="false"
                autocomplete="off"
                autofocus
                @blur="touched = true"
              />
              <p v-if="addressError" class="field-error">{{ addressError }}</p>
              <p v-else class="help">Codes are added automatically.</p>
            </div>
            <div class="space-y-2">
              <p class="flex gap-2">
                <span class="mono mt-px h-fit shrink-0 rounded-sm px-1" :style="codeTint(LINK_KEYS.picc)">p</span>
                <span>Encrypted UID + <Explain term="tap counter">tap count</Explain> · <b :style="{ color: keyInk(LINK_KEYS.picc) }">{{ keyShort(LINK_KEYS.picc) }}</b></span>
              </p>
              <p class="flex gap-2">
                <span class="mono mt-px h-fit shrink-0 rounded-sm px-1" :style="codeTint(LINK_KEYS.mac)">c</span>
                <span>Signature (CMAC) · <b :style="{ color: keyInk(LINK_KEYS.mac) }">{{ keyShort(LINK_KEYS.mac) }}</b></span>
              </p>
            </div>
          </div>
          <div class="flex flex-col items-center gap-3">
            <PhonePreview v-if="examples" :url="examples[0]" label="Example tap" />
            <div v-else class="flex h-40 w-[300px] items-center justify-center rounded-[26px] border-2 border-dashed border-line text-center text-xs text-subtle">
              <LoaderCircle v-if="building" :size="16" class="spin" />
              <span v-else class="px-6">Preview</span>
            </div>
          </div>
        </div>
      </template>

      <!-- 4 · Write to the tag -->
      <template #apply>
        <div class="space-y-4">
          <div class="card">
            <div class="card-header"><h3 class="card-title">Changes</h3></div>
            <div class="card-body space-y-3">
              <div>
                <p class="text-muted">New link (example codes)</p>
                <p class="mt-1"><LinkText :url="examples?.[0] ?? baseTrim" /></p>
              </div>
              <ul class="space-y-1.5">
                <li class="flex gap-2"><Check :size="16" class="mt-0.5 shrink-0 text-ok" /> Read: anyone</li>
                <li class="flex gap-2"><Check :size="16" class="mt-0.5 shrink-0 text-ok" /> Write and rules: <Explain term="master key">Key 0</Explain></li>
                <li class="flex gap-2"><Check :size="16" class="mt-0.5 shrink-0 text-ok" /> Tap count reset to 0</li>
              </ul>
              <p v-if="currentLink && !wrote" class="border-t border-line pt-3 text-muted">
                Replaces: <LinkText :url="currentLink" :picc-key="currentKeys.picc" :mac-key="currentKeys.mac" class="text-fg" />
              </p>
              <p v-else-if="summary.link.status === 'other' && !wrote" class="border-t border-line pt-3 text-muted">Replaces the current content.</p>
            </div>
          </div>

          <RiskNotice v-if="keys?.mode === 'factory'" variant="warning" title="Factory keys: test only">Anyone can forge these links.</RiskNotice>

          <ol v-if="started" class="space-y-2" aria-label="Progress">
            <li v-for="p in PROGRESS" :key="p.id" class="flex items-center gap-2.5">
              <LoaderCircle v-if="progress[p.id] === 'running'" :size="16" class="spin text-accent" />
              <Check v-else-if="progress[p.id] === 'done'" :size="16" class="text-ok" />
              <CircleX v-else-if="progress[p.id] === 'failed'" :size="16" class="text-danger" />
              <span v-else class="mx-[3px] size-2.5 rounded-full border border-line-strong" />
              <span :class="progress[p.id] === 'idle' ? 'text-subtle' : progress[p.id] === 'failed' ? 'text-danger' : ''">{{ p.text }}</span>
            </li>
          </ol>
          <p v-if="!summary.present" class="banner banner-info"><Nfc :size="18" class="mt-0.5 shrink-0 text-info" /> Place the tag on the reader.</p>
        </div>
      </template>

      <!-- 5 · Test -->
      <template #test>
        <TestStep v-if="applied?.sdm && keys" :sdm="applied.sdm" :key-mode="keys.mode" :uid="keys.uid" @checked="onChecked" />
      </template>

      <!-- 6 · Done -->
      <template #done>
        <div class="flex flex-col items-center gap-3 py-4 text-center">
          <div class="flex size-12 items-center justify-center rounded-full bg-ok-soft text-ok"><Check :size="26" /></div>
          <div class="max-w-xl space-y-2">
            <p class="text-[15px] font-semibold">Secure link active: <span class="mono">{{ baseTrim }}</span></p>
            <p v-if="keys?.mode === 'factory'" class="text-warn">Factory keys: test only.</p>
          </div>
        </div>
        <div v-if="keys?.mode === 'own'" class="mx-auto max-w-xl rounded-xl border border-line px-4 py-3">
          <p class="font-semibold">Server verification</p>
          <ul class="mt-1 list-disc space-y-1.5 pl-5 text-muted">
            <li><span class="mono text-fg">p</span>: encrypted PICC data, Key 1 (AES)</li>
            <li><span class="mono text-fg">c</span>: truncated CMAC, session key from Key 2, over the text after “https://” up to the c value</li>
            <li class="text-fg">Never share Key 0. Send Key 1 and 2 only over a secure channel.</li>
          </ul>
        </div>
      </template>
      <template #done-actions>
        <button type="button" class="btn" @click="checkLink"><SearchCheck :size="14" /> Check a link</button>
      </template>
    </WizardShell>
  </TaskPage>
</template>
