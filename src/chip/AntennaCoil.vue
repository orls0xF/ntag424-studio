<script setup lang="ts">
// The NFC antenna: copper turns around the chip die, with a bridge and two
// leads into the die. While a tag is on the reader the coil glows softly
// (breathing); each time a command is sent (`wave` changes) a bright pulse runs
// along every turn, outer to inner. Reduced motion: a steady glow, no pulse.
//
// Props
//   width, height:  size of the board in px (the coil is drawn in its margin)
//   active:         a tag is in the field
//   wave:           bump it to run a pulse
//   inset?:         distance of the die from the board edge (default 46)
import { computed } from 'vue';

const props = withDefaults(defineProps<{ width: number; height: number; active: boolean; wave: number; inset?: number }>(), { inset: 30 });

const TURNS = 4;
/** First turn's distance from the board edge, and the spacing (tighter when the die sits closer). */
const START = computed(() => (props.inset >= 40 ? 10 : 5));
const STEP = computed(() => (props.inset >= 40 ? 6 : 5));
const turns = computed(() =>
  Array.from({ length: TURNS }, (_, i) => {
    const d = START.value + i * STEP.value;
    return { i, x: d, y: d, w: Math.max(0, props.width - 2 * d), h: Math.max(0, props.height - 2 * d), r: 28 - i * 6 };
  }),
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
      <filter id="coil-blur" x="-10%" y="-10%" width="120%" height="120%">
        <feGaussianBlur stdDeviation="4" />
      </filter>
    </defs>
    <!-- Soft field glow (breathes while a tag is present) -->
    <g class="glow" filter="url(#coil-blur)">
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
    </g>
    <!-- Command pulse -->
    <g v-if="active && wave > 0" :key="wave" class="wave">
      <rect
        v-for="t in turns"
        :key="`w${t.i}`"
        :x="t.x"
        :y="t.y"
        :width="t.w"
        :height="t.h"
        :rx="t.r"
        pathLength="1000"
        :style="{ animationDelay: `${t.i * 70}ms` }"
      />
    </g>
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
  stroke-width: 2.4;
  opacity: var(--coil-idle, 0.3);
  transition: opacity 0.4s ease;
}
.leads .bridge-under {
  stroke: var(--board-bg);
  stroke-width: 7;
  opacity: 1;
}
.leads .pad {
  fill: var(--brass);
  opacity: 0.7;
}
.active .turns rect,
.active .leads path:not(.bridge-under) {
  opacity: 0.62;
}
.glow rect {
  fill: none;
  stroke: var(--coil-hi);
  stroke-width: 5;
  opacity: 0;
}
.active .glow rect {
  animation: breathe 2.8s ease-in-out infinite;
}
.wave rect {
  fill: none;
  stroke: var(--coil-hi);
  stroke-width: 3;
  stroke-linecap: round;
  stroke-dasharray: 60 940;
  stroke-dashoffset: 1000;
  filter: drop-shadow(0 0 4px var(--coil-hi));
  opacity: 0;
  animation: run 1.05s cubic-bezier(0.35, 0, 0.25, 1) forwards;
}
@keyframes breathe {
  0%,
  100% {
    opacity: 0.06;
  }
  50% {
    opacity: 0.26;
  }
}
@keyframes run {
  0% {
    stroke-dashoffset: 1000;
    opacity: 1;
  }
  85% {
    opacity: 1;
  }
  100% {
    stroke-dashoffset: 0;
    opacity: 0;
  }
}
@media (prefers-reduced-motion: reduce) {
  .active .glow rect {
    animation: none;
    opacity: 0.25;
  }
  .wave {
    display: none;
  }
}
</style>
