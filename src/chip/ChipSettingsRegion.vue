<script setup lang="ts">
// CHIP SETTINGS: Random ID, LRP mode and the failed-try counter. Only Random ID
// can be seen from outside; LRP is known to be off once any key was accepted;
// the failed-try counter cannot be read back. Changing any of them needs the
// master key.
import { computed } from 'vue';
import { Lock, LockOpen } from '@lucide/vue';
import Explain from '../components/Explain.vue';
import Region from './Region.vue';
import { activeKey, present } from './chipState';
import { configFacts } from './chipConfig';

const rows = computed(() => [
  {
    id: 'rid',
    label: 'Random ID',
    value: !present.value || configFacts.value.randomId.state === 'unknown' ? '–' : configFacts.value.randomIdPending ? 'On next tap' : configFacts.value.randomId.state === 'on' ? 'On' : 'Off',
    tone: configFacts.value.randomId.state === 'on' ? 'warn' : '',
    term: 'random UID' as const,
    text: undefined as string | undefined,
  },
  {
    id: 'lrp',
    label: 'LRP mode',
    value: !present.value ? '–' : configFacts.value.lrp.state === 'on' ? 'On' : configFacts.value.lrp.state === 'off' ? 'Off' : 'Not known',
    tone: configFacts.value.lrp.state === 'on' ? 'warn' : '',
    term: undefined,
    text: 'Another way for the tag to encrypt. Once on it can never be turned off, and this app (like most) only works with the usual AES mode. It is known to be off once any key was accepted.',
  },
  {
    id: 'ctr',
    label: 'Failed-try limit',
    value: !present.value ? '–' : configFacts.value.failedCtr ? (configFacts.value.failedCtr.enabled ? `${configFacts.value.failedCtr.limit} tries` : 'Off') : 'Not shown',
    tone: '',
    term: 'wrong try' as const,
    text: undefined,
  },
]);
</script>

<template>
  <Region caption="Chip settings" part="settings">
    <dl class="space-y-1.5 text-[12.5px]">
      <div v-for="r in rows" :key="r.id" class="flex items-center justify-between gap-2">
        <dt class="flex min-w-0 items-center gap-1 text-muted"><Explain :term="r.term" :title="r.term ? undefined : r.label" :text="r.text">{{ r.label }}</Explain></dt>
        <dd class="shrink-0 font-semibold whitespace-nowrap" :class="r.tone === 'warn' ? 'text-warn' : r.value === 'Off' ? 'text-fg' : 'text-subtle'">{{ r.value }}</dd>
      </div>
    </dl>
    <p class="needs cx-dimmable" :class="{ open: activeKey === 0 }" data-opens="0" data-trace="settings:change" style="--hit-color: var(--key-0)">
      <template v-if="activeKey === 0"><LockOpen :size="11" :stroke-width="2.6" /> Master key unlocked: you can change these</template>
      <template v-else><Lock :size="11" :stroke-width="2.6" /> Changes need the master key</template>
    </p>
  </Region>
</template>

<style scoped>
.needs {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  margin-top: 8px;
  padding: 2px 8px;
  border-radius: 99px;
  font-size: 11px;
  font-weight: 600;
  line-height: 1.35;
  color: var(--key-0-ink);
  background: color-mix(in srgb, var(--key-0) 12%, transparent);
}
.needs.open {
  background: color-mix(in srgb, var(--key-0) 18%, transparent);
  box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--key-0) 55%, transparent);
}
</style>
