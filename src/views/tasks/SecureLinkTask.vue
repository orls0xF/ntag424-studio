<script setup lang="ts">
// Guided task "Set up SDM": an NDEF URI in File 02 with PICCData and SDMMAC
// that the tag renews at every read, verifiable with the keys.
//
// Steps: plan → keys (own keys saved in the vault, or factory keys for
// testing after an explicit opt-in) → URL template ({PICC} and {MAC} where the user wants them)
// → write (authenticate Key 0, write the NDEF, then ChangeFileSettings with
// SDM) → test (read without a key, verify with the keys) → done. The recipe itself is in ./secure-link/secureLink.ts.
import { computed, ref, watch } from 'vue';
import { Check, CircleX, LoaderCircle, Nfc, SearchCheck } from '@lucide/vue';
import * as api from '../../lib/api';
import type { FileSettings, SunTemplate } from '../../lib/types';
import { plainError } from '../../lib/plainErrors';
import { linkTemplate } from '../../lib/secureLink';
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
import TestStep from './secure-link/TestStep.vue';
import {
  DEFAULT_FILE_SIZE, LINK_KEYS, TEMPLATE_EXAMPLE, addressProblem, authFailure, exampleLink, fileBlocker, keyRef, settingsFailure,
  templateInput, writeFailure, type KeyMode,
} from './secure-link/secureLink';

const task = taskById('secure-link');
const { summary, noteKeys, refresh } = useTagSummary();

const STEPS: WizardStep[] = [
  { id: 'intro', title: 'Plan' },
  { id: 'keys', title: 'Keys' },
  { id: 'address', title: 'URL' },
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

const introExamples = [exampleLink(TEMPLATE_EXAMPLE), exampleLink(TEMPLATE_EXAMPLE)];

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

/** Template of the current secure link, if the tag has one (to start from it). */
function currentTemplate(): string {
  const url = summary.link.dynamic ? summary.link.url : null;
  return url ? linkTemplate(url, true) : '';
}
const base = ref(currentTemplate());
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
  { id: 'connect', text: 'Authenticate Key 0' },
  { id: 'write', text: 'WriteData NDEF' },
  { id: 'settings', text: 'ChangeFileSettings: SDM on' },
] as const;

const currentLink = computed(() => (summary.link.status === 'link' ? summary.link.url : null));
/** Keys that make the codes of the link on the tag now (for their colours). */
const currentKeys = computed(() => {
  const sdm = summary.fileSettings?.sdmEnabled ? summary.fileSettings.sdm : null;
  return { picc: typeof sdm?.metaRead === 'number' && sdm.metaRead <= 4 ? sdm.metaRead : LINK_KEYS.picc, mac: typeof sdm?.fileRead === 'number' && sdm.fileRead <= 4 ? sdm.fileRead : LINK_KEYS.mac };
});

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
  <TaskPage :title="task.title" :refresh-on-back="wrote">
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
        <div class="space-y-4">
          <dl class="info-dl">
            <dt>File</dt>
            <dd>File 02 · <Explain term="NDEF">NDEF</Explain></dd>
            <dt><Explain term="SDM">SDM</Explain></dt>
            <dd>
              <span class="mono">{PICC}</span> PICCData
              <span class="vbadge" :style="{ '--bc': keyColor(LINK_KEYS.picc), '--bi': keyInk(LINK_KEYS.picc) }">{{ keyShort(LINK_KEYS.picc) }}</span>
              <span class="mono ml-2">{MAC}</span> SDMMAC
              <span class="vbadge" :style="{ '--bc': keyColor(LINK_KEYS.mac), '--bi': keyInk(LINK_KEYS.mac) }">{{ keyShort(LINK_KEYS.mac) }}</span>
            </dd>
            <dt>Read 1</dt>
            <dd><LinkText :url="introExamples[0]" /></dd>
            <dt>Read 2</dt>
            <dd><LinkText :url="introExamples[1]" /></dd>
          </dl>
          <p v-if="!summary.present" class="banner"><Nfc :size="16" class="mt-0.5 shrink-0 text-muted" /> No tag</p>
          <RiskNotice v-else-if="introBlock" variant="warning" title="Not possible">{{ introBlock }}</RiskNotice>
          <RiskNotice v-else-if="summary.link.dynamic" title="Replaces current SDM">read ctr → 0</RiskNotice>
        </div>
      </template>

      <!-- 2 · Keys -->
      <template #keys>
        <KeysStep v-model:factory-ok="factoryOk" :readiness="readiness" />
      </template>

      <!-- 3 · Web address -->
      <template #address>
        <div class="space-y-4">
            <div>
              <label class="label" for="sl-base">URL</label>
              <input
                id="sl-base"
                v-model="base"
                class="input mono h-9"
                :class="{ invalid: !!addressError }"
                :placeholder="TEMPLATE_EXAMPLE"
                spellcheck="false"
                autocomplete="off"
                autofocus
                @blur="touched = true"
              />
              <p v-if="addressError" class="field-error">{{ addressError }}</p>
            </div>
            <dl class="info-dl">
              <dt>URI</dt>
              <dd>
                <LinkText v-if="examples" :url="examples[0]" />
                <LoaderCircle v-else-if="building" :size="14" class="spin text-muted" />
                <span v-else class="text-muted">–</span>
              </dd>
              <dt class="mono">{PICC}</dt>
              <dd>PICCData (UID + read ctr) <span class="vbadge" :style="{ '--bc': keyColor(LINK_KEYS.picc), '--bi': keyInk(LINK_KEYS.picc) }">{{ keyShort(LINK_KEYS.picc) }}</span></dd>
              <dt class="mono">{MAC}</dt>
              <dd>SDMMAC <span class="vbadge" :style="{ '--bc': keyColor(LINK_KEYS.mac), '--bi': keyInk(LINK_KEYS.mac) }">{{ keyShort(LINK_KEYS.mac) }}</span></dd>
            </dl>
        </div>
      </template>

      <!-- 4 · Write to the tag -->
      <template #apply>
        <div class="space-y-4">
          <dl class="info-dl">
            <dt>New URI</dt>
            <dd><LinkText :url="examples?.[0] ?? baseTrim" /></dd>
            <template v-if="currentLink && !wrote">
              <dt>Replaces</dt>
              <dd><LinkText :url="currentLink" :picc-key="currentKeys.picc" :mac-key="currentKeys.mac" /></dd>
            </template>
            <template v-else-if="summary.link.status === 'other' && !wrote">
              <dt>Replaces</dt>
              <dd>current NDEF</dd>
            </template>
            <dt>R</dt>
            <dd><span class="vbadge" style="--bc: var(--access-free); --bi: var(--access-free-ink)">Anyone</span></dd>
            <dt>W · RW · C</dt>
            <dd><span class="vbadge" :style="{ '--bc': keyColor(0), '--bi': keyInk(0) }">Key 0</span></dd>
            <dt>Read ctr</dt>
            <dd>0</dd>
          </dl>

          <RiskNotice v-if="keys?.mode === 'factory'" variant="warning" title="Factory keys">PICC / MAC can be forged</RiskNotice>

          <ol v-if="started" class="space-y-2" aria-label="Progress">
            <li v-for="p in PROGRESS" :key="p.id" class="flex items-center gap-2.5">
              <LoaderCircle v-if="progress[p.id] === 'running'" :size="16" class="spin text-accent" />
              <Check v-else-if="progress[p.id] === 'done'" :size="16" class="text-ok" />
              <CircleX v-else-if="progress[p.id] === 'failed'" :size="16" class="text-danger" />
              <span v-else class="mx-[3px] size-2.5 rounded-full border border-line-strong" />
              <span :class="progress[p.id] === 'idle' ? 'text-subtle' : progress[p.id] === 'failed' ? 'text-danger' : ''">{{ p.text }}</span>
            </li>
          </ol>
          <p v-if="!summary.present" class="banner"><Nfc :size="16" class="mt-0.5 shrink-0 text-muted" /> No tag</p>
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
            <p class="text-[15px] font-semibold">SDM on: <span class="mono">{{ baseTrim }}</span></p>
            <p v-if="keys?.mode === 'factory'" class="text-warn">Factory keys</p>
          </div>
        </div>
        <dl v-if="keys?.mode === 'own'" class="info-dl mx-auto max-w-xl">
          <dt class="mono">{PICC}</dt>
          <dd>PICCData · AES {{ keyShort(LINK_KEYS.picc) }}</dd>
          <dt class="mono">{MAC}</dt>
          <dd>SDMMAC (truncated CMAC) · session key from {{ keyShort(LINK_KEYS.mac) }} · input: URI after “https://” up to {MAC}</dd>
          <dt>Server</dt>
          <dd>{{ keyShort(LINK_KEYS.picc) }}, {{ keyShort(LINK_KEYS.mac) }} only · never Key 0</dd>
        </dl>
      </template>
      <template #done-actions>
        <button type="button" class="btn" @click="checkLink"><SearchCheck :size="14" /> Check link</button>
      </template>
    </WizardShell>
  </TaskPage>
</template>
