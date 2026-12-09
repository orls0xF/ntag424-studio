<script setup lang="ts">
// A key named in the UI: "this uses / needs Key N". It is the same drawing as
// in the KEYS panel (KeyGlyph), small and lying, in the key's colour and in the
// key's current state (solid = your own, dashed = factory, grey "?" = unknown).
// It is the only picture of a key in the app: no other key icon, no coloured dot.
// See docs/DESIGN.md.
//
// Props
//   keyNo:    0..4
//   length?:  number   key length in px (default 28; drawn lying: length × 0.4 length)
//   faded?:   boolean  on a disabled control (default false)
import { computed } from 'vue';
import { keyStates } from './chipState';
import KeyGlyph from './KeyGlyph.vue';

const props = withDefaults(defineProps<{ keyNo: number; length?: number; faded?: boolean }>(), { length: 28, faded: false });

const state = computed(() => keyStates.value[props.keyNo] ?? 'unknown');
</script>

<template>
  <span class="key-mark" :class="{ faded }" :style="{ width: `${length}px`, height: `${Math.round(length * 0.4)}px` }" aria-hidden="true">
    <KeyGlyph :key-no="keyNo" :state="state" :height="length" lying />
  </span>
</template>

<style scoped>
.key-mark {
  position: relative;
  display: inline-block;
  flex-shrink: 0;
  vertical-align: middle;
}
.key-mark > :deep(svg) {
  position: absolute;
  left: 50%;
  top: 50%;
  transform: translate(-50%, -50%) rotate(-90deg);
}
/* Drawn small: thicker lines so the state (solid / dashed / "?") stays readable. */
.key-mark :deep(.key-stroke) {
  stroke-width: 2.6;
}
.key-mark :deep(.is-factory .key-stroke) {
  stroke-width: 4;
  stroke-dasharray: 8 5;
}
.key-mark :deep(.is-factory .key-fill) {
  fill: color-mix(in srgb, var(--kc) 30%, transparent);
}
.key-mark.faded {
  opacity: 0.45;
}
</style>
