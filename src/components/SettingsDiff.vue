<script setup lang="ts">
// Field-level diff of file settings plus the byte-level preview of the
// ChangeFileSettings command data that would be sent.
import { computed } from 'vue';
import type { FileSettingsInput } from '../lib/types';
import { diffSettings, encodeChangeFileSettings } from '../lib/fileSettings';
import { byteHex } from '../lib/hex';
import BytesDiff from './BytesDiff.vue';

const props = defineProps<{ fileNo: number; before: FileSettingsInput | null; after: FileSettingsInput; onlyChanged?: boolean }>();

const rows = computed(() => diffSettings(props.before, props.after));
const visible = computed(() => (props.onlyChanged ? rows.value.filter((r) => r.changed) : rows.value));
const enc = computed(() => encodeChangeFileSettings(props.after));
const encBefore = computed(() => (props.before ? encodeChangeFileSettings(props.before).hex : null));
const changes = computed(() => rows.value.filter((r) => r.changed).length);
</script>

<template>
  <div class="space-y-3">
    <div class="overflow-hidden rounded-lg border border-line">
      <table class="tbl">
        <thead>
          <tr class="bg-surface-2">
            <th>Field</th>
            <th v-if="before">Current</th>
            <th>New</th>
          </tr>
        </thead>
        <tbody>
          <tr v-if="!visible.length">
            <td :colspan="before ? 3 : 2" class="text-center text-muted">No changes.</td>
          </tr>
          <tr v-for="r in visible" :key="r.label" :class="r.changed && before ? 'bg-warn-soft/50' : ''">
            <td class="font-medium whitespace-nowrap">{{ r.label }}</td>
            <td v-if="before" :class="r.changed ? 'text-muted line-through decoration-danger/60' : 'text-muted'">
              <template v-if="r.before !== null">{{ r.before }} <span class="mono text-subtle">{{ r.beforeHex }}</span></template>
              <span v-else class="text-subtle italic">absent</span>
            </td>
            <td :class="r.changed && before ? 'font-medium' : ''">
              <template v-if="r.after !== null">{{ r.after }} <span class="mono text-subtle">{{ r.afterHex }}</span></template>
              <span v-else class="text-subtle italic">absent</span>
            </td>
          </tr>
        </tbody>
      </table>
    </div>
    <div>
      <div class="mb-1.5 flex items-center justify-between">
        <span class="section-label">ChangeFileSettings command data</span>
        <span v-if="before" class="text-xs" :class="changes ? 'text-warn' : 'text-subtle'">{{ changes }} field{{ changes === 1 ? '' : 's' }} changed</span>
      </div>
      <BytesDiff :before="encBefore" :after="enc.hex" />
      <p class="help">
        Sent as <span class="mono">90 5F 00 00 Lc {{ byteHex(fileNo) }} || E(data) || MAC 00</span> in Full mode (the data above is encrypted on the wire).
      </p>
      <ul v-if="enc.errors.length" class="mt-2 space-y-1">
        <li v-for="e in enc.errors" :key="e" class="field-error mt-0">{{ e }}</li>
      </ul>
    </div>
  </div>
</template>
