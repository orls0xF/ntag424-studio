<script setup lang="ts">
// Key traces: while a key is hovered (chip.hoveredKey), glowing PCB-like traces
// run from that key on the ring to every badge and action it opens, and
// everything else fades back.
//
// Targets are found in the DOM, so any component can take part:
//   data-opens="2"        (space-separated key numbers) the element is opened by key 2
//   data-trace="file:3:read"   optional id (also used to skip the key itself)
//   data-trace-entry="top"     the trace comes in from above (default: from the side)
//   data-trace-entry="well"    the trace ends at the top (or left) edge of the content well
//                              around the element, so it never crosses the content it points at
//   class "cx-dimmable"   the element fades while another key is hovered
//   data-key-anchor="2"   where key 2's traces start (the key on the ring)
// Only elements inside `root` count (dialogs and drawers are left alone).
// A target scrolled out of view in its scroll box (the inspector) gets no
// trace: a small "N more below" badge at the edge of that box says so instead.
// Traces never cross the top bar. Positions are measured on hover and again on
// resize and scroll.
import { nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { ChevronDown, ChevronUp } from '@lucide/vue';
import { chip } from './chipState';

const props = defineProps<{ root: HTMLElement | null }>();

interface Trace {
  d: string;
  end: { x: number; y: number };
  start: { x: number; y: number };
  delay: number;
}
const traces = ref<Trace[]>([]);
/** Targets scrolled out of view, by where they are: shown as small badges at the edge of their scroll box. */
interface Hidden {
  x: number;
  y: number;
  n: number;
  below: boolean;
}
const hidden = ref<Hidden[]>([]);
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
  hidden.value = [];
  if (k === null || !root) {
    traces.value = [];
    return;
  }
  const anchor = root.querySelector(`[data-key-anchor="${k}"]`);
  if (!anchor) {
    traces.value = [];
    return;
  }
  const offView = new Map<Element, { above: number; below: number; rect: DOMRect }>();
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
    // Only what is visible in its scroll box (the inspector, or the chip area) gets a trace.
    const box = el.closest('.overflow-y-auto') ?? el.closest('main');
    const clip = box?.getBoundingClientRect();
    if (clip && (t.bottom < clip.top + 6 || t.top > clip.bottom - 6)) {
      if (box) {
        const o = offView.get(box) ?? { above: 0, below: 0, rect: clip };
        if (t.top > clip.bottom - 6) o.below += 1;
        else o.above += 1;
        offView.set(box, o);
      }
      continue;
    }
    const well = el.dataset.traceEntry === 'well' ? (el.closest('.content, .box')?.getBoundingClientRect() ?? null) : null;
    const ty = t.top + t.height / 2;
    let pts: Pt[];
    if (inspector && t.left >= inspector.left - 1) {
      // Into the inspector: out of the key's right side, down a channel at the panel's edge, then in.
      const sx = (anchor.closest('[data-trace^="key:"]') ?? anchor).getBoundingClientRect().right;
      const xc = inspector.left - 8 - (right % 5) * 3;
      right += 1;
      // Content (the link codes): stop at the edge of its box, so the trace does not cross the text.
      pts = well ? [[sx, ay], [xc, ay], [xc, ty], [well.left, ty]] : [[sx, ay], [xc, ay], [xc, ty], [t.left, ty]];
    } else if (t.right <= region.left + 2) {
      // To the left (the files): out of the bow, along a channel left of the keys, into the badge's right edge.
      const sx = a.left;
      const xc = region.left - 6 - (left % 4) * 2.5;
      left += 1;
      if (well) {
        // Content: come in from above and stop at the top edge of the content well.
        const yt = well.top - 3;
        const tx = t.left + Math.min(t.width / 2, 24);
        pts = [[sx, ay], [xc, ay], [xc, yt], [tx, yt]];
      } else if (el.dataset.traceEntry === 'top') {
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
  hidden.value = [...offView.values()].flatMap((o) => [
    ...(o.above ? [{ x: o.rect.left + 10, y: o.rect.top + 8, n: o.above, below: false }] : []),
    ...(o.below ? [{ x: o.rect.left + 10, y: o.rect.bottom - 30, n: o.below, below: true }] : []),
  ]);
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
  <div v-for="h in hidden" :key="`${h.x}-${h.y}`" class="more" :style="{ '--tc': color, left: h.x + 'px', top: h.y + 'px' }" aria-hidden="true">
    <ChevronDown v-if="h.below" :size="12" :stroke-width="2.6" /><ChevronUp v-else :size="12" :stroke-width="2.6" />
    {{ h.n }} more {{ h.below ? 'below' : 'above' }}
  </div>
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
  /* never over the top bar (h-12) */
  clip-path: inset(48px 0 0 0);
}
.more {
  position: fixed;
  z-index: 31;
  display: inline-flex;
  align-items: center;
  gap: 3px;
  padding: 2px 8px 2px 6px;
  border-radius: 99px;
  font-size: 11px;
  font-weight: 650;
  pointer-events: none;
  color: var(--c-fg);
  background: color-mix(in srgb, var(--tc) 22%, var(--c-surface));
  border: 1px solid var(--tc);
  box-shadow: 0 0 12px -4px var(--tc);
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
