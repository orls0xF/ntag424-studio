<script setup lang="ts">
// Key traces: while a key is hovered (chip.hoveredKey), glowing PCB-like traces
// run from that key on the ring to every badge and action it opens, and
// everything else fades back.
//
// Targets are found in the DOM, so any component can take part:
//   data-opens="2"        (space-separated key numbers) the element is opened by key 2
//   data-trace="file:3:read"   optional id (also used to skip the key itself)
//   data-trace-entry="top"     the trace comes in from above (default: from the side)
//   class "cx-dimmable"   the element fades while another key is hovered
//   data-key-anchor="2"   where key 2's traces start (the key on the ring)
// Only elements inside `root` count (dialogs and drawers are left alone).
// Positions are measured on hover and again on resize and scroll.
import { nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { chip } from './chipState';

const props = defineProps<{ root: HTMLElement | null }>();

interface Trace {
  d: string;
  end: { x: number; y: number };
  start: { x: number; y: number };
  delay: number;
}
const traces = ref<Trace[]>([]);
const color = ref('var(--c-accent)');
let hits: Element[] = [];

function clearHits() {
  for (const el of hits) el.classList.remove('cx-hit');
  hits = [];
  props.root?.removeAttribute('data-tracing');
}

const R = 7;

type Pt = [number, number];

/** An orthogonal polyline with its corners cut at 45° (PCB style). */
function chamfered(pts: Pt[]): string {
  const clean = pts.filter((p, i) => i === 0 || Math.abs(p[0] - pts[i - 1][0]) + Math.abs(p[1] - pts[i - 1][1]) > 0.5);
  let d = `M${clean[0][0]} ${clean[0][1]}`;
  for (let i = 1; i < clean.length; i++) {
    const [x, y] = clean[i];
    if (i === clean.length - 1) {
      d += ` L${x} ${y}`;
      break;
    }
    const [px, py] = clean[i - 1];
    const [nx, ny] = clean[i + 1];
    const lin = Math.hypot(x - px, y - py);
    const lout = Math.hypot(nx - x, ny - y);
    const r = Math.min(R, lin / 2, lout / 2);
    const ax = x - ((x - px) / (lin || 1)) * r;
    const ay = y - ((y - py) / (lin || 1)) * r;
    const bx = x + ((nx - x) / (lout || 1)) * r;
    const by = y + ((ny - y) / (lout || 1)) * r;
    d += ` L${ax} ${ay} L${bx} ${by}`;
  }
  return d;
}

function measure() {
  const k = chip.hoveredKey;
  const root = props.root;
  clearHits();
  if (k === null || !root) {
    traces.value = [];
    return;
  }
  const anchor = root.querySelector(`[data-key-anchor="${k}"]`);
  if (!anchor) {
    traces.value = [];
    return;
  }
  root.setAttribute('data-tracing', String(k));
  color.value = `var(--key-${k})`;
  const a = anchor.getBoundingClientRect();
  const ay = a.top + a.height / 2;
  const region = anchor.closest('section')?.getBoundingClientRect() ?? a;
  const inspector = root.querySelector('[data-inspector]')?.getBoundingClientRect() ?? null;
  const targets = [...root.querySelectorAll<HTMLElement>('[data-opens]')].filter((el) => (el.dataset.opens ?? '').split(/\s+/).includes(String(k)));
  const out: Trace[] = [];
  let left = 0;
  let right = 0;
  let i = 0;
  for (const el of targets) {
    el.classList.add('cx-hit');
    hits.push(el);
    if (el.dataset.trace === `key:${k}`) continue;
    const t = el.getBoundingClientRect();
    if (!t.width || !t.height) continue;
    if (t.bottom < 0 || t.top > window.innerHeight) continue;
    const ty = t.top + t.height / 2;
    let pts: Pt[];
    if (inspector && t.left >= inspector.left - 1) {
      // Into the inspector: out of the key's right side, down a channel at the panel's edge, then in.
      const sx = (anchor.closest('[data-trace^="key:"]') ?? anchor).getBoundingClientRect().right;
      const xc = inspector.left - 8 - (right % 5) * 3;
      right += 1;
      pts = [[sx, ay], [xc, ay], [xc, ty], [t.left, ty]];
    } else if (t.right <= region.left + 2) {
      // To the left (the files): out of the bow, along a channel left of the keys, into the badge's right edge.
      const sx = a.left;
      const xc = region.left - 6 - (left % 4) * 2.5;
      left += 1;
      if (el.dataset.traceEntry === 'top') {
        // Badges in a row: come in from above, so the trace does not cross their neighbours.
        const yt = t.top - 5 - (left % 3) * 1.5;
        const tx = t.left + t.width / 2;
        pts = [[sx, ay], [xc, ay], [xc, yt], [tx, yt], [tx, t.top]];
      } else {
        pts = [[sx, ay], [xc, ay], [xc, ty], [t.right, ty]];
      }
    } else {
      // Above or below in the same column (tap counter, chip settings): around the left of the keys.
      const sx = a.left;
      const xc = region.left - 6 - (left % 4) * 2.5;
      left += 1;
      const above = t.bottom <= region.top;
      const yb = above ? t.bottom + 8 : t.top - 8;
      const tx = Math.max(t.left + 10, Math.min(t.right - 10, region.left + 24));
      pts = [[sx, ay], [xc, ay], [xc, yb], [tx, yb], [tx, above ? t.bottom : t.top]];
    }
    const end = pts[pts.length - 1];
    out.push({ d: chamfered(pts), end: { x: end[0], y: end[1] }, start: { x: pts[0][0], y: pts[0][1] }, delay: i * 35 });
    i += 1;
  }
  traces.value = out;
}

let raf = 0;
function schedule() {
  cancelAnimationFrame(raf);
  raf = requestAnimationFrame(measure);
}

watch(
  () => chip.hoveredKey,
  async () => {
    await nextTick();
    schedule();
  },
);
onMounted(() => {
  window.addEventListener('resize', schedule);
  window.addEventListener('scroll', schedule, true);
});
onBeforeUnmount(() => {
  window.removeEventListener('resize', schedule);
  window.removeEventListener('scroll', schedule, true);
  cancelAnimationFrame(raf);
  clearHits();
});
</script>

<template>
  <svg v-if="traces.length" class="traces" :style="{ '--tc': color }" aria-hidden="true">
    <defs>
      <filter id="trace-glow" x="-20%" y="-20%" width="140%" height="140%">
        <feGaussianBlur stdDeviation="3" />
      </filter>
    </defs>
    <g v-for="(t, i) in traces" :key="`${i}-${t.d}`" :style="{ '--delay': t.delay + 'ms' }">
      <path :d="t.d" class="glow" filter="url(#trace-glow)" pathLength="1" />
      <path :d="t.d" class="core" pathLength="1" />
      <path :d="t.d" class="flow" />
      <circle :cx="t.start.x" :cy="t.start.y" r="2.6" class="via" />
      <circle :cx="t.end.x" :cy="t.end.y" r="3.2" class="pad" />
    </g>
  </svg>
</template>

<style scoped>
.traces {
  position: fixed;
  inset: 0;
  width: 100vw;
  height: 100vh;
  pointer-events: none;
  z-index: 30;
  overflow: visible;
}
path {
  fill: none;
  stroke-linejoin: round;
  stroke-linecap: round;
}
.glow {
  stroke: var(--tc);
  stroke-width: 6;
  opacity: var(--trace-glow);
  stroke-dasharray: 1;
  stroke-dashoffset: 1;
  animation: draw 0.42s ease-out var(--delay) forwards;
}
.core {
  stroke: var(--tc);
  stroke-width: 1.8;
  stroke-dasharray: 1;
  stroke-dashoffset: 1;
  animation: draw 0.42s ease-out var(--delay) forwards;
}
.flow {
  stroke: white;
  stroke-width: 1.4;
  stroke-dasharray: 2 14;
  opacity: 0;
  animation:
    appear 0.2s ease-out calc(var(--delay) + 0.4s) forwards,
    flow 0.9s linear infinite;
  mix-blend-mode: overlay;
}
.via {
  fill: var(--board-bg);
  stroke: var(--tc);
  stroke-width: 1.5;
}
.pad {
  fill: var(--tc);
  opacity: 0;
  filter: drop-shadow(0 0 4px var(--tc));
  animation: appear 0.2s ease-out calc(var(--delay) + 0.35s) forwards;
}
@keyframes draw {
  to {
    stroke-dashoffset: 0;
  }
}
@keyframes appear {
  to {
    opacity: 1;
  }
}
@keyframes flow {
  to {
    stroke-dashoffset: -16;
  }
}
@media (prefers-reduced-motion: reduce) {
  .glow,
  .core {
    animation: none;
    stroke-dashoffset: 0;
  }
  .flow {
    display: none;
  }
  .pad {
    animation: none;
    opacity: 1;
  }
}
</style>
