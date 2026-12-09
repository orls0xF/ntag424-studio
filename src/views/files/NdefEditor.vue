<script setup lang="ts">
// NDEF message editor for file 02: URI, Text and raw records with optional
// record ID, live T4T file preview
// and a warning when SDM offsets would overlap the new content.
import { settings } from '../../state/settings';
import { computed, ref } from 'vue';
import { Link, LoaderCircle, Plus, Trash2 } from '@lucide/vue';
import * as api from '../../lib/api';
import type { FileSettings, NdefInfo, NdefRecordInput } from '../../lib/types';
import { encodeNdefFile, ndefInfoFromFile } from '../../lib/ndef';
import { bytesToHex, hexToBytes } from '../../lib/hex';
import { sdmRanges } from '../../lib/fileSettings';
import { run } from '../../state/app';
import { useTagSummary } from '../../state/summary';
import { toast } from '../../state/toasts';
import HexViewer from '../../components/HexViewer.vue';
import ConfirmDialog from '../../components/ConfirmDialog.vue';
import CopyButton from '../../components/CopyButton.vue';

const props = defineProps<{ settings: FileSettings | null }>();

interface Row {
  kind: 'uri' | 'text' | 'raw';
  value: string; // URI, text, or payload hex
  lang: string;
  tnf: number;
  typeHex: string;
  idHex: string; // empty = no ID
}
const newRow = (value = ''): Row => ({ kind: 'uri', value, lang: 'en', tnf: 1, typeHex: '', idHex: '' });
const TNFS = ['Empty', 'Well-known', 'MIME', 'URI', 'External', 'Unknown', 'Unchanged', 'Reserved'];
/**
 * The message as stored on the tag: with SDM on, the codes a read filled in go
 * back to their '0' placeholders (writing the codes of one read would freeze them).
 */
function stored(info: NdefInfo | null): NdefInfo | null {
  const sdm = props.settings?.sdmEnabled ? props.settings.sdm : null;
  if (!info || !sdm || !info.fileHex) return info;
  const bytes = hexToBytes(info.fileHex);
  for (const r of sdmRanges(sdm)) if (r.name !== 'ENC data') bytes.fill(0x30, Math.min(r.start, bytes.length), Math.min(r.start + r.len, bytes.length));
  return ndefInfoFromFile(bytes);
}
/** Rows for what the tag holds now (empty or unknown: one empty URI). */
function rowsFrom(raw: NdefInfo | null): Row[] {
  const info = stored(raw);
  if (!info?.records.length) return [newRow('')];
  return info.records.map((r): Row => {
    const idHex = r.idHex ?? '';
    if (r.uri !== null) return { ...newRow(r.uri), idHex };
    if (r.text !== null) {
      const n = parseInt(r.payloadHex.slice(0, 2) || '0', 16) & 0x3f;
      const lang = String.fromCharCode(...(r.payloadHex.slice(2, 2 + n * 2).match(/../g) ?? []).map((h) => parseInt(h, 16)));
      return { ...newRow(r.text), kind: 'text', lang: lang || 'en', idHex };
    }
    return { kind: 'raw', value: r.payloadHex, lang: 'en', tnf: r.tnf, typeHex: r.typeHex, idHex };
  });
}
const { summary } = useTagSummary();
// Starts from the tag's current message, so only what you change changes.
const rows = ref<Row[]>(rowsFrom(summary.ndef));
const current = ref<NdefInfo | null>(null);
const reading = ref(false);
const confirm = ref(false);
const writing = ref(false);

const records = computed<NdefRecordInput[]>(() =>
  rows.value.map((r): NdefRecordInput => {
    const idHex = r.idHex.trim() ? r.idHex : null;
    if (r.kind === 'uri') return { kind: 'uri', uri: r.value, idHex };
    if (r.kind === 'text') return { kind: 'text', text: r.value, lang: r.lang, idHex };
    return { kind: 'raw', tnf: r.tnf, typeHex: r.typeHex, payloadHex: r.value, idHex };
  }),
);
const label = (r: NdefRecordInput) =>
  r.kind === 'uri' ? `URI · ${r.uri}` : r.kind === 'text' ? `Text · ${r.text}` : `TNF ${r.tnf} · ${r.typeHex || '—'} · ${r.payloadHex || '—'}`;
const preview = computed(() => {
  try {
    return { hex: bytesToHex(encodeNdefFile(records.value)), error: null as string | null };
  } catch (e) {
    return { hex: '', error: e instanceof Error ? e.message : 'Invalid records' };
  }
});
const size = computed(() => props.settings?.size ?? 256);
const tooBig = computed(() => preview.value.hex.length / 2 > size.value);
const sdmOverlap = computed(() => {
  const s = props.settings;
  if (!s?.sdmEnabled) return false;
  const hex = preview.value.hex;
  const end = hex.length / 2;
  // The tag writes its codes over these bytes at every read: fine where the message holds placeholders ('0'), not over real text.
  const placeholder = (i: number) => i >= end || hex.slice(i * 2, i * 2 + 2) === '30';
  return sdmRanges(s.sdm).some((r) => r.name !== 'ENC data' && r.start < end && Array.from({ length: r.len }, (_, k) => r.start + k).some((i) => !placeholder(i)));
});

async function readCurrent() {
  reading.value = true;
  try {
    const before = JSON.stringify(rowsFrom(current.value ?? summary.ndef));
    const info = await run(() => api.ndefRead(settings.readInSession), { context: 'Read NDEF' });
    current.value = info ?? null;
    // Not edited yet: follow what was just read.
    if (info && JSON.stringify(rows.value) === before) rows.value = rowsFrom(info);
    if (info?.sessionDropped) toast('info', 'Session ended', 'SDM mirrors only outside a session.');
  } finally {
    reading.value = false;
  }
}

async function write() {
  writing.value = true;
  try {
    const recs = JSON.parse(JSON.stringify(records.value)) as NdefRecordInput[];
    const info = await run(() => api.ndefWrite(recs), { context: 'Write NDEF', success: 'NDEF message written' });
    if (info) {
      current.value = info;
      confirm.value = false;
    }
  } finally {
    writing.value = false;
  }
}
</script>

<template>
  <section class="card">
    <div class="card-header">
      <h2 class="card-title"><Link :size="15" /> NDEF message</h2>
      <button class="btn btn-sm" :disabled="reading" @click="readCurrent">
        <LoaderCircle v-if="reading" :size="13" class="spin" /> Read current
      </button>
    </div>
    <div class="card-body grid grid-cols-1 gap-5 2xl:grid-cols-2">
      <div class="space-y-3">
        <div v-if="current" class="space-y-2 rounded-lg border border-line p-3">
          <p class="section-label">On the tag · NLEN {{ current.nlen }}</p>
          <p v-if="!current.records.length" class="text-muted">Empty</p>
          <div v-for="(r, i) in current.records" :key="i" class="flex items-start gap-2">
            <span class="chip chip-neutral">{{ r.uri ? 'URI' : r.text !== null ? 'Text' : `TNF ${r.tnf}` }}</span>
            <span v-if="r.idHex !== null" class="chip chip-neutral mono">ID {{ r.idHex || '—' }}</span>
            <span class="min-w-0 flex-1 font-mono text-[12px] break-all">{{ r.uri ?? r.text ?? r.payloadHex }}</span>
            <CopyButton :value="r.uri ?? r.text ?? r.payloadHex" />
          </div>
        </div>

        <p class="section-label">New message</p>
        <div v-for="(r, i) in rows" :key="i" class="flex flex-wrap items-start gap-2">
          <select v-model="r.kind" class="select w-24 shrink-0" :aria-label="`Record ${i + 1} type`">
            <option value="uri">URI</option>
            <option value="text">Text</option>
            <option value="raw">Raw</option>
          </select>
          <input v-if="r.kind === 'text'" v-model="r.lang" class="input w-16 shrink-0" aria-label="Language" placeholder="en" />
          <template v-if="r.kind === 'raw'">
            <select v-model.number="r.tnf" class="select w-32 shrink-0" aria-label="TNF">
              <option v-for="(t, n) in TNFS" :key="n" :value="n">{{ n }} · {{ t }}</option>
            </select>
            <input v-model="r.typeHex" class="input mono w-24 shrink-0" aria-label="Type hex" placeholder="Type hex" />
          </template>
          <input
            v-model="r.value"
            class="input mono min-w-40 flex-1"
            :aria-label="`Record ${i + 1} value`"
            :placeholder="r.kind === 'uri' ? 'https://…' : r.kind === 'text' ? 'Text' : 'Payload hex'"
          />
          <input v-model="r.idHex" class="input mono w-24 shrink-0" aria-label="Record ID hex" placeholder="ID hex" />
          <button class="btn btn-ghost btn-icon shrink-0" :disabled="rows.length === 1" aria-label="Remove record" @click="rows.splice(i, 1)">
            <Trash2 :size="14" />
          </button>
        </div>
        <button class="btn btn-sm" @click="rows.push(newRow())"><Plus :size="13" /> Add record</button>
      </div>
      <div class="space-y-3">
        <p class="section-label">T4T file preview · {{ preview.hex.length / 2 }} / {{ size }} bytes</p>
        <p v-if="preview.error" class="field-error mt-0">{{ preview.error }}</p>
        <HexViewer v-else :hex="preview.hex" max-height="12rem" />
        <p v-if="tooBig" class="text-xs font-medium text-danger">Too big for File 02</p>
        <p v-if="sdmOverlap" class="text-xs font-medium text-warn">Overlaps the SDM offsets</p>
        <div class="flex justify-end">
          <button class="btn btn-primary" :disabled="!!preview.error || tooBig" @click="confirm = true">Write NDEF…</button>
        </div>
      </div>
    </div>

    <ConfirmDialog :open="confirm" title="Write NDEF message" confirm-label="Write" :busy="writing" @close="confirm = false" @confirm="write">
      <p class="mono text-[12px]">NLEN 0 → message → NLEN {{ preview.hex.length / 2 - 2 }}</p>
      <ul class="mt-3 space-y-1">
        <li v-for="(r, i) in records" :key="i" class="font-mono text-[12px] break-all">
          {{ label(r) }}<template v-if="r.idHex"> · ID {{ r.idHex }}</template>
        </li>
      </ul>
    </ConfirmDialog>
  </section>
</template>
