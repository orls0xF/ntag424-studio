<script setup lang="ts">
// Decoded file settings as plain label / value rows (INFO only, nothing here is
// a control): file, comm mode, size, type, SDM, the four access rights and,
// when SDM is on, its options, PICC / MAC keys, GetFileCounters and offsets.
import { computed } from 'vue';
import type { FileSettings } from '../lib/types';
import { NEVER, SDM_OFFSET_FIELDS, commModeLabel, sdmFieldPresence } from '../lib/fileSettings';
import { spacedHex } from '../lib/hex';
import { fileName } from '../chip/panel/names';
import type { FileNo } from '../state/summary';
import AccessChip from './AccessChip.vue';
import CopyButton from './CopyButton.vue';

const props = defineProps<{ settings: FileSettings }>();

const name = computed(() => {
  const n = props.settings.fileNo;
  return n >= 1 && n <= 3 ? fileName(n as FileNo) : `File ${n.toString(16).toUpperCase().padStart(2, '0')}`;
});

const access = computed(() => [
  { label: 'R', cond: props.settings.access.read },
  { label: 'W', cond: props.settings.access.write },
  { label: 'RW', cond: props.settings.access.readWrite },
  { label: 'C', cond: props.settings.access.change },
]);

const sdm = computed(() => props.settings.sdm);
const flags = computed(() => {
  const s = sdm.value;
  if (!s) return [];
  return [
    { label: 'UID mirror', on: s.uidMirror },
    { label: 'Read ctr mirror', on: s.readCtrMirror },
    { label: 'Read ctr limit', on: s.readCtrLimitEnabled },
    { label: 'ENC file data', on: s.encFileData },
    // SDMOptions bit 3 exists only on the TagTamper chip: shown only when set.
    ...(s.ttStatus ? [{ label: 'Tamper mirror', on: true }] : []),
    { label: 'ASCII', on: s.asciiEncoding },
  ];
});
const offsets = computed(() => {
  const s = sdm.value;
  if (!s) return [];
  const p = sdmFieldPresence(s);
  return SDM_OFFSET_FIELDS.filter(([k]) => p[k]).map(([k, label]) => ({ label, value: s[k] ?? null }));
});
</script>

<template>
  <div>
    <dl class="info-dl">
      <dt>File</dt>
      <dd>{{ name }}</dd>
      <dt>Comm mode</dt>
      <dd>{{ commModeLabel(settings.commMode) }}</dd>
      <dt>Size</dt>
      <dd class="tabular-nums">{{ settings.size }} B <span class="mono text-subtle">0x{{ settings.size.toString(16).toUpperCase() }}</span></dd>
      <dt>Type</dt>
      <dd>{{ settings.fileType === 0 ? 'Standard data' : `Type ${settings.fileType}` }}</dd>
      <dt>SDM</dt>
      <dd>{{ settings.sdmEnabled ? 'on' : 'off' }}</dd>
    </dl>

    <p class="info-title">Access</p>
    <dl class="info-dl">
      <template v-for="a in access" :key="a.label">
        <dt class="mono">{{ a.label }}</dt>
        <dd>
          <AccessChip :cond="a.cond" />
          <span v-if="a.label === 'C' && a.cond === NEVER" class="vbadge vbadge-danger">locked forever</span>
        </dd>
      </template>
    </dl>

    <template v-if="sdm">
      <p class="info-title">SDM</p>
      <dl class="info-dl">
        <template v-for="f in flags" :key="f.label">
          <dt>{{ f.label }}</dt>
          <dd :class="f.on ? '' : 'text-subtle'">{{ f.on ? 'on' : 'off' }}</dd>
        </template>
        <dt>MetaRead · PICC</dt>
        <dd><AccessChip :cond="sdm.metaRead" /></dd>
        <dt>FileRead · MAC</dt>
        <dd><AccessChip :cond="sdm.fileRead" /></dd>
        <dt>GetFileCounters</dt>
        <dd><AccessChip :cond="sdm.ctrRet" /></dd>
        <template v-for="o in offsets" :key="o.label">
          <dt class="mono">{{ o.label }}</dt>
          <dd class="mono">
            <template v-if="o.value === null">–</template>
            <template v-else-if="o.value === 0xffffff">none</template>
            <template v-else>{{ o.value }} <span class="text-subtle">0x{{ o.value.toString(16).toUpperCase() }}</span></template>
          </dd>
        </template>
      </dl>
    </template>

    <p class="info-title">Raw</p>
    <div class="flex items-center gap-2">
      <span class="hex min-w-0 flex-1 text-muted">{{ spacedHex(settings.raw) }}</span>
      <CopyButton :value="settings.raw" label="Copy raw settings" />
    </div>
  </div>
</template>
