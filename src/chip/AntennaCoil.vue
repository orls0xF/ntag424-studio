<script setup lang="ts">
// The NFC antenna: three thin copper turns around the chip, with a bridge and two leads
// into the chip's antenna pins LA and LB. While a tag is on the reader the coil is brighter, with a
// static faint glow (a wider stroke, no filter); each time a command is sent
// (`wave` changes) the turns flash once (a short opacity pulse on its own
// layer). Reduced motion: no pulse.
//
// Props
//   width, height:  size of the board in px (the coil is drawn in its margin)
//   active:         a tag is in the field
//   wave:           bump it to run a pulse
//   inset?:         distance of the die from the board edge (default 46)
import { computed, ref, watch } from 'vue';

const props = withDefaults(defineProps<{ width: number; height: number; active: boolean; wave: number; inset?: number }>(), { inset: 30 });

const TURNS = 3;
/** First turn's distance from the board edge, and the spacing (tighter when the die sits closer). */
const START = computed(() => (props.inset >= 28 ? 6 : 4));
const STEP = computed(() => (props.inset >= 28 ? 5 : 4));
const turns = computed(() =>
  Array.from({ length: TURNS }, (_, i) => {
    const d = START.value + i * STEP.value;
    return { i, x: d, y: d, w: Math.max(0, props.width - 2 * d), h: Math.max(0, props.height - 2 * d), r: 20 - i * 4 };
  }),
);
/** The pulse on each command: a separate svg, only mounted while it runs (opacity animation, composited). */
const pulse = ref(0);
const reduced = typeof window !== 'undefined' && window.matchMedia?.('(prefers-reduced-motion: reduce)');
watch(
  () => props.wave,
  (w) => {
    if (!props.active || w <= 0 || (reduced && reduced.matches)) return;
    pulse.value = w;
  },
);
/** Leads from the inner turn into the die, and the bridge from the outer turn across the others. */
const leads = computed(() => {
  const inner = START.value + (TURNS - 1) * STEP.value;
  const x = Math.min(170, props.width * 0.18);
  const yIn = props.height - inner;
  const yDie = props.height - props.inset + 2;
  return {
    a: `M${x} ${yIn} V${yDie}`,
    b: `M${x + 14} ${props.height - START.value - 1} V${props.height - inner + 6} Q${x + 14} ${yDie - 2} ${x + 22} ${yDie - 2} H${x + 30} V${yDie}`,
    padA: { x: x - 4, y: yDie - 1 },
    padB: { x: x + 26, y: yDie - 1 },
  };
});
</script>

<template>
  <svg class="coil" :class="{ active }" :width="width" :height="height" :viewBox="`0 0 ${width} ${height}`" aria-hidden="true">
    <defs>
      <linearGradient id="coil-grad" x1="0" y1="0" x2="1" y2="1">
        <stop offset="0" style="stop-color: var(--coil-hi)" />
        <stop offset="0.5" style="stop-color: var(--coil)" />
        <stop offset="1" style="stop-color: var(--coil-hi)" />
      </linearGradient>
    </defs>
    <!-- Field glow while a tag is present: a wide faint stroke, static -->
    <g v-if="active" class="glow">
      <rect v-for="t in turns" :key="`g${t.i}`" :x="t.x" :y="t.y" :width="t.w" :height="t.h" :rx="t.r" />
    </g>
    <!-- Copper turns -->
    <g class="turns">
      <rect v-for="t in turns" :key="t.i" :x="t.x" :y="t.y" :width="t.w" :height="t.h" :rx="t.r" />
    </g>
    <!-- Bridge and leads into the die -->
    <g class="leads">
      <path :d="leads.a" />
      <path :d="leads.b" class="bridge-under" />
      <path :d="leads.b" />
      <rect :x="leads.padA.x" :y="leads.padA.y" width="8" height="5" rx="1" class="pad" />
      <rect :x="leads.padB.x" :y="leads.padB.y" width="8" height="5" rx="1" class="pad" />
      <!-- The chip's antenna pins -->
      <text :x="leads.padA.x - 3" :y="leads.padA.y + 5" class="pin" text-anchor="end">LA</text>
      <text :x="leads.padB.x + 11" :y="leads.padB.y + 5" class="pin" text-anchor="start">LB</text>
    </g>
  </svg>
  <!-- Command pulse: one short flash of the turns -->
  <svg
    v-if="active && pulse"
    :key="pulse"
    class="coil pulse"
    data-no-layout
    :width="width"
    :height="height"
    :viewBox="`0 0 ${width} ${height}`"
    aria-hidden="true"
    @animationend="pulse = 0"
  >
    <rect v-for="t in turns" :key="`p${t.i}`" :x="t.x" :y="t.y" :width="t.w" :height="t.h" :rx="t.r" />
  </svg>
</template>
<style scoped>
.coil {
  position: absolute;
  inset: 0;
  pointer-events: none;
}
.turns rect,
.leads path {
  fill: none;
  stroke: url(#coil-grad);
  stroke-width: 1.5;
  opacity: var(--coil-idle, 0.3);
}
.leads .bridge-under {
  stroke: var(--board-bg);
  stroke-width: 5;
  opacity: 1;
}
.leads .pad {
  fill: var(--brass);
  opacity: 0.7;
}
.leads .pin {
  font: 700 8px/1 var(--font-mono);
  letter-spacing: 0.05em;
  fill: var(--caption);
}
.active .turns rect,
.active .leads path:not(.bridge-under) {
  opacity: 0.62;
}
.glow rect {
  fill: none;
  stroke: var(--coil-hi);
  stroke-width: 4;
  opacity: 0.08;
}
.pulse {
  opacity: 0;
  will-change: opacity;
  animation: pulse 0.5s ease-out;
}
.pulse rect {
  fill: none;
  stroke: var(--coil-hi);
  stroke-width: 2;
}
@keyframes pulse {
  30% {
    opacity: 0.85;
  }
  100% {
    opacity: 0;
  }
}
@media (prefers-reduced-motion: reduce) {
  .pulse {
    display: none;
  }
}
</style>
