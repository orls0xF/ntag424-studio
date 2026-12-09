<script setup lang="ts">
// Guided task "Write a simple link": 1) type a web address, 2) see what the
// write changes (and give a key when rewriting needs one), 3) write one link
// record, read it back to confirm. Never changes the tag's settings or keys.
import { settings as prefs } from '../../state/settings';
import { computed, ref, watch } from 'vue';
import { CircleCheck, LoaderCircle, Nfc } from '@lucide/vue';
import * as api from '../../lib/api';
import type { FileSettings } from '../../lib/types';
import { plainError, plainErrorWith } from '../../lib/plainErrors';
import { linkIsDynamic, mirrorStart } from '../../lib/secureLink';
import { toAppError } from '../../lib/errors';
import { app, call, tagUid } from '../../state/app';
import { useTagSummary } from '../../state/summary';
import EmptyState from '../../components/EmptyState.vue';
import RiskNotice from '../../components/RiskNotice.vue';
import TaskPage from '../../components/TaskPage.vue';
import WizardShell, { type WizardStep } from '../../components/wizard/WizardShell.vue';
import BigLink from './read-write-check/BigLink.vue';
import KeyNeed from './read-write-check/KeyNeed.vue';
import { checkAddress } from './read-write-check/address';
import { keyName, rewriteAccess } from './read-write-check/access';
import { openWith, type KeyChoice } from './read-write-check/keyChoice';
import { openTask, taskById } from './tasks';

const task = taskById('write-link');
const { summary, refresh, noteKeys } = useTagSummary();

const STEPS: WizardStep[] = [
  { id: 'address', title: 'URI' },
  { id: 'check', title: 'Check' },
  { id: 'write', title: 'Write' },
];

const step = ref(0);
const busy = ref(false);
const error = ref<string | null>(null);
const done = ref(false);
const wrote = ref(false);

// ---- step 1: address (starts from the tag's current static link, to edit it)
const address = ref(summary.link.status === 'link' && !summary.link.dynamic ? (summary.link.url ?? '') : '');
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
const writeKeys = computed(() => (access.value.kind === 'key' ? access.value.keys : []));
const writeKeyNo = ref(0);
const nowDynamic = computed(() => linkIsDynamic(settings.value, summary.ndef?.nlen ?? null));
/** Where the tag would write its per-tap codes into the new link, if it would overlap it. */
const overlap = computed(() => {
  const start = settings.value?.sdmEnabled ? mirrorStart(settings.value.sdm) : null;
  const len = check.value.fileLength;
  return start !== null && len !== null && len > start ? len - start : 0;
});
const keyChoice = ref<KeyChoice | null>(null);
const blocked = computed(() => access.value.kind === 'off');

const current = computed(() => {
  switch (summary.link.status) {
    case 'link':
      return summary.link.url ?? '';
    case 'empty':
      return 'Empty';
    case 'other':
      return 'Not a link';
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
        (!needsKey.value || !!keyChoice.value)
      );
  }
});
const continueLabel = computed(() => (step.value === 2 ? 'Write' : 'Continue'));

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
      const c = keyChoice.value;
      if (!c) return;
      try {
        await openWith(writeKeyNo.value, c, tagUid.value);
      } catch (e) {
        error.value =
          toAppError(e).sw === 0x91ae
            ? `Wrong key (not ${keyName(writeKeyNo.value)}).`
            : plainError(e);
        step.value = 1;
        return;
      }
      // Keep a session the user unlocked on the chip screen.
      session = c.source !== 'session';
      if (writeKeyNo.value === 0 && c.source === 'factory') noteKeys('factory');
    }
    await call(() => api.ndefWrite([{ kind: 'uri', uri: url }]));
    wrote.value = true;
    try {
      const info = await call(() => api.ndefRead(prefs.readInSession));
      readBack.value = info.records.find((r) => r.uri)?.uri ?? null;
      if (readBack.value !== url) {
        error.value = `Written, but read back ${readBack.value ? `“${readBack.value}”` : 'no link'}. Retry.`;
        return;
      }
    } catch (e) {
      readBackNote.value = plainErrorWith(e, 'Written, not verified.');
    }
    done.value = true;
  } catch (e) {
    error.value = wrote.value ? plainError(e) : plainErrorWith(e, 'Nothing written.');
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
      @back="error = null"
      @dismiss-error="error = null"
    >
      <!-- Step 1 -->
      <template #address>
        <div class="max-w-2xl space-y-3">
          <div>
            <label class="label" for="wl-url">URI</label>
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
            <p v-if="check.problem" class="field-error">{{ check.problem }}</p>
            <p v-else-if="check.hint" class="mt-1 text-[12.5px] text-warn">
              {{ check.hint }}
              <button v-if="check.fix" type="button" class="ml-1 text-accent underline-offset-2 hover:underline" @click="address = check.fix">
                Use {{ check.fix }}
              </button>
            </p>
          </div>

          <RiskNotice v-if="summary.link.dynamic" variant="warning" title="Replaces the SDM URI" />
        </div>
      </template>

      <!-- Step 2 -->
      <template #check>
        <EmptyState v-if="!summary.present" :icon="Nfc" title="No tag" />
        <p v-else-if="loadingSettings || !settings" class="flex items-center gap-2 text-muted">
          <LoaderCircle v-if="loadingSettings" :size="14" class="spin" /> {{ loadingSettings ? 'Checking…' : 'Check failed' }}
        </p>
        <div v-else class="max-w-3xl space-y-4">
          <dl class="info-dl">
            <dt>Now</dt>
            <dd class="font-mono text-[12.5px] break-all">{{ current }}</dd>
            <template v-if="access.kind !== 'off'">
              <dt>After</dt>
              <dd class="font-mono text-[12.5px] font-semibold break-all">{{ check.url }}</dd>
            </template>
          </dl>

          <!-- Cannot be rewritten -->
          <RiskNotice v-if="access.kind === 'off' && access.forever" variant="warning" title="Locked forever" />
          <RiskNotice v-else-if="access.kind === 'off'" variant="warning" title="W: Never" />

          <template v-else>
            <!-- Replaces a secure link -->
            <RiskNotice v-if="nowDynamic && overlap === 0" variant="warning" title="Replaces the SDM URI" />
            <RiskNotice v-if="overlap > 0" variant="warning" title="Overlaps the SDM offsets">SDM codes overwrite the last {{ overlap }} bytes</RiskNotice>

            <!-- Key -->
            <KeyNeed v-if="needsKey" v-model="keyChoice" v-model:key-no="writeKeyNo" name="wl-key" role="W" :keys="writeKeys" :tag-uid="tagUid" />
            <RiskNotice v-else-if="access.kind === 'anyone'" title="W: Anyone" />
          </template>
        </div>
      </template>

      <!-- Step 3 -->
      <template #write>
        <EmptyState v-if="!summary.present" :icon="Nfc" title="No tag" />
        <dl v-else class="info-dl">
          <dt>UID</dt>
          <dd class="mono">{{ tagUid ?? '–' }}</dd>
          <dt>URI</dt>
          <dd class="font-mono text-[14px] break-all">{{ check.url }}</dd>
        </dl>
      </template>

      <!-- Done -->
      <template #done>
        <div class="flex flex-col items-center gap-3 py-4 text-center">
          <div class="flex size-12 items-center justify-center rounded-full bg-ok-soft text-ok"><CircleCheck :size="26" /></div>
          <div>
            <p class="text-[15px] font-semibold">URI written{{ readBackNote ? '' : ' · verified' }}</p>
          </div>
          <div class="w-full max-w-2xl text-left">
            <BigLink v-if="check.url" :url="check.url" />
          </div>
          <p v-if="readBackNote" class="max-w-lg text-warn">{{ readBackNote }}</p>
        </div>
      </template>
      <template #done-actions>
        <button type="button" class="btn" @click="openRead">Tag summary</button>
      </template>
    </WizardShell>
  </TaskPage>
</template>
