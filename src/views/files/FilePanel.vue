<script setup lang="ts">
// Everything about one file: decoded settings, SDM counter, hex viewer, data
// writer, NDEF editor (file 02) and the ChangeFileSettings editor with a live
// byte preview and diff.
import { computed, onActivated, onMounted, ref, watch } from 'vue';
import { Eye, FilePen, LoaderCircle, PencilLine, RefreshCw, RotateCcw, Settings2 } from '@lucide/vue';
import * as api from '../../lib/api';
import { CONFIRM } from '../../lib/api';
import type { CommMode, FileData, FileSettingsInput } from '../../lib/types';
import { app, loadFileSettings, run } from '../../state/app';
import {
  FREE, NEVER, accessLabel, commModeLabel, encodeChangeFileSettings, needsFreeChange, needsLockForever, sdmRanges, settingsPhrase, settingsToInput,
  type HexRange,
} from '../../lib/fileSettings';
import { bytesToHex, hexLength, isHex, normalizeHex, utf8Bytes } from '../../lib/hex';
import FileSettingsGrid from '../../components/FileSettingsGrid.vue';
import FileSettingsEditor from '../../components/FileSettingsEditor.vue';
import HexViewer from '../../components/HexViewer.vue';
import SettingsDiff from '../../components/SettingsDiff.vue';
import ConfirmDialog from '../../components/ConfirmDialog.vue';
import SessionGate from '../../components/SessionGate.vue';
import NdefEditor from './NdefEditor.vue';
import { useEmbed } from '../../chip/embed';

const props = defineProps<{ fileNo: number }>();

const settings = computed(() => app.fileSettings[props.fileNo] ?? null);
const loading = ref(false);

async function reload() {
  loading.value = true;
  try {
    await loadFileSettings(props.fileNo);
  } finally {
    loading.value = false;
  }
}
onMounted(() => {
  if (!settings.value) void reload();
});
onActivated(() => {
  if (!settings.value && !loading.value) void reload();
});

// ---- SDM counter
const counter = ref<number | null>(null);
async function readCounter() {
  const c = await run(() => api.fileGetCounters(props.fileNo), { context: 'GetFileCounters' });
  if (c !== undefined) counter.value = c;
}

// ---- Read
type ModeChoice = 'auto' | CommMode;
const readOffset = ref(0);
const readLength = ref(0);
const readMode = ref<ModeChoice>('auto');
const reading = ref(false);
const data = ref<FileData | null>(null);
const readError = computed<string | null>(() => {
  const o = readOffset.value as unknown;
  const l = readLength.value as unknown;
  if (typeof o !== 'number' || !Number.isInteger(o) || o < 0) return 'The offset must be a whole number, 0 or more.';
  if (typeof l !== 'number' || !Number.isInteger(l) || l < 0) return 'The length must be a whole number, 0 or more (0 = to the end).';
  const size = settings.value?.size;
  if (size !== undefined && o >= size) return `The offset must be below the file size (${size} bytes).`;
  if (size !== undefined && o + l > size) return `Offset ${o} + ${l} bytes exceeds the file size (${size} bytes).`;
  return null;
});
async function readData() {
  if (readError.value) return;
  reading.value = true;
  try {
    const d = await run(
      () => api.fileRead(props.fileNo, readOffset.value, readLength.value, readMode.value === 'auto' ? null : readMode.value),
      { context: `Read file ${props.fileNo}` },
    );
    if (d) data.value = d;
  } finally {
    reading.value = false;
  }
}
const readRanges = computed<HexRange[]>(() => {
  const s = settings.value;
  if (!data.value || !s?.sdmEnabled) return [];
  return sdmRanges(s.sdm);
});
const readNeedsKey = computed(() => {
  const a = settings.value?.access;
  if (!a) return null;
  if (a.read === FREE || a.readWrite === FREE) return null;
  return a.read !== NEVER ? a.read : a.readWrite !== NEVER ? a.readWrite : null;
});

// ---- Write
const writeOffset = ref(0);
const writeFormat = ref<'hex' | 'text'>('hex');
const writeInput = ref('');
const writeMode = ref<ModeChoice>('auto');
const writeConfirm = ref(false);
const writing = ref(false);
const writeHex = computed<string | null>(() => {
  if (writeFormat.value === 'text') return writeInput.value ? bytesToHex(utf8Bytes(writeInput.value)) : '';
  return isHex(writeInput.value) ? normalizeHex(writeInput.value) : null;
});
const writeError = computed(() => {
  if (writeHex.value === null) return 'Invalid hex: use pairs of 0-9 / A-F.';
  if (typeof writeOffset.value !== 'number' || !Number.isInteger(writeOffset.value)) return 'The offset must be a whole number.';
  const n = hexLength(writeHex.value);
  const size = settings.value?.size ?? 0;
  if (n && writeOffset.value + n > size) return `Offset ${writeOffset.value} + ${n} bytes exceeds the file size (${size}).`;
  if (writeOffset.value < 0) return 'The offset must not be negative.';
  return null;
});
const writeNeedsKey = computed(() => {
  const a = settings.value?.access;
  if (!a) return null;
  if (a.write === FREE || a.readWrite === FREE) return null;
  return a.write !== NEVER ? a.write : a.readWrite !== NEVER ? a.readWrite : null;
});
const writeImpossible = computed(() => settings.value && settings.value.access.write === NEVER && settings.value.access.readWrite === NEVER);
async function confirmWrite() {
  const hex = writeHex.value;
  if (!hex) return;
  writing.value = true;
  try {
    const mode = writeMode.value === 'auto' ? null : writeMode.value;
    const ok = await run(
      async () => {
        await api.fileWrite(props.fileNo, writeOffset.value, hex, mode);
        return true;
      },
      { context: `Write file ${props.fileNo}`, success: `Wrote ${hexLength(hex)} bytes to file ${props.fileNo}` },
    );
    if (ok) writeConfirm.value = false;
  } finally {
    writing.value = false;
  }
}

// ---- ChangeFileSettings
const draft = ref<FileSettingsInput | null>(null);
function resetDraft() {
  draft.value = settings.value ? settingsToInput(settings.value) : null;
}
watch(settings, (s, old) => {
  if (s && (!draft.value || !old)) resetDraft();
}, { immediate: true });
const before = computed(() => (settings.value ? settingsToInput(settings.value) : null));
const encoded = computed(() => (draft.value ? encodeChangeFileSettings(draft.value) : null));
const hasChanges = computed(() => !!encoded.value && !!before.value && encoded.value.hex !== encodeChangeFileSettings(before.value).hex);
const lockForever = computed(() => !!draft.value && needsLockForever(draft.value));
const freeChange = computed(() => !!draft.value && needsFreeChange(draft.value));
const phraseNeeded = computed(() => (draft.value ? settingsPhrase(draft.value) : null));
const changeKey = computed(() => settings.value?.access.change ?? 0);
const applyOpen = ref(false);
const applying = ref(false);
// Inside a dialog over the chip: it cannot be closed (nor Escape go through) while a write or a settings change runs.
const embed = useEmbed();
watch(
  () => writing.value || applying.value,
  (b) => embed?.setBusy(b),
);
async function applySettings(phrase: string | null) {
  if (!draft.value) return;
  applying.value = true;
  try {
    const input = JSON.parse(JSON.stringify(draft.value)) as FileSettingsInput;
    const fs = await run(() => api.fileChangeSettings(props.fileNo, input, phraseNeeded.value ? phrase : null), {
      context: 'ChangeFileSettings',
      success: `File ${props.fileNo} settings changed`,
    });
    if (fs) {
      app.fileSettings = { ...app.fileSettings, [props.fileNo]: fs };
      resetDraft();
      applyOpen.value = false;
    } else {
      // The tag may hold the new settings even when the call failed (e.g. the
      // read-back after an accepted change): re-read instead of trusting the cache.
      await loadFileSettings(props.fileNo, true);
    }
  } finally {
    applying.value = false;
  }
}
</script>

<template>
  <div class="space-y-4">
    <!-- Settings -->
    <section class="card">
      <div class="card-header">
        <h2 class="card-title"><Settings2 :size="15" /> File settings</h2>
        <div class="flex items-center gap-2">
          <template v-if="settings?.sdmEnabled">
            <span v-if="counter !== null" class="chip chip-violet">SDMReadCtr {{ counter }}</span>
            <button class="btn btn-sm" @click="readCounter">Read SDM counter</button>
          </template>
          <button class="btn btn-sm" :disabled="loading" @click="reload">
            <RefreshCw :size="13" :class="loading ? 'spin' : ''" /> Reload
          </button>
        </div>
      </div>
      <div class="card-body">
        <FileSettingsGrid v-if="settings" :settings="settings" />
        <p v-else-if="loading" class="flex items-center gap-2 text-muted"><LoaderCircle :size="14" class="spin" /> Reading settings…</p>
        <p v-else class="text-muted">Settings not loaded.</p>
      </div>
    </section>

    <div class="grid grid-cols-1 gap-4 2xl:grid-cols-2">
      <!-- Read -->
      <section class="card">
        <div class="card-header">
          <h2 class="card-title"><Eye :size="15" /> Read data</h2>
          <span v-if="data" class="chip chip-neutral">{{ commModeLabel(data.commModeUsed) }}</span>
        </div>
        <div class="card-body space-y-3">
          <form class="grid grid-cols-[1fr_1fr_1.3fr_auto] items-end gap-3" @submit.prevent="readData">
            <div>
              <label class="label" :for="`ro-${fileNo}`">Offset</label>
              <input :id="`ro-${fileNo}`" v-model.number="readOffset" type="number" min="0" class="input mono" />
            </div>
            <div>
              <label class="label" :for="`rl-${fileNo}`">Length (0 = all)</label>
              <input :id="`rl-${fileNo}`" v-model.number="readLength" type="number" min="0" class="input mono" />
            </div>
            <div>
              <label class="label" :for="`rm-${fileNo}`">Comm mode</label>
              <select :id="`rm-${fileNo}`" v-model="readMode" class="select">
                <option value="auto">From file settings</option>
                <option value="plain">Plain</option>
                <option value="mac">MAC</option>
                <option value="full">Full</option>
              </select>
            </div>
            <button type="submit" class="btn btn-primary" :disabled="reading || !!readError">
              <LoaderCircle v-if="reading" :size="14" class="spin" /> Read
            </button>
          </form>
          <p v-if="readError" class="field-error">{{ readError }}</p>
          <SessionGate v-if="readNeedsKey !== null" :key-no="readNeedsKey" what="Reading this file" />
          <template v-if="fileNo === 2 && settings?.sdmEnabled">
            <p v-if="app.session" class="banner banner-warn py-2 text-xs">
              A session is active: the tag does not apply SDM mirroring inside a session, so this read returns the static template (zero
              placeholders, no counter increment). End the session, or use Read NDEF on the Overview, to see mirrored data.
            </p>
            <p v-else class="help mt-0">Reading from offset 0 triggers SDM mirroring and increments the read counter.</p>
          </template>
          <HexViewer v-if="data" :hex="data.data" :base-offset="data.offset" :ranges="readRanges" />
        </div>
      </section>

      <!-- Write -->
      <section class="card">
        <div class="card-header">
          <h2 class="card-title"><PencilLine :size="15" /> Write data</h2>
          <div class="seg" role="group" aria-label="Input format">
            <button :aria-pressed="writeFormat === 'hex'" @click="writeFormat = 'hex'">Hex</button>
            <button :aria-pressed="writeFormat === 'text'" @click="writeFormat = 'text'">Text (UTF-8)</button>
          </div>
        </div>
        <div class="card-body space-y-3">
          <div class="grid grid-cols-2 gap-3">
            <div>
              <label class="label" :for="`wo-${fileNo}`">Offset</label>
              <input :id="`wo-${fileNo}`" v-model.number="writeOffset" type="number" min="0" class="input mono" />
            </div>
            <div>
              <label class="label" :for="`wm-${fileNo}`">Comm mode</label>
              <select :id="`wm-${fileNo}`" v-model="writeMode" class="select">
                <option value="auto">From file settings</option>
                <option value="plain">Plain</option>
                <option value="mac">MAC</option>
                <option value="full">Full</option>
              </select>
            </div>
          </div>
          <div>
            <label class="label" :for="`wd-${fileNo}`">Data</label>
            <textarea
              :id="`wd-${fileNo}`"
              v-model="writeInput"
              rows="3"
              class="textarea"
              :class="[writeFormat === 'hex' ? 'mono' : '', { invalid: !!writeInput && !!writeError }]"
              :placeholder="writeFormat === 'hex' ? '00 11 22 33 …' : 'Text to write'"
              spellcheck="false"
            />
            <p v-if="writeInput && writeError" class="field-error">{{ writeError }}</p>
          </div>
          <p v-if="writeImpossible" class="banner banner-danger py-2 text-xs">Write and Read&amp;Write are Never: this file cannot be written.</p>
          <SessionGate v-else-if="writeNeedsKey !== null" :key-no="writeNeedsKey" what="Writing this file" />
          <div v-if="writeHex && !writeError">
            <p class="section-label mb-1.5">Preview · {{ hexLength(writeHex) }} bytes at offset {{ writeOffset }}</p>
            <HexViewer :hex="writeHex" :base-offset="writeOffset" max-height="10rem" />
          </div>
          <div class="flex justify-end">
            <button class="btn btn-primary" :disabled="!writeHex || !!writeError || !!writeImpossible" @click="writeConfirm = true">
              <FilePen :size="14" /> Write…
            </button>
          </div>
        </div>
      </section>
    </div>

    <NdefEditor v-if="fileNo === 2" :settings="settings" />

    <!-- ChangeFileSettings -->
    <section v-if="settings && draft" class="card">
      <div class="card-header">
        <h2 class="card-title"><Settings2 :size="15" /> Change file settings</h2>
        <div class="flex items-center gap-2">
          <span v-if="hasChanges" class="chip chip-warn">Unsaved changes</span>
          <button class="btn btn-sm" :disabled="!hasChanges" @click="resetDraft"><RotateCcw :size="13" /> Reset</button>
        </div>
      </div>
      <div class="card-body space-y-4">
        <p v-if="settings.access.change === NEVER" class="banner banner-danger">These settings are locked forever (Change = Never). The tag will reject any change.</p>
        <template v-else>
          <SessionGate v-if="changeKey !== FREE" :key-no="changeKey" what="ChangeFileSettings" />
          <p v-else class="help mt-0">Change access is Free: ChangeFileSettings is sent in plain without a session.</p>
          <div class="grid grid-cols-1 gap-5 2xl:grid-cols-2">
            <FileSettingsEditor v-model="draft" :file-no="fileNo" :file-size="settings.size" />
            <div>
              <p class="section-label mb-2">Live preview and diff</p>
              <SettingsDiff :file-no="fileNo" :before="before" :after="draft" />
            </div>
          </div>
          <div class="flex items-center justify-end gap-3">
            <span v-if="lockForever" class="text-xs text-danger">Change = Never: requires typing {{ CONFIRM.lockForever }}</span>
            <span v-else-if="freeChange" class="text-xs text-danger">Change = Free: requires typing {{ CONFIRM.freeChange }}</span>
            <button
              class="btn"
              :class="phraseNeeded ? 'btn-danger' : 'btn-primary'"
              :disabled="!hasChanges || !!encoded?.errors.length"
              @click="applyOpen = true"
            >
              Apply settings…
            </button>
          </div>
        </template>
      </div>
    </section>

    <ConfirmDialog
      :open="writeConfirm"
      :title="`Write ${writeHex ? hexLength(writeHex) : 0} bytes to file ${fileNo}`"
      confirm-label="Write"
      :busy="writing"
      @close="writeConfirm = false"
      @confirm="confirmWrite"
    >
      <p>This overwrites bytes <span class="mono">{{ writeOffset }}</span> to <span class="mono">{{ writeOffset + (writeHex ? hexLength(writeHex) : 0) - 1 }}</span> of file {{ fileNo }}. The previous content of that range is not kept.</p>
      <div v-if="writeHex" class="mt-3"><HexViewer :hex="writeHex" :base-offset="writeOffset" max-height="8rem" /></div>
    </ConfirmDialog>

    <ConfirmDialog
      v-if="draft"
      :open="applyOpen"
      :title="`Change settings of file ${fileNo}`"
      :confirm-label="lockForever ? 'Lock forever' : freeChange ? 'Open Change access' : 'Apply'"
      :phrase="phraseNeeded"
      :irreversible="lockForever"
      :busy="applying"
      size="lg"
      @close="applyOpen = false"
      @confirm="applySettings"
    >
      <p class="mb-3">The following fields of file {{ fileNo }} will change:</p>
      <SettingsDiff :file-no="fileNo" :before="before" :after="draft" only-changed />
      <p v-if="lockForever" class="mt-3 font-medium text-danger">
        Change access becomes Never: after this, nobody (not even with {{ accessLabel(changeKey).toLowerCase() }}) can ever change the settings of file {{ fileNo }} again.
      </p>
      <p v-else-if="freeChange" class="mt-3 font-medium text-danger">
        Change access becomes Free: anyone with a phone can then send ChangeFileSettings without a key, alter or disable SDM, or set Change to
        Never and lock the settings of file {{ fileNo }} forever.
      </p>
      <p v-if="draft.sdmEnabled && fileNo === 2" class="mt-3 text-muted">Enabling or re-enabling SDM resets SDMReadCtr to 0.</p>
    </ConfirmDialog>
  </div>
</template>
