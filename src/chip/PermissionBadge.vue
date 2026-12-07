<script setup lang="ts">
// One access right, drawn as a contact pad on the edge of its part: the right's
// short name (R, W, RW, C, p=, c=) and who has it: a key (in its colour), Anyone
// (green) or Never (red seal). Filled with an open padlock when the unlocked
// key grants it; a warning mark when anyone may rewrite the link or change rules.
// When a key has the right, the pad is a real end of that key's copper trace
// (data-wire="N", see BoardTraces.vue) and pointing at it lights that key.
//
// Props
//   label:    short name of the right, e.g. 'RW'
//   cond:     AccessCond | null   null while the rules are not known
//   trace:    id of the pad, e.g. 'file:2:readWrite'
//   title:    full name for the tooltip, e.g. 'Read & write'
//   fileNo?:  1 | 2 | 3, with right?: the file right (for the warning mark)
//   side?:    'right' | 'left'   the edge of the part the pad sits on (default 'right')
import { computed } from 'vue';
import { LockOpen, TriangleAlert } from '@lucide/vue';
import type { AccessCond } from '../lib/types';
import { NEVER } from '../lib/fileSettings';
import { accessColor, accessInk, accessLabel, isKeyNo, opensAttr, type Right } from './keys';
import { activeKey, hoverKey } from './chipState';
import { writeIsOpen } from './safety';
import SealIcon from './SealIcon.vue';

const props = withDefaults(
  defineProps<{ label: string; cond: AccessCond | null; trace: string; title: string; fileNo?: number; right?: Right; side?: 'right' | 'left' }>(),
  { side: 'right', fileNo: undefined, right: undefined },
);

const known = computed(() => props.cond !== null);
const key = computed(() => (isKeyNo(props.cond) ? props.cond : null));
/** The unlocked key passes this rule now. */
const granted = computed(() => key.value !== null && key.value === activeKey.value);
const warn = computed(() => props.fileNo !== undefined && props.right !== undefined && writeIsOpen(props.fileNo, props.right, props.cond));
const who = computed(() => (props.cond === null ? '…' : accessLabel(props.cond)));
const tip = computed(() => `${props.title}: ${props.cond === null ? 'not read yet' : accessLabel(props.cond)}${granted.value ? ' (unlocked)' : ''}`);
</script>

<template>
  <div
    class="perm cx-dimmable"
    :class="[`side-${side}`, { unknown: !known, granted, warn }]"
    :style="known ? { '--pc': accessColor(cond!), '--pi': accessInk(cond!) } : undefined"
    :data-opens="known ? opensAttr(cond!) : undefined"
    :data-wire="key ?? undefined"
    :data-trace="trace"
    :title="tip"
    @mouseenter="key !== null && hoverKey(key)"
    @mouseleave="key !== null && hoverKey(null)"
  >
    <span class="lbl">{{ label }}</span>
    <span class="who">
      <SealIcon v-if="cond === NEVER" :size="10" />
      <LockOpen v-else-if="granted" :size="10" :stroke-width="2.6" />
      {{ who }}
      <TriangleAlert v-if="warn" :size="10" :stroke-width="2.6" class="warn-mark" />
    </span>
    <span class="contact" aria-hidden="true" />
  </div>
</template>

<style scoped>
.perm {
  --pc: var(--c-subtle);
  --pi: var(--c-muted);
  display: flex;
  align-items: stretch;
  height: 20px;
  width: 96px;
  border-radius: 4px;
  border: 1px solid color-mix(in srgb, var(--pc) 45%, transparent);
  background: color-mix(in srgb, var(--pc) var(--perm-tint, 11%), var(--drawer-bg));
  line-height: 1;
  white-space: nowrap;
  cursor: default;
}
.perm.granted {
  background: color-mix(in srgb, var(--pc) 24%, var(--drawer-bg));
  border-color: var(--pc);
}
.perm.unknown {
  border-style: dashed;
  border-color: var(--region-border-hover);
  background: transparent;
}
.lbl {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 24px;
  flex-shrink: 0;
  font: 700 10px/1 var(--font-mono);
  color: color-mix(in srgb, var(--c-fg) 70%, transparent);
  border-right: 1px solid color-mix(in srgb, var(--pc) 30%, transparent);
}
.who {
  flex: 1;
  display: inline-flex;
  align-items: center;
  gap: 3px;
  min-width: 0;
  padding: 0 5px;
  font-size: 11px;
  font-weight: 650;
  color: var(--pi);
}
/* The copper contact on the outer edge, where a key's trace lands. */
.contact {
  width: 4px;
  flex-shrink: 0;
  background: color-mix(in srgb, var(--pc) 70%, transparent);
  border-radius: 0 3px 3px 0;
}
.side-left .contact {
  order: -1;
  border-radius: 3px 0 0 3px;
}
.unknown .contact {
  background: var(--region-border-hover);
}
.warn-mark {
  color: var(--c-warn);
}
</style>
