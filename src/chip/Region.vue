<script setup lang="ts">
// A region of the chip: a silkscreen caption and outline. With `part`
// the region can be selected (click anywhere on it, or the caption button with
// the keyboard) and shows the selection.
//
// Props
//   caption:  string           label, e.g. 'Identity'
//   part?:    ChipPart         selected when clicked
// Slots
//   default   the region's drawing
//   aside     extra content at the right of the caption row
import { computed } from 'vue';
import { app } from '../state/app';
import { chip, present, select, type ChipPart } from './chipState';

const props = defineProps<{ caption: string; part?: ChipPart }>();
// Outlined only while the inspector shows it (a tag on the reader).
const selected = computed(() => !!props.part && chip.selected === props.part && (present.value || app.swapping));

function pick() {
  if (props.part) select(props.part);
}
</script>

<template>
  <section class="region cx-contain" :class="{ selectable: !!part, selected }" @click="pick">
    <header class="mb-2 flex min-h-5 items-center gap-2">
      <button v-if="part" type="button" class="cx-caption cursor-pointer rounded hover:text-fg" :aria-pressed="selected" @click.stop="pick">{{ caption }}</button>
      <span v-else class="cx-caption">{{ caption }}</span>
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
  padding: 9px 12px 12px;
  border-radius: 8px;
  border: 1px solid var(--region-border);
  background: var(--region-bg);
  transition: border-color 0.15s ease;
}
.region.selectable {
  cursor: pointer;
}
.region.selectable:hover {
  border-color: var(--region-border-hover);
}
.region.selected {
  border-color: var(--region-selected);
  box-shadow: 0 0 0 1px var(--region-selected);
}
</style>
