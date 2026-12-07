<script setup lang="ts">
// CHIP SETTINGS: Random ID, LRP and the failed-authentication limit. Only
// Random ID can be seen from outside; LRP is known to be off once any key was
// accepted; the failed-auth limit cannot be read back. Changing any of them
// (SetConfiguration) needs Key 0: the C pad on the edge facing the keys, where
// Key 0's trace lands.
import { computed } from 'vue';
import Explain from '../components/Explain.vue';
import Region from './Region.vue';
import PermissionBadge from './PermissionBadge.vue';
import { present } from './chipState';
import { configFacts } from './chipConfig';
import { TERMS } from './terms';

const rows = computed(() => [
  {
    id: 'rid',
    label: 'Random ID',
    value: !present.value || configFacts.value.randomId.state === 'unknown' ? '–' : configFacts.value.randomIdPending ? 'pending' : configFacts.value.randomId.state === 'on' ? 'on' : 'off',
    tone: configFacts.value.randomId.state === 'on' ? 'warn' : '',
    term: TERMS.randomId as { title: string; text: string } | null,
  },
  {
    id: 'lrp',
    label: 'LRP',
    value: !present.value ? '–' : configFacts.value.lrp.state === 'on' ? 'on' : configFacts.value.lrp.state === 'off' ? 'off' : 'unknown',
    tone: configFacts.value.lrp.state === 'on' ? 'warn' : '',
    term: TERMS.lrp,
  },
  {
    id: 'ctr',
    label: 'Failed-auth counter',
    value: !present.value ? '–' : configFacts.value.failedCtr ? (configFacts.value.failedCtr.enabled ? String(configFacts.value.failedCtr.limit) : 'off') : 'unknown',
    tone: '',
    term: null,
  },
]);
</script>

<template>
  <Region caption="Configuration" part="settings">
    <dl class="space-y-1.5 text-[12.5px]">
      <div v-for="r in rows" :key="r.id" class="flex items-center justify-between gap-2">
        <dt class="flex min-w-0 items-center gap-1 text-muted"><Explain v-if="r.term" :title="r.term.title" :text="r.term.text">{{ r.label }}</Explain><template v-else>{{ r.label }}</template></dt>
        <dd class="shrink-0 font-semibold whitespace-nowrap" :class="r.tone === 'warn' ? 'text-warn' : r.value === 'off' ? 'text-fg' : 'text-subtle'" :title="r.value === '–' ? 'Not known' : undefined">{{ r.value }}</dd>
      </div>
    </dl>
    <div class="pad-row">
      <PermissionBadge label="C" title="Change chip settings" :cond="present ? 0 : null" trace="settings:change" side="left" />
    </div>
  </Region>
</template>

<style scoped>
/* The pad sits on the region's left edge (the side facing the gutter). */
.pad-row {
  display: flex;
  margin: 10px 0 0 -13px;
}
</style>
