<script setup lang="ts">
// SUN template builder: URL template with token buttons, key selectors, live
// URL/offset/file preview, the resulting ChangeFileSettings, and the
// "Apply to tag" flow (write the NDEF file, then ChangeFileSettings).
import { computed, onMounted, ref, watch } from 'vue';
import { Check, CircleX, LoaderCircle, Send, TriangleAlert, Wand } from '@lucide/vue';
import * as api from '../../lib/api';
import type { AccessCond, AccessRights, AppError, CommMode, SunOffsetName, SunTemplate, SunTemplateInput } from '../../lib/types';
import { FREE, NEVER, needsFreeChange, needsLockForever, rangeTone, settingsPhrase, settingsToInput, type HexRange } from '../../lib/fileSettings';
import { toAppError } from '../../lib/errors';
import { tagSettingsHex, useEncodedSettings } from '../../lib/encodedSettings';
import { app, call, cardReady, loadFileSettings, run, tagUid } from '../../state/app';
import { toastError } from '../../state/toasts';
import { sdmDefaults } from '../../state/settings';
import { useTagSummary } from '../../state/summary';
import { defaultRecipe, tagTemplate } from '../tasks/secure-link/secureLink';
import AccessSelect from '../../components/AccessSelect.vue';
import HexViewer from '../../components/HexViewer.vue';
import SettingsDiff from '../../components/SettingsDiff.vue';
import Modal from '../../components/Modal.vue';
import KeyNeed from '../tasks/read-write-check/KeyNeed.vue';
import { openWith, type KeyChoice } from '../tasks/read-write-check/keyChoice';
import CopyButton from '../../components/CopyButton.vue';
import { builderSeed, lastTemplate } from './shared';
import { useEmbed } from '../../chip/embed';

const KEYS: AccessCond[] = [0, 1, 2, 3, 4];
const { summary } = useTagSummary();

// Starts from Settings → Set up SDM defaults; then from the tag's own SDM settings once read (see seedFromTag).
const start = defaultRecipe();
const urlTemplate = ref(sdmDefaults.value.url);
const metaReadKey = ref<AccessCond>(start.picc);
const fileReadKey = ref<AccessCond>(start.mac);
const ctrRetKey = ref<AccessCond>(start.ctrRet);
const limitOn = ref(false);
// No made-up default: the limit is typed when turned on (or comes from the tag).
const limit = ref<number | ''>('');
const limitError = computed(() => {
  if (!limitOn.value) return null;
  const v = limit.value as unknown;
  return typeof v === 'number' && Number.isInteger(v) && v >= 0 && v <= 0xffffff ? null : 'The counter limit must be a whole number from 0 to 16777215.';
});
const access = ref<AccessRights>({ ...start.access });
const commMode = ref<CommMode>(start.commMode);
/** The form was filled from a seed (another view) or the tag, or edited: the tag's settings no longer replace it. */
let seeded = false;

const TOKENS_BASE = [
  { t: '{PICC}', help: 'PICCData · 32 hex · MetaRead key' },
  { t: '{UID}', help: 'UID · 14 hex · MetaRead Anyone' },
  { t: '{CTR}', help: 'Read ctr · 6 hex · MetaRead Anyone' },
  { t: '{MAC}', help: 'SDMMAC · 16 hex · FileRead key' },
  { t: '{MACSTART}', help: 'MAC input start · 0 B' },
  { t: '{ENC:32}', help: 'ENC file data · n×32 hex · needs {MAC}' },
];
/** TagTamper only (NT4H2421Tx §9.3.5): the loop status, plain or inside the ENC plaintext. */
const TOKENS_TT = [
  { t: '{TT}', help: 'Tamper status · 2 chars (C / O / I) · plain' },
  { t: '{ENC:32:TT}', help: 'ENC file data with the tamper status encrypted · needs {MAC}' },
];
const TOKENS = computed(() => (summary.tagTamper ? [...TOKENS_BASE, ...TOKENS_TT] : TOKENS_BASE));

const input = ref<HTMLInputElement | null>(null);
function insertToken(tok: string) {
  const el = input.value;
  const v = urlTemplate.value;
  const a = el?.selectionStart ?? v.length;
  const b = el?.selectionEnd ?? v.length;
  urlTemplate.value = v.slice(0, a) + tok + v.slice(b);
  requestAnimationFrame(() => {
    el?.focus();
    el?.setSelectionRange(a + tok.length, a + tok.length);
  });
}

// Settings handed over by another view (e.g. "Customize" in the secure link task).
watch(
  builderSeed,
  (seed) => {
    if (!seed) return;
    builderSeed.value = null;
    seeded = true;
    urlTemplate.value = seed.urlTemplate;
    metaReadKey.value = seed.metaReadKey;
    fileReadKey.value = seed.fileReadKey;
    ctrRetKey.value = seed.ctrRetKey;
    limitOn.value = seed.readCtrLimit !== null;
    if (seed.readCtrLimit !== null) limit.value = seed.readCtrLimit;
    access.value = { ...seed.access };
    commMode.value = seed.commMode;
  },
  { immediate: true },
);

const request = computed<SunTemplateInput>(() => ({
  urlTemplate: urlTemplate.value,
  metaReadKey: metaReadKey.value,
  fileReadKey: fileReadKey.value,
  ctrRetKey: ctrRetKey.value,
  readCtrLimit: limitOn.value && !limitError.value && limit.value !== '' ? limit.value : null,
  access: { ...access.value },
  commMode: commMode.value,
}));

const template = ref<SunTemplate | null>(null);
const buildError = ref<string | null>(null);
const building = ref(false);
let timer: ReturnType<typeof setTimeout> | undefined;
let seq = 0;
watch(
  request,
  (req) => {
    clearTimeout(timer);
    // Nothing typed yet: nothing to build, and no error to show.
    if (!req.urlTemplate.trim()) {
      ++seq;
      template.value = null;
      buildError.value = null;
      building.value = false;
      return;
    }
    timer = setTimeout(async () => {
      const my = ++seq;
      building.value = true;
      try {
        const t = await api.sunBuildTemplate(req);
        if (my !== seq) return;
        template.value = t;
        lastTemplate.value = t;
        buildError.value = null;
      } catch (e) {
        if (my !== seq) return;
        buildError.value = toAppError(e).message;
      } finally {
        if (my === seq) building.value = false;
      }
    }, 200);
  },
  { immediate: true, deep: true },
);

onMounted(() => {
  if (cardReady.value && !app.fileSettings[2]) void loadFileSettings(2, true);
});

// URL preview with highlighted dynamic parts.
// Offset names come from the backend (SunOffsetName, pinned by a test in sun.rs).
/** Each code in the colour of the key that makes it (Anyone's for plain mirrors), as on the chip. */
const TONE = computed<Partial<Record<SunOffsetName, string>>>(() => {
  const meta = rangeTone(metaReadKey.value);
  const file = rangeTone(fileReadKey.value);
  return { PICCData: meta, UID: meta, SDMReadCtr: meta, SDMENCFileData: file, SDMMAC: file, TTStatus: 'free' };
});
function toneStyle(tone: string | null | undefined): Record<string, string> | undefined {
  if (!tone) return undefined;
  const k = /^key-([0-4])$/.exec(tone)?.[1];
  const fill = k ? `var(--key-${k})` : tone === 'free' ? 'var(--access-free)' : null;
  const ink = k ? `var(--key-${k}-ink)` : tone === 'free' ? 'var(--access-free-ink)' : null;
  return fill && ink ? { color: ink, background: `color-mix(in srgb, ${fill} 16%, transparent)` } : undefined;
}
function toneWho(tone: string | undefined): string | null {
  const k = tone ? /^key-([0-4])$/.exec(tone)?.[1] : undefined;
  return k ? `Key ${k}` : tone === 'free' ? 'Anyone' : null;
}
const ranges = computed<HexRange[]>(() =>
  (template.value?.offsets ?? []).flatMap((o) => {
    const tone = TONE.value[o.name];
    return tone ? [{ name: o.name, start: o.offset, len: o.length, tone }] : [];
  }),
);
const macInput = computed(() => template.value?.offsets.find((o) => o.name === 'SDMMACInput') ?? null);
/** File offset where the URL text (after the abbreviated URI prefix) starts. */
function textStartOf(t: SunTemplate): number {
  return t.offsets.find((o) => o.name === 'URIText')?.offset ?? 7;
}
const urlSegments = computed(() => {
  const t = template.value;
  if (!t) return [];
  const textStart = textStartOf(t);
  const prefixLen = t.urlPreview.length - (t.fileLength - textStart);
  const toUrl = (off: number) => prefixLen + (off - textStart);
  const marks = ranges.value.map((r) => ({ from: toUrl(r.start), to: toUrl(r.start + r.len), tone: r.tone, name: r.name })).sort((a, b) => a.from - b.from);
  const out: { text: string; tone: string | null; name: string | null }[] = [];
  let p = 0;
  for (const m of marks) {
    if (m.from > p) out.push({ text: t.urlPreview.slice(p, m.from), tone: null, name: null });
    out.push({ text: t.urlPreview.slice(m.from, m.to), tone: m.tone, name: m.name });
    p = m.to;
  }
  out.push({ text: t.urlPreview.slice(p), tone: null, name: null });
  return out;
});
const macInputText = computed(() => {
  const t = template.value;
  const mi = macInput.value;
  if (!t || !mi) return '';
  const textStart = textStartOf(t);
  const from = t.urlPreview.length - (t.fileLength - textStart) + (mi.offset - textStart);
  return t.urlPreview.slice(from, from + mi.length);
});

// ---- Apply to tag
const current = computed(() => app.fileSettings[2] ?? null);
const before = computed(() => (current.value ? settingsToInput(current.value) : null));
const lockForever = computed(() => !!template.value && needsLockForever(template.value.settings));
const freeChange = computed(() => !!template.value && needsFreeChange(template.value.settings));
const phraseNeeded = computed(() => (template.value && !settingsSame.value ? settingsPhrase(template.value.settings) : null));
const notWritable = computed(() => !!current.value && current.value.access.write === NEVER && current.value.access.readWrite === NEVER);
/** Keys that may write File 02 now (W, RW); [] when anyone may. */
const writeKeys = computed<number[]>(() => {
  const a = current.value?.access;
  if (!a || notWritable.value || a.write === FREE || a.readWrite === FREE) return [];
  return [...new Set([a.write, a.readWrite].filter((c) => c >= 0 && c <= 4))];
});
// The tag already has SDM: start from its settings and link (incl. {MACSTART}), so only what you change changes.
function seedFromTag() {
  const fs = current.value;
  if (seeded || !fs?.sdmEnabled || !fs.sdm) return;
  const url = tagTemplate(summary.link.dynamic ? summary.link.url : null, fs);
  if (!url) return;
  seeded = true;
  const r = defaultRecipe(fs);
  urlTemplate.value = url;
  metaReadKey.value = r.picc;
  fileReadKey.value = r.mac;
  ctrRetKey.value = r.ctrRet;
  limitOn.value = r.readCtrLimit !== null;
  if (r.readCtrLimit !== null) limit.value = r.readCtrLimit;
  access.value = { ...r.access };
  commMode.value = r.commMode;
}
watch([current, () => summary.link.url], seedFromTag, { immediate: true });

const writeKeyNo = ref(0);
const writeChoice = ref<KeyChoice | null>(null);
const changeChoice = ref<KeyChoice | null>(null);
const changeKeyNo = ref(0);
const writeKey = computed<number | null>(() => (writeKeys.value.length ? writeKeyNo.value : null));
const changeKey = computed<number | null>(() => {
  const c = current.value?.access.change;
  return c === undefined || c === FREE ? null : c;
});
/** The tag already has exactly these file settings (e.g. only the URL text changed): no ChangeFileSettings, no C key. */
const planned = useEncodedSettings(() => template.value?.settings ?? null);
const settingsSame = computed(() => !!current.value && !!planned.value.hex && tagSettingsHex(current.value) === planned.value.hex);
/** C needs its own authentication (another key than W, or W is free). */
const needChangeAuth = computed(() => !settingsSame.value && changeKey.value !== null && changeKey.value !== writeKey.value);
const keysChosen = computed(() => (writeKey.value === null || !!writeChoice.value) && (!needChangeAuth.value || !!changeChoice.value));
const applyBlocked = computed(() => {
  if (!urlTemplate.value.trim()) return 'No URL template';
  if (!template.value || buildError.value) return 'Template error';
  if (!cardReady.value) return 'No tag';
  if (!current.value) return 'File 02 settings not read';
  if (current.value.access.change === NEVER) return 'Locked forever';
  if (notWritable.value) return 'W, RW: Never';
  if (template.value.fileLength > current.value.size) return 'Too big for File 02';
  return null;
});

type StepState = 'idle' | 'running' | 'done' | 'failed';
const applyOpen = ref(false);
const phrase = ref('');
const steps = ref<{ write: StepState; settings: StepState }>({ write: 'idle', settings: 'idle' });
const stepError = ref<string | null>(null);
const running = computed(() => steps.value.write === 'running' || steps.value.settings === 'running');
// Inside a dialog over the chip: it cannot be closed (nor Escape go through) between the two steps.
const embed = useEmbed();
watch(running, (b) => embed?.setBusy(b));
const finished = computed(() => steps.value.settings === 'done');

function openApply() {
  phrase.value = '';
  steps.value = { write: 'idle', settings: 'idle' };
  stepError.value = null;
  applyOpen.value = true;
  void loadFileSettings(2, true);
}

async function apply() {
  const t = template.value;
  if (!t) return;
  stepError.value = null;
  steps.value = { write: 'running', settings: 'idle' };
  const wc = writeChoice.value;
  const cc = changeChoice.value;
  const wrote = await run(
    async () => {
      if (writeKey.value !== null && wc) await openWith(writeKey.value, wc, tagUid.value);
      await api.fileWrite(2, 0, t.ndefFileHex, null);
      return true;
    },
    { context: 'Step 1 · WriteData' },
  );
  if (!wrote) {
    steps.value.write = 'failed';
    stepError.value = 'WriteData failed · nothing changed';
    return;
  }
  if (settingsSame.value) {
    // Same settings as on the tag: they stay as they are.
    steps.value = { write: 'done', settings: 'done' };
    return;
  }
  steps.value = { write: 'done', settings: 'running' };
  const settings = JSON.parse(JSON.stringify(t.settings)) as typeof t.settings;
  let fs: Awaited<ReturnType<typeof api.fileChangeSettings>> | undefined;
  let err: AppError | null = null;
  try {
    if (needChangeAuth.value && changeKey.value !== null && cc) await openWith(changeKey.value, cc, tagUid.value);
    fs = await call(() => api.fileChangeSettings(2, settings, phraseNeeded.value ? api.ackFor(phrase.value) : []));
  } catch (e) {
    err = toAppError(e);
    toastError(err, 'Step 2 · ChangeFileSettings');
  }
  if (!fs) {
    steps.value.settings = 'failed';
    // Input, confirmation and vault errors are raised before anything is sent.
    const nothingSent = !!err && ['input', 'confirmation_required', 'vault'].includes(err.code);
    stepError.value = nothingSent
      ? 'NDEF written · ChangeFileSettings not sent · old SDM active'
      : 'NDEF written · ChangeFileSettings state unknown · re-read File 02';
    void loadFileSettings(2, true);
    return;
  }
  app.fileSettings = { ...app.fileSettings, 2: fs };
  steps.value.settings = 'done';
}

const canRun = computed(() => !running.value && !finished.value && keysChosen.value && (!phraseNeeded.value || phrase.value === phraseNeeded.value));
</script>

<template>
  <div class="space-y-4">
    <section class="card">
      <div class="card-header">
        <h2 class="card-title"><Wand :size="15" /> URL template</h2>
        <LoaderCircle v-if="building" :size="14" class="spin text-subtle" />
      </div>
      <div class="card-body space-y-4">
        <div>
          <label class="label" for="sun-tpl">Template</label>
          <input id="sun-tpl" ref="input" v-model="urlTemplate" class="input mono h-9" placeholder="https://…{PICC}…{MAC}" spellcheck="false" autocomplete="off" />
          <div class="mt-2 flex flex-wrap gap-1.5">
            <button v-for="t in TOKENS" :key="t.t" type="button" class="btn btn-sm mono" :title="t.help" @click="insertToken(t.t)">{{ t.t }}</button>
          </div>
        </div>
        <div class="grid grid-cols-2 gap-3 xl:grid-cols-4">
          <div>
            <label class="label" for="sun-meta">MetaRead · {PICC}</label>
            <AccessSelect id="sun-meta" v-model="metaReadKey" :options="KEYS" />
          </div>
          <div>
            <label class="label" for="sun-file">FileRead · {MAC}</label>
            <AccessSelect id="sun-file" v-model="fileReadKey" :options="KEYS" />
          </div>
          <div>
            <label class="label" for="sun-ctr">CtrRet · GetFileCounters</label>
            <AccessSelect id="sun-ctr" v-model="ctrRetKey" :options="[...KEYS, FREE, NEVER]" />
          </div>
          <div>
            <label class="label" for="sun-limit">Read ctr limit</label>
            <div class="flex items-center gap-2">
              <input v-model="limitOn" type="checkbox" class="checkbox" aria-label="Enable counter limit" />
              <input id="sun-limit" v-model.number="limit" type="number" min="0" max="16777215" class="input mono" :class="{ invalid: !!limitError }" :disabled="!limitOn" placeholder="0–16777215" />
            </div>
            <p v-if="limitError" class="field-error">{{ limitError }}</p>
          </div>
        </div>
        <div class="grid grid-cols-2 gap-3 xl:grid-cols-5">
          <div>
            <label class="label" for="sun-cm">File 02 comm mode</label>
            <select id="sun-cm" v-model="commMode" class="select">
              <option value="plain">Plain</option>
              <option value="mac">MAC</option>
              <option value="full">Full</option>
            </select>
          </div>
          <div>
            <label class="label" for="sun-ar">R</label>
            <AccessSelect id="sun-ar" v-model="access.read" />
          </div>
          <div>
            <label class="label" for="sun-aw">W</label>
            <AccessSelect id="sun-aw" v-model="access.write" />
          </div>
          <div>
            <label class="label" for="sun-arw">RW</label>
            <AccessSelect id="sun-arw" v-model="access.readWrite" />
          </div>
          <div>
            <label class="label" for="sun-ac">C</label>
            <AccessSelect id="sun-ac" v-model="access.change" />
          </div>
        </div>
      </div>
    </section>

    <p v-if="buildError" class="banner banner-danger"><CircleX :size="16" class="mt-0.5 shrink-0 text-danger" /> {{ buildError }}</p>

    <template v-if="template">
      <section class="card">
        <div class="card-header">
          <h2 class="card-title">Preview</h2>
          <div class="flex items-center gap-2">
            <span class="chip chip-neutral">{{ template.fileLength }} bytes</span>
            <CopyButton :value="template.urlPreview" label="Copy URL preview" />
          </div>
        </div>
        <div class="card-body space-y-4">
          <p class="rounded-lg border border-line bg-surface-2 p-3 font-mono text-[13px] break-all">
            <span v-for="(s, i) in urlSegments" :key="i" :class="s.tone ? 'rounded-sm' : ''" :style="toneStyle(s.tone)" :title="s.name ?? undefined">{{ s.text }}</span>
          </p>
          <dl v-if="macInput" class="info-dl">
            <dt>MAC input · {{ macInput.length }} B</dt>
            <dd><span v-if="macInput.length" class="mono break-all">{{ macInputText }}</span><span v-else class="text-muted">empty</span></dd>
          </dl>
          <div class="grid grid-cols-1 gap-4 2xl:grid-cols-2">
            <div class="overflow-hidden rounded-lg border border-line">
              <table class="tbl">
                <thead>
                  <tr class="bg-surface-2"><th>Part</th><th>File offset</th><th>Length</th></tr>
                </thead>
                <tbody>
                  <tr v-for="o in template.offsets" :key="o.name">
                    <td class="font-medium">
                      {{ o.name }}
                      <span v-if="toneWho(TONE[o.name])" class="vbadge ml-1.5" :style="toneStyle(TONE[o.name])">{{ toneWho(TONE[o.name]) }}</span>
                    </td>
                    <td class="mono">{{ o.offset }} <span class="text-subtle">0x{{ o.offset.toString(16).toUpperCase() }}</span></td>
                    <td class="mono">{{ o.length }}</td>
                  </tr>
                </tbody>
              </table>
            </div>
            <HexViewer :hex="template.ndefFileHex" :ranges="ranges" max-height="14rem" />
          </div>
        </div>
      </section>

      <section class="card">
        <div class="card-header">
          <h2 class="card-title">ChangeFileSettings · File 02</h2>
          <span v-if="!current" class="text-xs text-subtle">current not read</span>
        </div>
        <div class="card-body space-y-4">
          <SettingsDiff :file-no="2" :before="before" :after="template.settings" only-changed />
          <div class="flex items-center justify-end gap-3">
            <span v-if="applyBlocked" class="text-xs text-subtle">{{ applyBlocked }}</span>
            <button class="btn" :class="phraseNeeded ? 'btn-danger' : 'btn-primary'" :disabled="!!applyBlocked" @click="openApply">
              <Send :size="14" /> Apply to tag…
            </button>
          </div>
        </div>
      </section>
    </template>

    <Modal :open="applyOpen" title="Apply SUN template to file 02" :tone="phraseNeeded ? 'danger' : 'default'" size="lg" :persistent="running" @close="applyOpen = false">
      <div v-if="template" class="space-y-4">
        <ol class="space-y-3">
          <li class="rounded-lg border border-line p-3">
            <div class="flex items-center gap-2 font-medium">
              <span class="flex size-6 items-center justify-center rounded-full bg-surface-3 text-xs">1</span>
              WriteData · File 02 · offset 0 · {{ template.fileLength }} B
              <span class="flex-1" />
              <LoaderCircle v-if="steps.write === 'running'" :size="15" class="spin text-accent" />
              <Check v-else-if="steps.write === 'done'" :size="15" class="text-ok" />
              <CircleX v-else-if="steps.write === 'failed'" :size="15" class="text-danger" />
            </div>
            <p class="mt-1 ml-8 font-mono text-[12px] break-all text-muted">{{ template.urlPreview }}</p>
          </li>
          <li class="rounded-lg border border-line p-3">
            <div class="flex items-center gap-2 font-medium">
              <span class="flex size-6 items-center justify-center rounded-full bg-surface-3 text-xs">2</span>
              ChangeFileSettings · File 02<span v-if="settingsSame" class="text-muted"> · unchanged, not sent</span>
              <span class="flex-1" />
              <LoaderCircle v-if="steps.settings === 'running'" :size="15" class="spin text-accent" />
              <Check v-else-if="steps.settings === 'done'" :size="15" class="text-ok" />
              <CircleX v-else-if="steps.settings === 'failed'" :size="15" class="text-danger" />
            </div>
            <div v-if="!settingsSame" class="mt-2 ml-8"><SettingsDiff :file-no="2" :before="before" :after="template.settings" only-changed /></div>
          </li>
        </ol>
        <div class="space-y-2">
          <KeyNeed v-if="writeKeys.length" v-model="writeChoice" v-model:key-no="writeKeyNo" name="sun-w" :role="changeKey === writeKey ? 'W · C' : 'W'" :keys="writeKeys" :tag-uid="tagUid" />
          <KeyNeed v-if="needChangeAuth && changeKey !== null" v-model="changeChoice" v-model:key-no="changeKeyNo" name="sun-c" role="C" :keys="[changeKey]" :tag-uid="tagUid" />
        </div>
        <p class="text-muted">read ctr {{ settingsSame ? 'unchanged' : app.fileSettings[2]?.sdmEnabled ? 'may → 0' : '→ 0' }}</p>
        <div v-if="phraseNeeded" class="space-y-3">
          <p class="flex items-center gap-2 font-semibold text-danger">
            <TriangleAlert :size="16" class="shrink-0" />
            {{ lockForever ? 'Irreversible · C: Never' : freeChange ? 'C: Anyone' : '' }}
          </p>
          <div>
            <label class="label" for="sun-phrase">Type <span class="mono font-semibold text-danger">{{ phraseNeeded }}</span></label>
            <input id="sun-phrase" v-model="phrase" class="input mono" autocomplete="off" spellcheck="false" :disabled="running || finished" />
          </div>
        </div>
        <p v-if="stepError" class="banner banner-danger">{{ stepError }}</p>
        <p v-if="finished" class="banner banner-ok"><Check :size="16" class="mt-0.5 shrink-0 text-ok" /> Applied · Verifier</p>
      </div>
      <template #footer>
        <button class="btn" :disabled="running" @click="applyOpen = false">{{ finished ? 'Close' : 'Cancel' }}</button>
        <button v-if="!finished" class="btn" :class="phraseNeeded ? 'btn-danger' : 'btn-primary'" :disabled="!canRun" @click="apply">
          <LoaderCircle v-if="running" :size="14" class="spin" />
          {{ steps.write === 'failed' || steps.settings === 'failed' ? 'Retry' : 'Write and apply' }}
        </button>
      </template>
    </Modal>
  </div>
</template>
