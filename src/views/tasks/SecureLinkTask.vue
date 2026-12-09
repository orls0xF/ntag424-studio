<script setup lang="ts">
import { sdmDefaults } from '../../state/settings';
// Guided task "Set up SDM": an NDEF URI in File 02 with SDM codes that the tag
// renews at every read, verifiable with the keys.
//
// Steps: plan → keys (only the keys the write needs now: the W key, then the C
// key; each from Unlocked / Known value / Your keys / factory / paste) → URL
// template and recipe (every value editable in place; the Rust builder judges)
// → write (authenticate W, write the NDEF, authenticate C if it is another key,
// ChangeFileSettings with SDM) → test (optional: PICC / MAC keys asked there)
// → done. Recipe helpers in ./secure-link/secureLink.ts.
import { computed, reactive, ref, watch } from 'vue';
import { Check, CircleX, LoaderCircle, Nfc, SearchCheck } from '@lucide/vue';
import * as api from '../../lib/api';
import type { AccessCond, CommMode, FileSettings, SunTemplate } from '../../lib/types';
import { FREE, NEVER } from '../../lib/fileSettings';
import { plainError } from '../../lib/plainErrors';
import { linkTemplate } from '../../lib/secureLink';
import { splitUri, uriFile } from '../../lib/ndef';
import { tagSettingsHex, useEncodedSettings } from '../../lib/encodedSettings';
import { app, call, tagUid } from '../../state/app';
import { useTagSummary } from '../../state/summary';
import Explain from '../../components/Explain.vue';
import RiskNotice from '../../components/RiskNotice.vue';
import TaskPage from '../../components/TaskPage.vue';
import WizardShell, { type WizardStep } from '../../components/wizard/WizardShell.vue';
import AccessPicker from '../../chip/files/AccessPicker.vue';
import { keyStates } from '../../chip/chipState';
import { RIGHTS, accessColor, accessInk, accessLabel, keyColor, keyInk, keyShort } from '../../chip/keys';
import { RIGHT_SHORT } from '../../chip/panel/names';
import { checkThisLink } from './read-write-check/handoff';
import KeyNeed from './read-write-check/KeyNeed.vue';
import { openWith, type KeyChoice } from './read-write-check/keyChoice';
import { openTask, taskById } from './tasks';
import LinkText from './secure-link/LinkText.vue';
import { rememberTest } from './secure-link/lastTest';
import TestStep from './secure-link/TestStep.vue';
import {
  DEFAULT_FILE_SIZE, TEMPLATE_EXAMPLE, addressProblem, authFailure, changeKeyOf, defaultRecipe, exampleLink, fileBlocker, settingsFailure,
  templateInput, writeFailure, writeKeys,
} from './secure-link/secureLink';

const task = taskById('secure-link');
const { summary, refresh } = useTagSummary();

const STEPS: WizardStep[] = [
  { id: 'intro', title: 'Plan' },
  { id: 'address', title: 'URL' },
  { id: 'keys', title: 'Keys' },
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

const recipe = reactive(defaultRecipe(summary.fileSettings));
// The file settings arrive after the dialog opened: start from them once.
watch(
  () => summary.fileSettings,
  (fs, old) => {
    if (!fs || old) return;
    Object.assign(recipe, defaultRecipe(fs));
    if (!touched.value) base.value = splitMacStart(currentTemplate());
  },
);
const introExamples = [exampleLink(TEMPLATE_EXAMPLE), exampleLink(TEMPLATE_EXAMPLE)];
const introBlock = computed<string | null>(() => (summary.present ? fileBlocker(summary.fileSettings) : null));

// ---------------------------------------------------------------- step 2: keys (the ones writing needs now)

const wKeys = computed(() => writeKeys(summary.fileSettings));
const cKey = computed(() => changeKeyOf(summary.fileSettings));
const wKeyNo = ref(wKeys.value[0] ?? 0);
const wChoice = ref<KeyChoice | null>(null);
const cKeyNo = ref(cKey.value ?? 0);
const cChoice = ref<KeyChoice | null>(null);
const needW = computed(() => wKeys.value.length > 0);
/** C is the same key as W: one authentication covers both. */
const cShared = computed(() => cKey.value !== null && needW.value && wKeyNo.value === cKey.value);
const needC = computed(() => cKey.value !== null && !cShared.value && !settingsSame.value);
const keysReady = computed(() => (!needW.value || !!wChoice.value) && (!needC.value || !!cChoice.value));

// ---------------------------------------------------------------- step 3: URL and recipe

/** Template of the current secure link, if the tag has one (to start from it). */
function currentTemplate(): string {
  const url = summary.link.dynamic ? summary.link.url : null;
  if (!url) return sdmDefaults.value.url;
  // Keep where the tag starts the MAC input: {MACSTART} unless it is the builder's default (right after the URI prefix).
  const sdm = summary.fileSettings?.sdm;
  const { textStart } = uriFile(url);
  if (sdm?.macInputOffset != null && sdm.macOffset != null && sdm.macInputOffset !== textStart) {
    const at = url.length - splitUri(url).text.length + (sdm.macInputOffset - textStart);
    if (at >= 0 && at <= url.length) return linkTemplate(url.slice(0, at) + '{MACSTART}' + url.slice(at), true);
  }
  return linkTemplate(url, true);
}
/** The SDMMAC also signs the URL text (MAC input from right after the URI prefix); off = empty MAC input ({MACSTART} right before {MAC}). */
const macSignsUrl = ref(true);
/** The URL field shows the link without a {MACSTART} that only marks an empty MAC input: that is the option above. */
function splitMacStart(t: string): string {
  if (!t.includes('{MACSTART}{MAC}')) return t;
  macSignsUrl.value = false;
  return t.replace('{MACSTART}{MAC}', '{MAC}');
}
const base = ref(splitMacStart(currentTemplate()));
const baseTrim = computed(() => base.value.trim());
const baseProblem = computed(() => addressProblem(base.value));
const touched = ref(false);

const template = ref<SunTemplate | null>(null);
/** The tag already has exactly these file settings (e.g. only the URL text after the codes changed): no ChangeFileSettings, no C key. */
const plannedSettings = useEncodedSettings(() => template.value?.settings ?? null);
const settingsSame = computed(() => !!summary.fileSettings && !!plannedSettings.value.hex && tagSettingsHex(summary.fileSettings) === plannedSettings.value.hex);
const building = ref(false);
const buildError = ref<string | null>(null);
const examples = ref<[string, string] | null>(null);
const limitText = ref('');
const limitProblem = computed(() => {
  const t = limitText.value.trim();
  if (!t) return null;
  return /^\d+$/.test(t) ? null : 'Number';
});
watch(limitText, (t) => {
  recipe.readCtrLimit = /^\d+$/.test(t.trim()) ? Number(t.trim()) : null;
});

let timer: ReturnType<typeof setTimeout> | undefined;
let seq = 0;
watch(
  [baseTrim, () => JSON.stringify(recipe), macSignsUrl],
  ([b]) => {
    clearTimeout(timer);
    template.value = null;
    buildError.value = null;
    examples.value = null;
    if (addressProblem(b)) return;
    building.value = true;
    timer = setTimeout(async () => {
      const my = ++seq;
      try {
        const full = macSignsUrl.value || b.includes('{MACSTART}') ? b : b.replace('{MAC}', '{MACSTART}{MAC}');
        const t = await api.sunBuildTemplate(templateInput(full, recipe));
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
  if (tooLong.value) return `Too long by ${tooLong.value} bytes`;
  return null;
});
const addressReady = computed(
  () => !baseProblem.value && !!template.value && !building.value && !tooLong.value && !buildError.value && !limitProblem.value,
);

const KEY_CHOICES: AccessCond[] = [0, 1, 2, 3, 4];
const CTR_CHOICES: AccessCond[] = [FREE, 0, 1, 2, 3, 4, NEVER];
const MODES: { id: CommMode; label: string }[] = [
  { id: 'plain', label: 'Plain' },
  { id: 'mac', label: 'MAC' },
  { id: 'full', label: 'Full' },
];
const tokens = computed(() => ({ picc: baseTrim.value.includes('{PICC}'), mac: baseTrim.value.includes('{MAC}') }));

// ---------------------------------------------------------------- step 4: write

/** Phrase the new C needs (Never = locked forever, Anyone = free change), or null. */
const phrase = computed(() => (recipe.access.change === NEVER ? api.CONFIRM.lockForever : recipe.access.change === FREE ? api.CONFIRM.freeChange : null));
const typed = ref('');

type Phase = 'idle' | 'running' | 'done' | 'failed';
type ProgressId = 'authW' | 'write' | 'authC' | 'settings';
const progress = ref<Record<ProgressId, Phase>>({ authW: 'idle', write: 'idle', authC: 'idle', settings: 'idle' });
const started = computed(() => Object.values(progress.value).some((p) => p !== 'idle'));
const failed = computed(() => Object.values(progress.value).includes('failed'));
/** Settings of the NDEF file after a successful set-up. */
const applied = ref<FileSettings | null>(null);

const progressRows = computed(() => {
  const rows: { id: ProgressId; text: string }[] = [];
  if (needW.value) rows.push({ id: 'authW', text: `Authenticate ${keyShort(wKeyNo.value)}` });
  rows.push({ id: 'write', text: 'WriteData NDEF' });
  if (needC.value) rows.push({ id: 'authC', text: `Authenticate ${keyShort(cKeyNo.value)}` });
  if (!settingsSame.value) rows.push({ id: 'settings', text: 'ChangeFileSettings: SDM on' });
  return rows;
});

const currentLink = computed(() => (summary.link.status === 'link' ? summary.link.url : null));
/** Keys that make the codes of the link on the tag now (for their colours). */
const currentKeys = computed(() => {
  const sdm = summary.fileSettings?.sdmEnabled ? summary.fileSettings.sdm : null;
  return { picc: typeof sdm?.metaRead === 'number' && sdm.metaRead <= 4 ? sdm.metaRead : 1, mac: typeof sdm?.fileRead === 'number' && sdm.fileRead <= 4 ? sdm.fileRead : 2 };
});
/** The PICC / MAC key of the new link is still the factory key. */
const factoryCodes = computed(() => [recipe.picc, recipe.mac].filter((k, i) => (i === 0 ? tokens.value.picc : tokens.value.mac) && keyStates.value[k] === 'factory'));

async function apply(): Promise<boolean> {
  const t = template.value;
  if (!t) return false;
  // Taken now: reading the file below may end an unlocked session, which must not switch the key source.
  const w = wChoice.value;
  const c = cChoice.value;
  error.value = null;
  progress.value = { authW: 'idle', write: 'idle', authC: 'idle', settings: 'idle' };
  const fail = (at: ProgressId, msg: string) => {
    progress.value[at] = 'failed';
    error.value = msg;
    return false;
  };
  const first: ProgressId = needW.value ? 'authW' : 'write';

  let before: FileSettings;
  try {
    before = await call(() => api.fileGetSettings(2));
  } catch (e) {
    return fail(first, authFailure(e));
  }
  const blocker = fileBlocker(before);
  if (blocker) return fail(first, blocker);
  if (t.fileLength > before.size) return fail(first, 'Link too long for this tag.');

  if (needW.value) {
    progress.value.authW = 'running';
    try {
      if (!w) throw { code: 'input', message: 'No W key chosen', sw: null };
      await openWith(wKeyNo.value, w, tagUid.value);
    } catch (e) {
      return fail('authW', authFailure(e));
    }
    progress.value.authW = 'done';
  }

  progress.value.write = 'running';
  try {
    await call(() => api.fileWrite(2, 0, t.ndefFileHex));
  } catch (e) {
    return fail('write', writeFailure(e));
  }
  wrote.value = true;
  progress.value.write = 'done';

  if (settingsSame.value) {
    // Same SDM layout as on the tag: the settings stay as they are.
    applied.value = before;
    await refresh();
    return true;
  }

  if (needC.value) {
    progress.value.authC = 'running';
    try {
      if (!c) throw { code: 'input', message: 'No C key chosen', sw: null };
      await openWith(cKeyNo.value, c, tagUid.value);
    } catch (e) {
      return fail('authC', settingsFailure(e, before.sdmEnabled));
    }
    progress.value.authC = 'done';
  }

  progress.value.settings = 'running';
  try {
    const settings = JSON.parse(JSON.stringify(t.settings)) as typeof t.settings;
    applied.value = await call(() => api.fileChangeSettings(2, settings, api.ackFor(typed.value)));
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

// ---------------------------------------------------------------- step 5: test (optional)

const tested = ref(false);
const testOk = ref(false);
/** The last link read in the test, handed to "Check link". */
const testedUrl = ref<string | null>(null);
function onChecked(ok: boolean, url: string | null) {
  if (ok) rememberTest(tagUid.value);
  tested.value = true;
  testOk.value = ok;
  testedUrl.value = url;
}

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
      return summary.present && !!template.value && (!phrase.value || typed.value === phrase.value);
    default:
      return true;
  }
});

const continueLabel = computed(() => {
  if (stepId.value === 'apply') return failed.value ? 'Try again' : 'Write';
  if (stepId.value === 'test') return tested.value ? 'Finish' : 'Skip test';
  return 'Continue';
});

async function onContinue() {
  error.value = null;
  switch (stepId.value) {
    case 'intro':
      step.value = 1;
      break;
    case 'address':
      touched.value = true;
      // Keys already known (unlocked, typed, factory) or not needed: skip asking.
      if (addressReady.value) step.value = keysReady.value ? 3 : 2;
      break;
    case 'keys':
      step.value = 3;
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
  if (stepId.value === 'apply' || stepId.value === 'test') progress.value = { authW: 'idle', write: 'idle', authC: 'idle', settings: 'idle' };
}

function badge(k: AccessCond) {
  return { '--bc': keyColor(k), '--bi': keyInk(k) };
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
      <!-- 1 · Plan -->
      <template #intro>
        <div class="space-y-4">
          <dl class="info-dl">
            <dt>File</dt>
            <dd>File 02 · <Explain term="NDEF">NDEF</Explain></dd>
            <dt><Explain term="SDM">SDM</Explain></dt>
            <dd>
              <span class="mono">{PICC}</span> PICCData
              <span class="vbadge" :style="badge(recipe.picc)">{{ keyShort(recipe.picc) }}</span>
              <span class="mono ml-2">{MAC}</span> SDMMAC
              <span class="vbadge" :style="badge(recipe.mac)">{{ keyShort(recipe.mac) }}</span>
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

      <!-- 2 · Keys the write needs now -->
      <template #keys>
        <div class="space-y-5">
          <p v-if="!summary.present" class="banner"><Nfc :size="16" class="mt-0.5 shrink-0 text-muted" /> No tag</p>
          <KeyNeed v-if="needW" v-model="wChoice" v-model:key-no="wKeyNo" name="sl-w" :role="cShared ? 'W · C' : 'W'" :keys="wKeys" :tag-uid="tagUid" />
          <p v-else class="text-muted">W: Anyone · no key</p>
          <KeyNeed v-if="needC" v-model="cChoice" v-model:key-no="cKeyNo" name="sl-c" role="C" :keys="[cKey!]" :tag-uid="tagUid" />
          <p v-else-if="cKey === null" class="text-muted">C: Anyone · no key</p>
        </div>
      </template>

      <!-- 3 · URL and recipe -->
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
            <p class="mt-1 text-[12px] text-subtle mono">{PICC} {MAC} {UID} {CTR} {ENC:n} {MACSTART}</p>
          </div>

          <div class="recipe">
            <label for="sl-picc">PICC</label>
            <AccessPicker id="sl-picc" v-model="recipe.picc" :choices="KEY_CHOICES" />
            <label for="sl-mac">MAC</label>
            <AccessPicker id="sl-mac" v-model="recipe.mac" :choices="KEY_CHOICES" />
            <label for="sl-ctr" title="SDMCtrRet: GetFileCounters">CtrRet</label>
            <AccessPicker id="sl-ctr" v-model="recipe.ctrRet" :choices="CTR_CHOICES" />
            <label for="sl-limit" title="SDMReadCtrLimit">Ctr limit</label>
            <div>
              <input id="sl-limit" v-model="limitText" class="input mono h-8" :class="{ invalid: !!limitProblem }" placeholder="none" inputmode="numeric" autocomplete="off" />
            </div>
            <template v-for="r in RIGHTS" :key="r">
              <label :for="`sl-${r}`">{{ RIGHT_SHORT[r] }}</label>
              <AccessPicker :id="`sl-${r}`" v-model="recipe.access[r]" />
            </template>
            <span class="lbl">Comm</span>
            <div class="seg" role="group" aria-label="Communication mode">
              <button v-for="m in MODES" :key="m.id" type="button" class="flex-1" :aria-pressed="recipe.commMode === m.id" @click="recipe.commMode = m.id">{{ m.label }}</button>
            </div>
            <label for="sl-macurl" title="SDMMACInputOffset">MAC signs URL</label>
            <div><input id="sl-macurl" v-model="macSignsUrl" type="checkbox" class="size-4 align-middle" /></div>
          </div>

          <dl class="info-dl">
            <dt>URI</dt>
            <dd>
              <LinkText v-if="examples" :url="examples[0]" :picc-key="recipe.picc" :mac-key="recipe.mac" />
              <LoaderCircle v-else-if="building" :size="14" class="spin text-muted" />
              <span v-else class="text-muted">–</span>
            </dd>
            <template v-if="template">
              <dt>Size</dt>
              <dd class="tabular-nums">{{ template.fileLength }} / {{ fileSize }} bytes</dd>
            </template>
          </dl>
        </div>
      </template>

      <!-- 4 · Write to the tag -->
      <template #apply>
        <div class="space-y-4">
          <dl class="info-dl">
            <dt>New URI</dt>
            <dd><LinkText :url="examples?.[0] ?? baseTrim" :picc-key="recipe.picc" :mac-key="recipe.mac" /></dd>
            <template v-if="currentLink && !wrote">
              <dt>Replaces</dt>
              <dd><LinkText :url="currentLink" :picc-key="currentKeys.picc" :mac-key="currentKeys.mac" /></dd>
            </template>
            <template v-else-if="summary.link.status === 'other' && !wrote">
              <dt>Replaces</dt>
              <dd>current NDEF</dd>
            </template>
            <template v-for="r in RIGHTS" :key="r">
              <dt>{{ RIGHT_SHORT[r] }}</dt>
              <dd><span class="vbadge" :style="{ '--bc': accessColor(recipe.access[r]), '--bi': accessInk(recipe.access[r]) }">{{ accessLabel(recipe.access[r]) }}</span></dd>
            </template>
            <dt>Comm</dt>
            <dd>{{ recipe.commMode }}</dd>
            <dt>Read ctr</dt>
            <dd>{{ settingsSame ? 'unchanged (settings stay)' : '→ 0' }}</dd>
          </dl>

          <RiskNotice v-if="factoryCodes.length" variant="warning" title="Factory keys">{{ factoryCodes.map(keyShort).join(', ') }}: PICC / MAC can be forged</RiskNotice>

          <div v-if="phrase">
            <RiskNotice :variant="phrase === api.CONFIRM.lockForever ? 'irreversible' : 'warning'" :title="phrase === api.CONFIRM.lockForever ? 'C: Never' : 'C: Anyone'" />
            <label class="label mt-2" for="sl-phrase">Type <span class="mono font-semibold text-danger">{{ phrase }}</span></label>
            <input id="sl-phrase" v-model="typed" class="input mono max-w-md" autocomplete="off" spellcheck="false" />
          </div>

          <ol v-if="started" class="space-y-2" aria-label="Progress">
            <li v-for="p in progressRows" :key="p.id" class="flex items-center gap-2.5">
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

      <!-- 5 · Test (optional) -->
      <template #test>
        <TestStep v-if="applied?.sdm" :sdm="applied.sdm" :uid="tagUid" @checked="onChecked" />
      </template>

      <!-- 6 · Done -->
      <template #done>
        <div class="flex flex-col items-center gap-3 py-4 text-center">
          <div class="flex size-12 items-center justify-center rounded-full bg-ok-soft text-ok"><Check :size="26" /></div>
          <div class="max-w-xl space-y-2">
            <p class="text-[15px] font-semibold">SDM on: <span class="mono">{{ baseTrim }}</span></p>
            <p v-if="!tested" class="text-muted">Not tested</p>
            <p v-else-if="!testOk" class="text-warn">Test failed</p>
          </div>
        </div>
        <dl v-if="applied?.sdm" class="info-dl mx-auto max-w-xl">
          <template v-if="applied.sdm.metaRead <= 4">
            <dt class="mono">{PICC}</dt>
            <dd>PICCData · AES {{ keyShort(applied.sdm.metaRead) }}</dd>
          </template>
          <template v-if="applied.sdm.fileRead <= 4">
            <dt class="mono">{MAC}</dt>
            <dd>SDMMAC · session key from {{ keyShort(applied.sdm.fileRead) }}</dd>
          </template>
        </dl>
      </template>
      <template #done-actions>
        <button type="button" class="btn" @click="checkLink"><SearchCheck :size="14" /> Check link</button>
      </template>
    </WizardShell>
  </TaskPage>
</template>

<style scoped>
.recipe {
  display: grid;
  grid-template-columns: 64px minmax(0, 1fr) 64px minmax(0, 1fr);
  gap: 8px 12px;
  align-items: center;
  max-width: 640px;
}
.recipe > label,
.recipe > .lbl {
  font-size: 12px;
  font-weight: 650;
  color: var(--c-muted);
}
</style>
