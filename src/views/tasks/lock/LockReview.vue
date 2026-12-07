<script setup lang="ts">
// Step 3 of "Lock forever": exactly what changes, before and after, and the
// raw settings with their diff.
import { computed } from 'vue';
import { ArrowRight } from '@lucide/vue';
import type { FileSettings, FileSettingsInput } from '../../../lib/types';
import { settingsToInput } from '../../../lib/fileSettings';
import SettingsDiff from '../../../components/SettingsDiff.vue';
import { LINK_FILE, plainRows } from './lockPlan';

const props = defineProps<{ current: FileSettings; planned: FileSettingsInput }>();

const rows = computed(() => plainRows(props.current, props.planned));
const before = computed(() => settingsToInput(props.current));
</script>

<template>
  <div class="space-y-4">
    <dl class="review">
      <template v-for="r in rows" :key="r.what">
        <dt>{{ r.what }}</dt>
        <dd :class="r.changed ? 'text-muted line-through decoration-danger/50' : 'text-muted'">{{ r.before }}</dd>
        <dd class="text-subtle"><ArrowRight :size="13" /></dd>
        <dd :class="r.changed ? 'font-semibold text-danger' : 'text-subtle'">{{ r.changed ? r.after : '=' }}</dd>
      </template>
      <dt>Keys</dt>
      <dd class="text-muted">–</dd>
      <dd />
      <dd class="text-subtle">=</dd>
    </dl>

    <p class="info-title">File 0{{ LINK_FILE }} settings</p>
    <p class="hex text-muted">{{ current.raw }}</p>
    <SettingsDiff :file-no="LINK_FILE" :before="before" :after="planned" />
  </div>
</template>

<style scoped>
.review {
  display: grid;
  grid-template-columns: max-content max-content 20px max-content;
  align-items: center;
  gap: 6px 14px;
  font-size: 13px;
}
.review dt {
  color: var(--c-muted);
}
</style>
