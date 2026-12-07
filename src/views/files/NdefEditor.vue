<script setup lang="ts">
// NDEF message editor for file 02: URI and Text records, live T4T file preview
// and a warning when SDM offsets would overlap the new content.
import { computed, ref } from 'vue';
import { Link, LoaderCircle, Plus, Trash2 } from '@lucide/vue';
import * as api from '../../lib/api';
import type { FileSettings, NdefInfo, NdefRecordInput } from '../../lib/types';
import { encodeNdefFile } from '../../lib/ndef';
import { bytesToHex } from '../../lib/hex';
import { sdmRanges } from '../../lib/fileSettings';
import { run } from '../../state/app';
import { toast } from '../../state/toasts';
import HexViewer from '../../components/HexViewer.vue';
import ConfirmDialog from '../../components/ConfirmDialog.vue';
import CopyButton from '../../components/CopyButton.vue';

const props = defineProps<{ settings: FileSettings | null }>();

interface Row {
  kind: 'uri' | 'text';
  value: string;
  lang: string;
}
const rows = ref<Row[]>([{ kind: 'uri', value: 'https://example.com/', lang: 'en' }]);
const current = ref<NdefInfo | null>(null);
const reading = ref(false);
const confirm = ref(false);
const writing = ref(false);

const records = computed<NdefRecordInput[]>(() =>
  rows.value.map((r) => (r.kind === 'uri' ? { kind: 'uri', uri: r.value } : { kind: 'text', text: r.value, lang: r.lang || 'en' })),
);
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
  const end = preview.value.hex.length / 2;
  return sdmRanges(s.sdm).some((r) => r.start < end);
});

async function readCurrent() {
  reading.value = true;
  try {
    const info = await run(() => api.ndefRead(), { context: 'Read NDEF' });
    current.value = info ?? null;
    if (info?.sessionDropped) toast('info', 'Session ended', 'The tag only mirrors SDM data outside a session, so the session was closed for this read.');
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
          <p v-if="!current.records.length" class="text-muted">Empty message.</p>
          <div v-for="(r, i) in current.records" :key="i" class="flex items-start gap-2">
            <span class="chip chip-neutral">{{ r.uri ? 'URI' : r.text !== null ? 'Text' : `TNF ${r.tnf}` }}</span>
            <span class="min-w-0 flex-1 font-mono text-[12px] break-all">{{ r.uri ?? r.text ?? r.payloadHex }}</span>
            <CopyButton :value="r.uri ?? r.text ?? r.payloadHex" />
          </div>
        </div>

        <p class="section-label">New message</p>
        <div v-for="(r, i) in rows" :key="i" class="flex items-start gap-2">
          <select v-model="r.kind" class="select w-24 shrink-0" :aria-label="`Record ${i + 1} type`">
            <option value="uri">URI</option>
            <option value="text">Text</option>
          </select>
          <input v-if="r.kind === 'text'" v-model="r.lang" class="input w-16 shrink-0" aria-label="Language" placeholder="en" />
          <input v-model="r.value" class="input mono flex-1" :aria-label="`Record ${i + 1} value`" :placeholder="r.kind === 'uri' ? 'https://…' : 'Text'" />
          <button class="btn btn-ghost btn-icon shrink-0" :disabled="rows.length === 1" aria-label="Remove record" @click="rows.splice(i, 1)">
            <Trash2 :size="14" />
          </button>
        </div>
        <button class="btn btn-sm" @click="rows.push({ kind: 'uri', value: '', lang: 'en' })"><Plus :size="13" /> Add record</button>
        <p class="help">For dynamic SUN links use the SUN / SDM builder, which also sets the SDM offsets.</p>
      </div>
      <div class="space-y-3">
        <p class="section-label">T4T file preview · {{ preview.hex.length / 2 }} / {{ size }} bytes</p>
        <p v-if="preview.error" class="field-error mt-0">{{ preview.error }}</p>
        <HexViewer v-else :hex="preview.hex" max-height="12rem" />
        <p v-if="tooBig" class="banner banner-danger py-2 text-xs">The message does not fit in file 02.</p>
        <p v-if="sdmOverlap" class="banner banner-warn py-2 text-xs">
          SDM is enabled on file 02 and its mirror offsets fall inside the new message: the tag will overwrite those bytes on every read.
        </p>
        <div class="flex justify-end">
          <button class="btn btn-primary" :disabled="!!preview.error || tooBig" @click="confirm = true">Write NDEF…</button>
        </div>
      </div>
    </div>

    <ConfirmDialog :open="confirm" title="Write NDEF message" confirm-label="Write" :busy="writing" @close="confirm = false" @confirm="write">
      <p>The NDEF file (file 02) will be rewritten in three steps: NLEN = 0, the message body, then the real NLEN ({{ preview.hex.length / 2 - 2 }}).</p>
      <ul class="mt-3 space-y-1">
        <li v-for="(r, i) in records" :key="i" class="font-mono text-[12px] break-all">
          {{ r.kind === 'uri' ? 'URI' : 'Text' }} · {{ r.kind === 'uri' ? r.uri : r.kind === 'text' ? r.text : '' }}
        </li>
      </ul>
    </ConfirmDialog>
  </section>
</template>
