<script setup lang="ts">
// SUN template builder: URL template with token buttons, key selectors, live
// URL/offset/file preview, the resulting ChangeFileSettings, and the
// "Apply to tag" flow (write the NDEF file, then ChangeFileSettings).
import { computed, onMounted, ref, watch } from 'vue';
import { Check, CircleX, LoaderCircle, Send, TriangleAlert, Wand } from '@lucide/vue';
import * as api from '../../lib/api';
import type { AccessCond, AccessRights, AppError, CommMode, SunOffsetName, SunTemplate, SunTemplateInput } from '../../lib/types';
import { FREE, NEVER, accessLabel, needsFreeChange, needsLockForever, settingsPhrase, settingsToInput, type HexRange } from '../../lib/fileSettings';
import { toAppError } from '../../lib/errors';
import { app, call, cardReady, loadFileSettings, run } from '../../state/app';
import { toastError } from '../../state/toasts';
import AccessSelect from '../../components/AccessSelect.vue';
import HexViewer from '../../components/HexViewer.vue';
import SettingsDiff from '../../components/SettingsDiff.vue';
import Modal from '../../components/Modal.vue';
import SessionGate from '../../components/SessionGate.vue';
import CopyButton from '../../components/CopyButton.vue';
import { builderSeed, lastTemplate } from './shared';
import { useEmbed } from '../../chip/embed';

const KEYS: AccessCond[] = [0, 1, 2, 3, 4];

const urlTemplate = ref('https://verify.example.com/t?p={PICC}&m={MAC}');
const metaReadKey = ref<AccessCond>(1);
const fileReadKey = ref<AccessCond>(2);
const ctrRetKey = ref<AccessCond>(1);
const limitOn = ref(false);
const limit = ref(100000);
const limitError = computed(() => {
  if (!limitOn.value) return null;
  const v = limit.value as unknown;
  return typeof v === 'number' && Number.isInteger(v) && v >= 0 && v <= 0xffffff ? null : 'The counter limit must be a whole number from 0 to 16777215.';
});
const access = ref<AccessRights>({ read: FREE, write: 0, readWrite: 0, change: 0 });
const commMode = ref<CommMode>('plain');

const TOKENS = [
  { t: '{PICC}', help: 'Encrypted PICCData (UID + counter), 32 hex. Needs a MetaRead key.' },
  { t: '{UID}', help: 'Plain UID, 14 hex. MetaRead = Free.' },
  { t: '{CTR}', help: 'Plain read counter, 6 hex. MetaRead = Free.' },
  { t: '{MAC}', help: 'SDMMAC, 16 hex. Needs a FileRead key.' },
  { t: '{MACSTART}', help: 'Zero-width marker: where the MAC input starts (default: right after the abbreviated URI prefix, e.g. "https://" or "https://www.").' },
  { t: '{ENC:32}', help: 'Encrypted file data, n hex (multiple of 32). Needs {MAC}.' },
];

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
  readCtrLimit: limitOn.value && !limitError.value ? limit.value : null,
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
const TONE: Partial<Record<SunOffsetName, string>> = { PICCData: 'sky', UID: 'sky', SDMReadCtr: 'violet', SDMENCFileData: 'amber', SDMMAC: 'emerald' };
const TONE_CLASS: Record<string, string> = {
  sky: 'bg-info-soft text-info',
  violet: 'bg-violet-soft text-violet',
  amber: 'bg-warn-soft text-warn',
  emerald: 'bg-ok-soft text-ok',
};
const SWATCH: Record<string, string> = { sky: 'bg-info', violet: 'bg-violet', amber: 'bg-warn', emerald: 'bg-ok' };
const ranges = computed<HexRange[]>(() =>
  (template.value?.offsets ?? []).flatMap((o) => {
    const tone = TONE[o.name];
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
const phraseNeeded = computed(() => (template.value ? settingsPhrase(template.value.settings) : null));
const notWritable = computed(() => !!current.value && current.value.access.write === NEVER && current.value.access.readWrite === NEVER);
const writeKey = computed<number | null>(() => {
  const a = current.value?.access;
  if (!a || notWritable.value || a.write === FREE || a.readWrite === FREE) return null;
  return a.write !== NEVER ? a.write : a.readWrite;
});
const changeKey = computed<number | null>(() => {
  const c = current.value?.access.change;
  return c === undefined || c === FREE ? null : c;
});
const keyConflict = computed(() => writeKey.value !== null && changeKey.value !== null && writeKey.value !== changeKey.value);
const applyBlocked = computed(() => {
  if (!template.value || buildError.value) return 'Fix the template first.';
  if (!cardReady.value) return 'No tag on the reader.';
  if (!current.value) return 'Read the current settings of file 02 first.';
  if (current.value.access.change === NEVER) return 'File 02 settings are locked forever.';
  if (notWritable.value) return 'File 02 is not writable: Write and Read & Write are Never.';
  if (template.value.fileLength > current.value.size) return 'The NDEF file does not fit in file 02.';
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
  const wrote = await run(
    async () => {
      await api.fileWrite(2, 0, t.ndefFileHex, null);
      return true;
    },
    { context: 'Step 1 · WriteData' },
  );
  if (!wrote) {
    steps.value.write = 'failed';
    stepError.value = 'Writing the NDEF file failed. Nothing else was changed.';
    return;
  }
  steps.value = { write: 'done', settings: 'running' };
  const settings = JSON.parse(JSON.stringify(t.settings)) as typeof t.settings;
  let fs: Awaited<ReturnType<typeof api.fileChangeSettings>> | undefined;
  let err: AppError | null = null;
  try {
    fs = await call(() => api.fileChangeSettings(2, settings, phraseNeeded.value ? phrase.value : null));
  } catch (e) {
    err = toAppError(e);
    toastError(err, 'Step 2 · ChangeFileSettings');
  }
  if (!fs) {
    steps.value.settings = 'failed';
    // Input, confirmation and vault errors are raised before anything is sent.
    const nothingSent = !!err && ['input', 'confirmation_required', 'vault'].includes(err.code);
    stepError.value = nothingSent
      ? 'The NDEF file was written but ChangeFileSettings was not sent: the old SDM settings are still active and may not match the new URL.'
      : 'The NDEF file was written but the state of ChangeFileSettings is unknown: the tag may hold the old or the new SDM settings. Re-read the settings of file 02 before retrying.';
    void loadFileSettings(2, true);
    return;
  }
  app.fileSettings = { ...app.fileSettings, 2: fs };
  steps.value.settings = 'done';
}

const canRun = computed(() => !running.value && !finished.value && (!phraseNeeded.value || phrase.value === phraseNeeded.value));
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
          <input id="sun-tpl" ref="input" v-model="urlTemplate" class="input mono h-9" spellcheck="false" autocomplete="off" />
          <div class="mt-2 flex flex-wrap gap-1.5">
            <button v-for="t in TOKENS" :key="t.t" type="button" class="btn btn-sm mono" :title="t.help" @click="insertToken(t.t)">{{ t.t }}</button>
          </div>
        </div>
        <div class="grid grid-cols-2 gap-3 xl:grid-cols-4">
          <div>
            <label class="label" for="sun-meta">MetaRead key ({PICC})</label>
            <AccessSelect id="sun-meta" v-model="metaReadKey" :options="KEYS" />
          </div>
          <div>
            <label class="label" for="sun-file">FileRead key ({MAC})</label>
            <AccessSelect id="sun-file" v-model="fileReadKey" :options="KEYS" />
          </div>
          <div>
            <label class="label" for="sun-ctr">CtrRet (GetFileCounters)</label>
            <AccessSelect id="sun-ctr" v-model="ctrRetKey" :options="[...KEYS, FREE, NEVER]" />
          </div>
          <div>
            <label class="label" for="sun-limit">Read counter limit</label>
            <div class="flex items-center gap-2">
              <input v-model="limitOn" type="checkbox" class="checkbox" aria-label="Enable counter limit" />
              <input id="sun-limit" v-model.number="limit" type="number" min="0" max="16777215" class="input mono" :class="{ invalid: !!limitError }" :disabled="!limitOn" />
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
            <label class="label" for="sun-ar">Read</label>
            <AccessSelect id="sun-ar" v-model="access.read" />
          </div>
          <div>
            <label class="label" for="sun-aw">Write</label>
            <AccessSelect id="sun-aw" v-model="access.write" />
          </div>
          <div>
            <label class="label" for="sun-arw">Read & Write</label>
            <AccessSelect id="sun-arw" v-model="access.readWrite" />
          </div>
          <div>
            <label class="label" for="sun-ac">Change</label>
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
            <span v-for="(s, i) in urlSegments" :key="i" :class="s.tone ? `${TONE_CLASS[s.tone]} rounded-sm` : ''" :title="s.name ?? undefined">{{ s.text }}</span>
          </p>
          <p v-if="macInput" class="text-xs text-muted">
            MAC input ({{ macInput.length }} bytes):
            <span v-if="macInput.length" class="mono text-fg">{{ macInputText }}</span>
            <span v-else>empty, the MAC authenticates only UID and counter through the session key.</span>
          </p>
          <ul v-if="template.warnings.length" class="space-y-1.5">
            <li v-for="w in template.warnings" :key="w" class="flex items-start gap-2 text-warn">
              <TriangleAlert :size="14" class="mt-0.5 shrink-0" /> <span>{{ w }}</span>
            </li>
          </ul>
          <div class="grid grid-cols-1 gap-4 2xl:grid-cols-2">
            <div class="overflow-hidden rounded-lg border border-line">
              <table class="tbl">
                <thead>
                  <tr class="bg-surface-2"><th>Part</th><th>File offset</th><th>Length</th></tr>
                </thead>
                <tbody>
                  <tr v-for="o in template.offsets" :key="o.name">
                    <td class="font-medium">
                      <span v-if="TONE[o.name]" class="mr-1.5 inline-block size-2.5 rounded-sm" :class="SWATCH[TONE[o.name] ?? '']" />{{ o.name }}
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
          <h2 class="card-title">Resulting ChangeFileSettings for file 02</h2>
          <span v-if="!current" class="text-xs text-subtle">Current settings not loaded: showing the new settings only.</span>
        </div>
        <div class="card-body space-y-4">
          <SettingsDiff :file-no="2" :before="before" :after="template.settings" />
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
        <p>Two commands are sent, in this order. If step 1 fails, step 2 is not sent.</p>
        <ol class="space-y-3">
          <li class="rounded-lg border border-line p-3">
            <div class="flex items-center gap-2 font-medium">
              <span class="flex size-6 items-center justify-center rounded-full bg-surface-3 text-xs">1</span>
              WriteData · file 02, offset 0, {{ template.fileLength }} bytes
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
              ChangeFileSettings · file 02
              <span class="flex-1" />
              <LoaderCircle v-if="steps.settings === 'running'" :size="15" class="spin text-accent" />
              <Check v-else-if="steps.settings === 'done'" :size="15" class="text-ok" />
              <CircleX v-else-if="steps.settings === 'failed'" :size="15" class="text-danger" />
            </div>
            <div class="mt-2 ml-8"><SettingsDiff :file-no="2" :before="before" :after="template.settings" only-changed /></div>
          </li>
        </ol>
        <div class="space-y-2">
          <SessionGate v-if="writeKey !== null" :key-no="writeKey" what="Step 1 (WriteData)" />
          <SessionGate v-if="changeKey !== null" :key-no="changeKey" what="Step 2 (ChangeFileSettings)" />
          <p v-if="keyConflict" class="banner banner-warn text-xs">
            Write needs key {{ writeKey }} and Change needs key {{ changeKey }}: one session cannot satisfy both. Run the steps separately from the Files view.
          </p>
        </div>
        <p class="text-muted">The SDM read counter restarts from 0 when SDM is (re)enabled.</p>
        <div v-if="phraseNeeded" class="space-y-3">
          <div class="banner banner-danger">
            <TriangleAlert :size="16" class="mt-0.5 shrink-0 text-danger" />
            <div v-if="lockForever">
              <p class="font-semibold text-danger">This cannot be undone.</p>
              <p class="text-muted">Change access becomes {{ accessLabel(NEVER) }}: the settings of file 02 can never be changed again.</p>
            </div>
            <div v-else-if="freeChange">
              <p class="font-semibold text-danger">Anyone will be able to change these settings.</p>
              <p class="text-muted">
                Change access becomes {{ accessLabel(FREE) }}: anyone with a phone can send ChangeFileSettings without a key, disable SDM, or set
                Change to Never and lock file 02 forever.
              </p>
            </div>
          </div>
          <div>
            <label class="label" for="sun-phrase">Type <span class="mono font-semibold text-danger">{{ phraseNeeded }}</span> to confirm</label>
            <input id="sun-phrase" v-model="phrase" class="input mono" autocomplete="off" spellcheck="false" :disabled="running || finished" />
          </div>
        </div>
        <p v-if="stepError" class="banner banner-danger">{{ stepError }}</p>
        <p v-if="finished" class="banner banner-ok"><Check :size="16" class="mt-0.5 shrink-0 text-ok" /> Template applied. Tap the tag with a phone, or use the Verifier tab: its "Read from tag" ends the session so the tag mirrors fresh data.</p>
      </div>
      <template #footer>
        <button class="btn" :disabled="running" @click="applyOpen = false">{{ finished ? 'Close' : 'Cancel' }}</button>
        <button v-if="!finished" class="btn" :class="phraseNeeded ? 'btn-danger' : 'btn-primary'" :disabled="!canRun || keyConflict" @click="apply">
          <LoaderCircle v-if="running" :size="14" class="spin" />
          {{ steps.write === 'failed' || steps.settings === 'failed' ? 'Retry' : 'Write and apply' }}
        </button>
      </template>
    </Modal>
  </div>
</template>
