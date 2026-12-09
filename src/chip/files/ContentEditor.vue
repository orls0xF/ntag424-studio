<script setup lang="ts">
// Edits the content of a file, in the ACTIONS zone of the file inspector: text (UTF-8) or hex,
// prefilled with what is there now when it can be read, an optional start
// position, and "clear the rest" so no old bytes are left behind. A preview
// shows the bytes to send; a confirmation comes before the write. The write
// runs inside holdTag(), and the chip is read again afterwards on its own.
//
// Props
//   fileNo:        1 | 2 | 3
//   initialMode?:  'text' | 'hex'   (default: text for file 3, hex otherwise)
// Events
//   done     the content was written
//   cancel   the user closed the editor
import { computed, ref, useId, watch } from 'vue';
import { Binary, FilePen, LoaderCircle, TriangleAlert, Type, X } from '@lucide/vue';
import * as api from '../../lib/api';
import { bytesToHex, hexToBytes, isHex, spacedHex, utf8Bytes } from '../../lib/hex';
import { plainError } from '../../lib/plainErrors';
import { call } from '../../state/app';
import { toast } from '../../state/toasts';
import ConfirmDialog from '../../components/ConfirmDialog.vue';
import HexViewer from '../../components/HexViewer.vue';
import { canDo, fileViews, holdTag, summary, type FileNo } from '../chipState';
import { fileName } from '../panel/names';
import { parseNdef } from '../../lib/ndef';

const props = withDefaults(defineProps<{ fileNo: FileNo; initialMode?: 'text' | 'hex' }>(), { initialMode: undefined });
const emit = defineEmits<{ done: []; cancel: [] }>();
const uid = useId();

const view = computed(() => fileViews.value[props.fileNo]);
const size = computed(() => view.value.size ?? 0);

/** What is in the file now (bytes in use), when it was read. */
function currentBytes(): Uint8Array | null {
  const data = view.value.contentState === 'open' ? view.value.snapshot.data : null;
  if (!data) return null;
  const all = hexToBytes(data);
  return all.slice(0, view.value.content?.used ?? all.length);
}

const mode = ref<'text' | 'hex'>(props.initialMode ?? (props.fileNo === 3 ? 'text' : 'hex'));
function prefill(m: 'text' | 'hex'): string {
  const b = currentBytes();
  if (!b || !b.length) return '';
  return m === 'hex' ? spacedHex(bytesToHex(b)) : new TextDecoder('utf-8', { fatal: false }).decode(b);
}
const input = ref(prefill(mode.value));
const offset = ref(0);
const clearRest = ref(true);

function setMode(m: 'text' | 'hex') {
  if (m === mode.value) return;
  if (m === 'hex') input.value = input.value ? spacedHex(bytesToHex(utf8Bytes(input.value))) : '';
  else if (isHex(input.value)) input.value = new TextDecoder('utf-8', { fatal: false }).decode(hexToBytes(input.value));
  mode.value = m;
}

/** The bytes typed (without the zero fill), or null when the hex is not valid. */
const typed = computed<Uint8Array | null>(() => {
  if (mode.value === 'text') return utf8Bytes(input.value);
  return isHex(input.value) ? hexToBytes(input.value) : null;
});
const start = computed(() => (Number.isInteger(offset.value) ? offset.value : NaN));
/** Everything that will be sent, from `start`. */
const payload = computed<Uint8Array | null>(() => {
  const t = typed.value;
  if (!t || !Number.isFinite(start.value)) return null;
  if (!clearRest.value) return t;
  const room = size.value - start.value;
  if (room <= t.length) return t;
  const out = new Uint8Array(room);
  out.set(t);
  return out;
});
const fill = computed(() => (payload.value && typed.value ? payload.value.length - typed.value.length : 0));

const problem = computed<string | null>(() => {
  if (!size.value) return 'Size unknown';
  if (typed.value === null) return 'Invalid hex';
  if (!Number.isFinite(start.value) || start.value < 0) return 'Offset < 0';
  if (start.value >= size.value) return `Offset ≥ ${size.value}`;
  if (start.value + typed.value.length > size.value) return `Too long: ${start.value} + ${typed.value.length} > ${size.value}`;
  if (!payload.value || !payload.value.length) return 'Nothing to write';
  return null;
});
const allowed = computed(() => canDo(view.value.writeConds));
const lastByte = computed(() => start.value + (payload.value?.length ?? 0) - 1);

const confirmOpen = ref(false);
const busy = ref(false);
const error = ref<string | null>(null);

// What it was filled from can no longer be read (key locked again, tag removed): clear it,
// so private content does not stay on screen, and close the confirmation.
watch(
  () => view.value.contentState,
  (now, before) => {
    if (before === 'open' && now !== 'open' && !busy.value) {
      input.value = '';
      confirmOpen.value = false;
    }
  },
);

async function write() {
  const p = payload.value;
  if (!p || problem.value || !allowed.value) return;
  busy.value = true;
  error.value = null;
  try {
    await holdTag(() => call(() => api.fileWrite(props.fileNo, start.value, bytesToHex(p))));
    toast('ok', `${fileName(props.fileNo)} written`, `${p.length} bytes`);
    confirmOpen.value = false;
    emit('done');
  } catch (e) {
    error.value = plainError(e);
    confirmOpen.value = false;
  } finally {
    busy.value = false;
  }
}

const previewHex = computed(() => (typed.value ? bytesToHex(typed.value) : ''));

/** The file as it will be after the write (from the bytes read now), or null when that is not known. */
const after = computed<Uint8Array | null>(() => {
  const p = payload.value;
  const cur = currentBytes();
  if (!p || problem.value || !cur || !size.value) return null;
  const img = new Uint8Array(size.value);
  img.set(cur.slice(0, size.value));
  img.set(p, start.value);
  return img;
});
/** The write would leave file 01 / 02 unreadable for phones: the warning shown, or null. */
const formatWarning = computed<string | null>(() => {
  const img = after.value;
  if (!img) return null;
  if (props.fileNo === 1) {
    const cclen = (img[0] << 8) | img[1];
    return cclen >= 15 && cclen <= img.length && (img[2] === 0x20 || img[2] === 0x30) && img[7] === 0x04 ? null : 'Not a valid CC';
  }
  if (props.fileNo === 2) {
    const nlen = (img[0] << 8) | img[1];
    if (nlen > img.length - 2 || (nlen > 0 && !parseNdef(img.slice(2, 2 + nlen)).length)) return 'Not valid NDEF';
    const nowLen = currentBytes()?.length ?? null;
    if (secureLink.value && nowLen !== null && nlen + 2 !== nowLen) return 'Length changes: SDM offsets stay where they are';
  }
  return null;
});
const secureLink = computed(() => props.fileNo === 2 && summary.link.dynamic);
</script>

<template>
  <div class="editor">
    <div class="flex items-center gap-2">
      <FilePen :size="14" class="text-muted" />
      <p class="flex-1 text-[12.5px] font-semibold">{{ fileNo === 2 ? 'Raw bytes' : 'Content' }}</p>
      <div class="seg" role="group" aria-label="Type as">
        <button type="button" :aria-pressed="mode === 'text'" @click="setMode('text')"><Type :size="12" class="mr-1 inline" />Text</button>
        <button type="button" :aria-pressed="mode === 'hex'" @click="setMode('hex')"><Binary :size="12" class="mr-1 inline" />Hex</button>
      </div>
      <button type="button" class="btn btn-ghost btn-sm btn-icon" aria-label="Close editor" @click="emit('cancel')"><X :size="14" /></button>
    </div>

    <p v-if="formatWarning" class="note warn"><TriangleAlert :size="14" class="mt-0.5 shrink-0" /> {{ formatWarning }}</p>

    <label class="sr-only" :for="`ce-${uid}`">{{ mode === 'text' ? 'Text to write' : 'Bytes to write, in hex' }}</label>
    <textarea
      :id="`ce-${uid}`"
      v-model="input"
      rows="4"
      class="textarea mt-2.5 text-[12.5px]"
      :class="[mode === 'hex' ? 'font-mono' : '', { invalid: !!input && typed === null }]"
      :placeholder="mode === 'text' ? 'Text' : '00 11 22 33 …'"
      spellcheck="false"
    />

    <div class="mt-2 flex flex-wrap items-center gap-x-4 gap-y-2 text-[12px]">
      <label class="inline-flex items-center gap-2">
        <span class="text-muted">Offset</span>
        <input v-model.number="offset" type="number" min="0" :max="Math.max(0, size - 1)" class="input h-7 w-[72px] px-2 font-mono text-[12px]" />
      </label>
      <label class="inline-flex items-center gap-2" title="Zero-fill to end of file">
        <input v-model="clearRest" type="checkbox" class="checkbox" />
        <span>Zero-fill</span>
      </label>
      <span class="ml-auto tabular-nums text-subtle">{{ typed?.length ?? 0 }} / {{ size - (Number.isFinite(start) ? start : 0) }} B</span>
    </div>

    <p v-if="input && problem" class="field-error">{{ problem }}</p>
    <div v-else-if="payload && !problem" class="mt-2.5">
      <p class="mb-1 text-[11.5px] text-subtle">
        {{ start }}–{{ lastByte }}<template v-if="fill"> · {{ fill }} × 00</template>
      </p>
      <HexViewer v-if="previewHex" :hex="previewHex" :base-offset="start" max-height="8rem" />
    </div>

    <p v-if="error" class="mt-2 text-[12px] text-danger" role="status">{{ error }}</p>

    <div class="mt-3 flex items-center justify-end gap-2">
      <button type="button" class="btn btn-sm" @click="emit('cancel')">Cancel</button>
      <button type="button" class="btn btn-primary btn-sm" :disabled="!!problem || !allowed || busy" @click="confirmOpen = true">
        <LoaderCircle v-if="busy" :size="13" class="spin" /> Write…
      </button>
    </div>

    <ConfirmDialog
      :open="confirmOpen"
      :title="`Write ${fileName(fileNo)}`"
      confirm-label="Write"
      :busy="busy"
      @close="confirmOpen = false"
      @confirm="write"
    >
      <p>Bytes <span class="mono">{{ start }}</span>–<span class="mono">{{ lastByte }}</span></p>
      <div v-if="previewHex" class="mt-3"><HexViewer :hex="previewHex" :base-offset="start" max-height="8rem" /></div>
      <p v-if="fill" class="mt-2 text-muted">+ {{ fill }} × 00</p>
    </ConfirmDialog>
  </div>
</template>

<style scoped>
.editor {
  animation: open 0.2s ease-out;
}
.note {
  display: flex;
  gap: 7px;
  margin-top: 8px;
  font-size: 11.5px;
  line-height: 1.45;
}
.note.warn {
  color: var(--c-warn);
}
@keyframes open {
  from {
    opacity: 0;
    transform: translateY(-4px);
  }
}
@media (prefers-reduced-motion: reduce) {
  .editor {
    animation: none;
  }
}
</style>
