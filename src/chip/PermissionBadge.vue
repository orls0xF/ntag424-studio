<script setup lang="ts">
// One permission of a file ("Read", "Write", "Read & write", "Change rules")
// and who has it: a key (in its colour), Anyone (green) or Never (red seal).
// It carries data-opens / data-trace so the key traces can reach it.
//
// Props
//   right:   'read' | 'write' | 'readWrite' | 'change'
//   cond:    AccessCond | null   null while the rules are not known
//   fileNo:  1 | 2 | 3           for the trace id (file:N:right)
//   size?:   'sm' | 'md'         (default 'md')
import { computed } from 'vue';
import { Globe, KeyRound } from '@lucide/vue';
import type { AccessCond } from '../lib/types';
import { FREE, NEVER } from '../lib/fileSettings';
import { RIGHT_LABELS, accessColor, accessInk, accessLabel, opensAttr, type Right } from './keys';
import SealIcon from './SealIcon.vue';

const props = withDefaults(defineProps<{ right: Right; cond: AccessCond | null; fileNo: number; size?: 'sm' | 'md' }>(), { size: 'md' });

const known = computed(() => props.cond !== null);
const who = computed(() => (props.cond === null ? '…' : accessLabel(props.cond)));
const title = computed(() => {
  const what = RIGHT_LABELS[props.right].long;
  if (props.cond === null) return `${what}: not read yet`;
  if (props.cond === FREE) return `${what}: anyone, no key needed`;
  if (props.cond === NEVER) return `${what}: nobody, ever`;
  return `${what}: needs ${accessLabel(props.cond)}`;
});
</script>

<template>
  <div
    class="perm cx-dimmable"
    :class="[`perm-${size}`, { unknown: !known }]"
    :style="known ? { '--pc': accessColor(cond!), '--pi': accessInk(cond!), '--hit-color': accessColor(cond!) } : undefined"
    :data-opens="known ? opensAttr(cond!) : undefined"
    :data-trace="`file:${fileNo}:${right}`"
    data-trace-entry="top"
    :title="title"
  >
    <span class="cap">{{ RIGHT_LABELS[right].short }}</span>
    <span class="who">
      <SealIcon v-if="cond === NEVER" :size="size === 'sm' ? 11 : 12" />
      <Globe v-else-if="cond === FREE" :size="size === 'sm' ? 10 : 11" :stroke-width="2.4" />
      <KeyRound v-else-if="known" :size="size === 'sm' ? 10 : 11" :stroke-width="2.4" />
      {{ who }}
    </span>
  </div>
</template>

<style scoped>
.perm {
  --pc: var(--c-subtle);
  --pi: var(--c-muted);
  display: inline-flex;
  flex-direction: column;
  justify-content: center;
  min-width: 78px;
  padding: 3px 8px 4px;
  border-radius: 8px;
  border: 1px solid color-mix(in srgb, var(--pc) 42%, transparent);
  background: color-mix(in srgb, var(--pc) 11%, transparent);
  line-height: 1.15;
  white-space: nowrap;
}
.perm.unknown {
  border-style: dashed;
  border-color: var(--region-border-hover);
  background: transparent;
}
.cap {
  font-size: 9.5px;
  font-weight: 650;
  letter-spacing: 0.07em;
  text-transform: uppercase;
  color: var(--caption);
}
.who {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  margin-top: 1px;
  font-size: 12px;
  font-weight: 650;
  color: var(--pi);
}
.perm-sm {
  min-width: 58px;
  padding: 2px 6px 3px;
}
.perm-sm .cap {
  font-size: 9px;
  letter-spacing: 0.05em;
}
.perm-sm .who {
  font-size: 11.5px;
}
</style>
