<script setup lang="ts">
// Readable grid of decoded file settings: type, comm mode, size, access chips
// and, when SDM is on, its options, access rights and offsets.
import { computed } from 'vue';
import type { FileSettings } from '../lib/types';
import { FREE, NEVER, SDM_OFFSET_FIELDS, commModeLabel, sdmFieldPresence } from '../lib/fileSettings';
import { spacedHex } from '../lib/hex';
import AccessChip from './AccessChip.vue';
import CopyButton from './CopyButton.vue';

const props = defineProps<{ settings: FileSettings }>();

const FILE_NAMES: Record<number, string> = { 1: 'Capability Container (E103)', 2: 'NDEF file (E104)', 3: 'Proprietary file (E105)' };

const access = computed(() => [
  { label: 'Read', cond: props.settings.access.read },
  { label: 'Write', cond: props.settings.access.write },
  { label: 'Read & Write', cond: props.settings.access.readWrite },
  { label: 'Change', cond: props.settings.access.change },
]);

const sdm = computed(() => props.settings.sdm);
const flags = computed(() => {
  const s = sdm.value;
  if (!s) return [];
  return [
    { label: 'UID mirror', on: s.uidMirror },
    { label: 'Read counter mirror', on: s.readCtrMirror },
    { label: 'Counter limit', on: s.readCtrLimitEnabled },
    { label: 'Encrypted file data', on: s.encFileData },
    { label: 'ASCII encoding', on: s.asciiEncoding },
  ];
});
const offsets = computed(() => {
  const s = sdm.value;
  if (!s) return [];
  const p = sdmFieldPresence(s);
  return SDM_OFFSET_FIELDS.filter(([k]) => p[k]).map(([k, label]) => ({ label, value: s[k] }));
});
const metaReadText = computed(() => {
  const m = sdm.value?.metaRead;
  if (m === undefined) return '';
  if (m === FREE) return 'Plain UID / counter mirroring';
  if (m === NEVER) return 'No PICC data mirroring';
  return `Encrypted PICCData with key ${m}`;
});
const fileReadText = computed(() => {
  const f = sdm.value?.fileRead;
  if (f === undefined) return '';
  return f === NEVER ? 'No SDMMAC / ENC data' : `SDMMAC (and ENC data) with key ${f}`;
});
const ctrRetText = computed(() => {
  const c = sdm.value?.ctrRet;
  if (c === undefined) return '';
  return c === FREE ? 'GetFileCounters is free' : c === NEVER ? 'GetFileCounters disabled' : `GetFileCounters needs key ${c}`;
});
</script>

<template>
  <div class="space-y-4">
    <dl class="grid grid-cols-2 gap-3 xl:grid-cols-4">
      <div class="rounded-lg border border-line bg-surface-2 px-3 py-2">
        <dt class="section-label">File</dt>
        <dd class="mt-1 font-medium">{{ settings.fileNo.toString(16).toUpperCase().padStart(2, '0') }} · {{ FILE_NAMES[settings.fileNo] ?? 'File' }}</dd>
      </div>
      <div class="rounded-lg border border-line bg-surface-2 px-3 py-2">
        <dt class="section-label">Comm mode</dt>
        <dd class="mt-1 font-medium">{{ commModeLabel(settings.commMode) }}</dd>
      </div>
      <div class="rounded-lg border border-line bg-surface-2 px-3 py-2">
        <dt class="section-label">Size</dt>
        <dd class="mt-1 font-medium">{{ settings.size }} bytes <span class="mono text-subtle">0x{{ settings.size.toString(16).toUpperCase() }}</span></dd>
      </div>
      <div class="rounded-lg border border-line bg-surface-2 px-3 py-2">
        <dt class="section-label">Type · SDM</dt>
        <dd class="mt-1 flex items-center gap-2 font-medium">
          {{ settings.fileType === 0 ? 'Standard data' : `Type ${settings.fileType}` }}
          <span class="chip" :class="settings.sdmEnabled ? 'chip-ok' : 'chip-neutral'">SDM {{ settings.sdmEnabled ? 'on' : 'off' }}</span>
        </dd>
      </div>
    </dl>

    <div>
      <p class="section-label mb-2">Access rights</p>
      <div class="grid grid-cols-2 gap-3 xl:grid-cols-4">
        <div v-for="a in access" :key="a.label" class="flex items-center justify-between rounded-lg border border-line px-3 py-2">
          <span class="text-muted">{{ a.label }}</span>
          <AccessChip :cond="a.cond" />
        </div>
      </div>
      <p v-if="settings.access.change === NEVER" class="mt-2 text-xs text-danger">Change is Never: these settings are permanent.</p>
    </div>

    <div v-if="sdm" class="space-y-3">
      <p class="section-label">Secure Dynamic Messaging</p>
      <div class="flex flex-wrap gap-2">
        <span v-for="f in flags" :key="f.label" class="chip" :class="f.on ? 'chip-accent' : 'chip-neutral opacity-60'">{{ f.label }}</span>
      </div>
      <div class="grid grid-cols-1 gap-3 xl:grid-cols-3">
        <div class="rounded-lg border border-line px-3 py-2">
          <div class="flex items-center justify-between"><span class="text-muted">MetaRead</span><AccessChip :cond="sdm.metaRead" /></div>
          <p class="mt-1 text-xs text-subtle">{{ metaReadText }}</p>
        </div>
        <div class="rounded-lg border border-line px-3 py-2">
          <div class="flex items-center justify-between"><span class="text-muted">FileRead</span><AccessChip :cond="sdm.fileRead" /></div>
          <p class="mt-1 text-xs text-subtle">{{ fileReadText }}</p>
        </div>
        <div class="rounded-lg border border-line px-3 py-2">
          <div class="flex items-center justify-between"><span class="text-muted">CtrRet</span><AccessChip :cond="sdm.ctrRet" /></div>
          <p class="mt-1 text-xs text-subtle">{{ ctrRetText }}</p>
        </div>
      </div>
      <div v-if="offsets.length" class="overflow-hidden rounded-lg border border-line">
        <table class="tbl">
          <thead>
            <tr class="bg-surface-2"><th>Offset field</th><th>Decimal</th><th>Hex</th></tr>
          </thead>
          <tbody>
            <tr v-for="o in offsets" :key="o.label">
              <td class="font-medium">{{ o.label }}</td>
              <td class="mono">{{ o.value ?? '—' }}</td>
              <td class="mono text-muted">{{ o.value === null ? '—' : o.value === 0xffffff ? 'FFFFFF (none)' : '0x' + o.value.toString(16).toUpperCase() }}</td>
            </tr>
          </tbody>
        </table>
      </div>
    </div>

    <div class="flex items-center gap-2 rounded-lg border border-line bg-surface-2 px-3 py-2">
      <span class="section-label shrink-0">Raw</span>
      <span class="hex min-w-0 flex-1 text-muted">{{ spacedHex(settings.raw) }}</span>
      <CopyButton :value="settings.raw" label="Copy raw settings" />
    </div>
  </div>
</template>
