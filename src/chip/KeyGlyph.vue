<script setup lang="ts">
// Drawing of one key of the key ring, in its key colour.
//   state 'custom'   your own key: solid, filled
//   state 'factory'  still the factory key: dashed outline, light fill
//   state 'unknown'  never checked: grey body, "?" in the bow, the bow ring in the key's colour
//   state 'checking' being checked: faded
// The hole at the top of the bow is where the ring passes.
//
// Props
//   keyNo:   0..4
//   state:   KeysState
//   height?: number   pixels (width follows, ratio 40:100; default 72)
//   glow?:   boolean  glowing (the hovered key): a wide faint outline, no filter
//   ghost?:  boolean  only a faint outline (the key is in the keyhole)
//   lying?:  boolean  the key is drawn rotated -90° (bow on the left): the label is turned back upright
import { computed } from 'vue';
import type { KeysState } from '../state/summary';

const props = withDefaults(defineProps<{ keyNo: number; state: KeysState; height?: number; glow?: boolean; ghost?: boolean; lying?: boolean }>(), {
  height: 72,
  glow: false,
  ghost: false,
  lying: false,
});

const BODY =
  'M23.5 36.64A17 17 0 1 0 16.5 36.64L16.5 94L23.5 94L23.5 90L29 90L29 82L23.5 82L23.5 76L31 76L31 70L23.5 70Z' +
  'M23.5 9A3.5 3.5 0 1 0 16.5 9A3.5 3.5 0 1 0 23.5 9Z';

const color = computed(() => (props.state === 'unknown' ? 'var(--key-unknown, #6b7482)' : `var(--key-${props.keyNo})`));
const gid = `kg-${Math.random().toString(36).slice(2, 9)}`;
</script>

<template>
  <svg
    :width="(height * 40) / 100"
    :height="height"
    viewBox="0 0 40 100"
    class="key-glyph overflow-visible"
    :class="[`is-${state}`, { 'is-glow': glow, 'is-ghost': ghost }]"
    :style="{ '--kc': color, '--ring': `var(--key-${keyNo})`, '--ink': `var(--key-${keyNo}-ink)` }"
    aria-hidden="true"
  >
    <defs>
      <linearGradient :id="gid" x1="0" y1="0" x2="1" y2="1">
        <stop offset="0" stop-color="white" stop-opacity="0.55" />
        <stop offset="0.45" stop-color="white" stop-opacity="0" />
        <stop offset="1" stop-color="black" stop-opacity="0.25" />
      </linearGradient>
    </defs>
    <g class="key-body">
      <!-- Glow: always in the DOM (toggled by a class, so hovering adds no nodes). -->
      <path :d="BODY" fill-rule="evenodd" class="key-halo" />
      <path :d="BODY" fill-rule="evenodd" class="key-fill" />
      <path v-if="state === 'custom' && !ghost" :d="BODY" fill-rule="evenodd" :fill="`url(#${gid})`" />
      <path :d="BODY" fill-rule="evenodd" class="key-stroke" />
      <circle cx="20" cy="22" r="10.5" class="key-inner" />
      <text x="20" y="27.2" text-anchor="middle" class="key-num" :transform="lying ? 'rotate(90 20 22)' : undefined">{{ state === 'unknown' ? '?' : keyNo }}</text>
    </g>
  </svg>
</template>

<style scoped>
.key-glyph {
  --key-unknown: #69727f;
}
:global(.dark) .key-glyph {
  --key-unknown: #4f5764;
}
.key-fill {
  fill: var(--kc);
}
.key-stroke {
  fill: none;
  stroke: color-mix(in srgb, var(--kc) 70%, black);
  stroke-width: 1.2;
  stroke-linejoin: round;
}
.key-inner {
  fill: none;
  stroke: color-mix(in srgb, black 22%, transparent);
  stroke-width: 1;
}
.key-num {
  font: 800 15px/1 var(--font-sans, system-ui);
  fill: color-mix(in srgb, var(--kc) 25%, #0b0d12);
}
.is-factory .key-fill {
  fill: color-mix(in srgb, var(--kc) 14%, transparent);
}
.is-factory .key-stroke {
  stroke: var(--ink, var(--kc));
  stroke-width: 1.6;
  stroke-dasharray: 3.2 2.4;
}
.is-factory .key-inner {
  stroke: color-mix(in srgb, var(--kc) 45%, transparent);
}
.is-factory .key-num {
  fill: var(--ink, var(--kc));
}
.is-unknown .key-num {
  fill: #e6e9ee;
}
.is-unknown .key-inner {
  stroke: var(--ring);
  stroke-width: 2;
}
.is-checking .key-body {
  opacity: 0.55;
}
.key-halo {
  fill: none;
  stroke: var(--kc);
  stroke-width: 6;
  stroke-linejoin: round;
  opacity: 0;
}
.is-glow .key-halo {
  opacity: 0.35;
}
.is-ghost .key-fill {
  fill: transparent;
}
.is-ghost .key-stroke {
  stroke: color-mix(in srgb, var(--kc) 45%, transparent);
  stroke-dasharray: 1.5 2.5;
}
.is-ghost .key-num,
.is-ghost .key-inner {
  opacity: 0.35;
}
</style>
