<script setup lang="ts">
// Guided task "Check a link": 1) paste a link (or read it from the tag on the
// reader), 2) say where the tag's keys are, 3) see a plain verdict: genuine and
// new tap, copied or reused, not valid, or cannot check. The check runs offline
// (sunVerify); the tag is only read, and only when the user asks.
import { spacedHex } from '../../lib/hex';
import { computed, onMounted, ref } from 'vue';
import { CircleCheck, CircleHelp, CircleX, Hand, History, LoaderCircle, Radio, TriangleAlert } from '@lucide/vue';
import * as api from '../../lib/api';
import { isDemo, loadMock } from '../../lib/bridge';
import type { SdmSettings } from '../../lib/types';
import { plainError } from '../../lib/plainErrors';
import { app, call, tagUid } from '../../state/app';
import { useTagSummary } from '../../state/summary';
import TaskPage from '../../components/TaskPage.vue';
import WizardShell, { type WizardStep } from '../../components/wizard/WizardShell.vue';
import KeySource from './read-write-check/KeySource.vue';
import { checkLink, findCodes, fitsSettings, isWebLink, type CheckOutcome } from './read-write-check/checkLink';
import { takeLinkToCheck } from './read-write-check/handoff';
import type { KeyChoice } from './read-write-check/keyChoice';
import { taskById } from './tasks';
import { FACTORY_KEY_HEX, knownKey } from '../../state/knownKeys';
import { keyStates } from '../../chip/chipState';
import { isKeyNo } from '../../chip/keys';
import { keyVersions, savedKey } from '../../chip/keysui/keyFacts';
import type { KeyNo } from '../../chip/chipState';

const task = taskById('check-link');
const { summary } = useTagSummary();

const STEPS: WizardStep[] = [
  { id: 'link', title: 'URI' },
  { id: 'keys', title: 'Keys' },
  { id: 'result', title: 'Result' },
];

const step = ref(0);
const busy = ref(false);
const error = ref<string | null>(null);

// ---- step 1: the link
const url = ref(takeLinkToCheck() ?? '');
const reading = ref(false);
const readNote = ref<string | null>(null);
/** Secure-link settings of the tag on the reader (null when there is no tag or no secure link on it). */
const tagSdm = ref<SdmSettings | null>(null);

const linkState = computed<'empty' | 'not-link' | 'secure' | 'plain'>(() => {
  const t = url.value.trim();
  if (!t) return 'empty';
  if (!isWebLink(t)) return 'not-link';
  return findCodes(t) || (tagSdm.value && fitsSettings(t, tagSdm.value)) ? 'secure' : 'plain';
});

async function loadTagSettings() {
  tagSdm.value = null;
  if (!summary.present) return;
  // Already read from this tag: no need to ask it again.
  if (summary.fileSettings) {
    tagSdm.value = summary.fileSettings.sdmEnabled ? summary.fileSettings.sdm : null;
    return;
  }
  try {
    const fs = await call(() => api.fileGetSettings(2));
    tagSdm.value = fs.sdmEnabled ? fs.sdm : null;
  } catch {
    /* no settings: the check works them out from the link */
  }
}

// The tag's settings help recognise a link whose code is not in a usual place (read-only, the tap counter does not move).
onMounted(loadTagSettings);

/** The file read from the tag and its link: SUN offsets come from it when the link is unchanged. */
const tagFile = ref<{ url: string; hex: string } | null>(null);
// A link handed over from the chip is the one last read from this tag: its file is known too.
if (url.value && summary.ndef && summary.link.url === url.value) tagFile.value = { url: url.value, hex: summary.ndef.fileHex };

async function readFromTag() {
  reading.value = true;
  readNote.value = null;
  error.value = null;
  try {
    const info = await call(() => api.ndefRead());
    const uri = info.records.find((r) => r.uri)?.uri ?? null;
    tagFile.value = uri ? { url: uri, hex: info.fileHex } : null;
    if (uri) url.value = uri;
    else readNote.value = 'Tag has no link';
    await loadTagSettings();
  } catch (e) {
    error.value = plainError(e);
  } finally {
    reading.value = false;
  }
}

async function simulateTap() {
  const m = await loadMock();
  const u = await m.demoControls.tap();
  if (u) url.value = u;
}

// ---- step 2: the keys
const choice = ref<KeyChoice | null>(null);
/** The link was just read from the tag on the reader and both of its SDM keys are known in this window: no need to ask. */
const knownPair = computed(() => {
  const sdm = tagSdm.value;
  if (!sdm || !tagFile.value || tagFile.value.url !== url.value.trim()) return null;
  const hex = (k: number) => (k >= 0 && k <= 4 ? (knownKey(k)?.hex ?? (keyStates.value[k] === 'factory' ? FACTORY_KEY_HEX : null)) : null);
  const sig = hex(sdm.fileRead);
  const meta = isKeyNo(sdm.metaRead) ? hex(sdm.metaRead) : sig;
  return sig && meta ? { meta, sig } : null;
});

/** Keys offered first: the factory keys when the link is this tag's and its SDM keys look factory (version 00, nothing saved). */
const keysInitial = computed<'vault' | 'factory'>(() => {
  const sdm = tagSdm.value;
  if (!sdm || !tagFile.value || tagFile.value.url !== url.value.trim()) return 'vault';
  const ks = [sdm.metaRead, sdm.fileRead].filter(isKeyNo);
  const factoryLike = (k: KeyNo) =>
    keyStates.value[k] === 'factory' || knownKey(k)?.source === 'factory' || (keyStates.value[k] !== 'custom' && keyVersions[k]?.value === 0 && !savedKey(k).current);
  return ks.length && ks.every(factoryLike) ? 'factory' : 'vault';
});

// ---- step 3: the result
const outcome = ref<CheckOutcome | null>(null);
const detailsOpen = ref(false);

async function runCheck() {
  if (!choice.value) return;
  busy.value = true;
  error.value = null;
  try {
    outcome.value = await checkLink({
      url: url.value,
      tagSdm: tagSdm.value,
      tagUid: tagUid.value,
      choice: choice.value,
      entries: app.vaultEntries,
      tagFile: tagFile.value,
    });
    detailsOpen.value = false;
    step.value = 2;
  } finally {
    busy.value = false;
  }
}

// ---- navigation
const canContinue = computed(() => {
  switch (step.value) {
    case 0:
      return linkState.value === 'secure';
    case 1:
      return !!choice.value;
    default:
      return true;
  }
});
const continueLabel = computed(() => ['Continue', 'Check', 'Check another'][step.value]);

async function onContinue(s: number) {
  error.value = null;
  if (s === 0) {
    busy.value = true;
    try {
      await loadTagSettings();
    } finally {
      busy.value = false;
    }
    step.value = 1;
  } else if (s === 1) {
    await runCheck();
  } else {
    url.value = '';
    outcome.value = null;
    readNote.value = null;
    step.value = 0;
  }
}

const VERDICT = {
  genuine: { title: 'Valid', icon: CircleCheck, color: 'text-ok' },
  reused: { title: 'Replayed', icon: History, color: 'text-warn' },
  invalid: { title: 'Invalid', icon: CircleX, color: 'text-danger' },
  cant: { title: 'Not checked', icon: CircleHelp, color: 'text-muted' },
} as const;
const verdict = computed(() => (outcome.value ? VERDICT[outcome.value.kind] : null));
const SOURCE = { tag: 'tag (GetFileSettings)', link: 'guessed from the URI' } as const;
</script>

<template>
  <TaskPage :title="task.title">
    <WizardShell
      v-model:step="step"
      :steps="STEPS"
      :can-continue="canContinue"
      :busy="busy"
      :continue-label="continueLabel"
      :error="error"
      @continue="onContinue"
      @back="error = null"
      @dismiss-error="error = null"
    >
      <!-- Step 1 -->
      <template #link>
        <div class="max-w-3xl space-y-3">
          <div>
            <label class="sr-only" for="cl-url">URI</label>
            <textarea
              id="cl-url"
              v-model="url"
              rows="3"
              class="textarea font-mono text-[13px]"
              placeholder="https://…"
              spellcheck="false"
              autofocus
              @keydown.enter.exact.prevent="canContinue && !busy && onContinue(0)"
            />
          </div>
          <div class="flex flex-wrap items-center gap-2">
            <button type="button" class="btn btn-sm" :disabled="!summary.present || reading" @click="readFromTag">
              <LoaderCircle v-if="reading" :size="13" class="spin" />
              <Radio v-else :size="13" />
              Read from tag
            </button>
            <button v-if="isDemo" type="button" class="btn btn-sm" title="Demo only" @click="simulateTap">
              <Hand :size="13" /> Demo: external read
            </button>
            <span v-if="summary.present" class="text-xs text-subtle">read ctr +1</span>
          </div>
          <p v-if="readNote" class="text-warn">{{ readNote }}</p>

          <p v-if="linkState === 'not-link'" class="flex items-start gap-2 text-danger">
            <CircleX :size="16" class="mt-0.5 shrink-0" /> Not an https:// URI
          </p>
          <p v-else-if="linkState === 'secure'" class="flex items-start gap-2 text-ok">
            <CircleCheck :size="16" class="mt-0.5 shrink-0" /> PICC / MAC found
          </p>
          <p v-else-if="linkState === 'plain'" class="flex items-start gap-2 text-warn">
            <TriangleAlert :size="16" class="mt-0.5 shrink-0" />
            No PICC / MAC
          </p>
        </div>
      </template>

      <!-- Step 2 -->
      <template #keys>
        <div class="max-w-3xl">

          <KeySource v-model="choice" name="cl-key" :tag-uid="tagUid" allow-auto second-key :initial="keysInitial" :known-pair="knownPair" />
        </div>
      </template>

      <!-- Step 3 -->
      <template #result>
        <div v-if="outcome && verdict" class="max-w-3xl space-y-4">
          <div class="flex items-start gap-3" role="status">
            <component :is="verdict.icon" :size="28" class="shrink-0" :class="verdict.color" />
            <div class="min-w-0">
              <p class="text-xl font-semibold" :class="verdict.color">{{ verdict.title }}</p>
              <div class="mt-1 space-y-1 text-fg/90">
                <template v-if="outcome.kind === 'genuine'">
                  <p>
                    <span class="font-semibold">{{ outcome.tagName ?? (outcome.uid ? spacedHex(outcome.uid) : 'unknown UID') }}</span>
                    <template v-if="outcome.counter !== null"> · read ctr {{ outcome.counter }}<template v-if="outcome.firstSeen"> · first check</template></template>
                  </p>
                  <p v-if="outcome.counter === null">No read ctr: replay not detectable</p>
                </template>
                <template v-else-if="outcome.kind === 'reused'">
                  <p>read ctr {{ outcome.counter }} · last accepted {{ outcome.last }}</p>
                </template>
                <p v-else>{{ outcome.reason }}</p>
              </div>
            </div>
          </div>


          <template v-if="outcome.result || outcome.source">
            <div class="space-y-3">
              <p class="info-title">Details</p>
              <dl class="info-dl">
                <dt>SDM layout</dt>
                <dd>{{ outcome.source ? SOURCE[outcome.source] : '—' }}</dd>
                <template v-if="outcome.result">
                  <!-- the verdict line above already names the UID (valid) and the counter (valid, replayed) -->
                  <template v-if="!(outcome.kind === 'genuine' && !outcome.tagName)">
                    <dt>UID</dt>
                    <dd class="mono">{{ outcome.result.uid ? spacedHex(outcome.result.uid) : '—' }}</dd>
                  </template>
                  <template v-if="outcome.kind !== 'genuine' && outcome.kind !== 'reused'">
                    <dt>Read ctr</dt>
                    <dd class="mono">{{ outcome.result.counter ?? '—' }}</dd>
                  </template>
                  <dt>PICCDataTag</dt>
                  <dd class="mono">{{ outcome.result.piccDataTag === null ? '—' : '0x' + outcome.result.piccDataTag.toString(16).toUpperCase().padStart(2, '0') }}</dd>
                  <dt>MAC received</dt>
                  <dd class="mono">{{ outcome.result.macReceived ?? '—' }}</dd>
                  <dt>MAC expected</dt>
                  <dd class="mono">{{ outcome.result.macExpected ?? '—' }}</dd>
                  <dt>MAC input</dt>
                  <dd class="font-mono text-[12px] break-all">{{ outcome.result.macInput || '(empty)' }}</dd>
                </template>
              </dl>
              <ul v-if="outcome.result?.notes.length" class="space-y-1">
                <li v-for="n in outcome.result.notes" :key="n" class="text-xs text-muted">• {{ n }}</li>
              </ul>
            </div>
          </template>
        </div>
      </template>
    </WizardShell>
  </TaskPage>
</template>
