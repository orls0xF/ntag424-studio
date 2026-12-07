<script setup lang="ts">
// A region of the chip die: an engraved caption and a framed area. With `part`
// the region can be selected (click anywhere on it, or the caption button with
// the keyboard) and shows the selection.
//
// Props
//   caption:  string           engraved label, e.g. 'Identity'
//   part?:    ChipPart         selected when clicked
//   hint?:    string           small text at the right of the caption
// Slots
//   default   the region's drawing
//   aside     extra content at the right of the caption row
import { computed } from 'vue';
import { chip, select, type ChipPart } from './chipState';

const props = defineProps<{ caption: string; part?: ChipPart; hint?: string }>();
const selected = computed(() => !!props.part && chip.selected === props.part);

function pick() {
  if (props.part) select(props.part);
}
</script>

<template>
  <section class="region" :class="{ selectable: !!part, selected }" @click="pick">
    <header class="mb-2 flex min-h-5 items-center gap-2">
      <button v-if="part" type="button" class="cx-caption cursor-pointer rounded hover:text-fg" :aria-pressed="selected" @click.stop="pick">{{ caption }}</button>
      <span v-else class="cx-caption">{{ caption }}</span>
      <span v-if="hint" class="truncate text-[11px] text-subtle">{{ hint }}</span>
      <div class="flex-1" />
      <slot name="aside" />
    </header>
    <slot />
  </section>
</template>

<style scoped>
.region {
  position: relative;
  min-width: 0;
  padding: 10px 14px 14px;
  border-radius: 14px;
  border: 1px solid var(--region-border);
  background: var(--region-bg);
  transition: border-color 0.15s ease, box-shadow 0.2s ease;
}
.region.selectable {
  cursor: pointer;
}
.region.selectable:hover {
  border-color: var(--region-border-hover);
}
.region.selected {
  border-color: color-mix(in srgb, var(--region-selected) 70%, transparent);
  box-shadow: 0 0 0 1px color-mix(in srgb, var(--region-selected) 45%, transparent), 0 0 24px -6px color-mix(in srgb, var(--region-selected) 60%, transparent);
}
</style>
