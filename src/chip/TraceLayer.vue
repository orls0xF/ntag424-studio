<script setup lang="ts">
// Key traces: while a key is hovered (chip.hoveredKey), PCB-like traces run
// from that key on the ring to every badge and action it opens, and everything
// else fades back.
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
// Traces never cross the top bar.
//
// Performance (WKWebView is slow): a hover only draws after a short intent
// delay; all positions are read in one animation frame before anything is
// written, and cached until a resize, a scroll, a tag change or a change of
// the chip's DOM. No filters and no running animations: the glow is a second,
// wider, faint stroke.
import { onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue';
import { ChevronDown, ChevronUp } from '@lucide/vue';
import { chip, present } from './chipState';

const props = defineProps<{ root: HTMLElement | null }>();

interface Trace {
  d: string;
  end: { x: number; y: number };
  start: { x: number; y: number };
}
const traces = shallowRef<Trace[]>([]);
/** Targets scrolled out of view, by where they are: shown as small badges at the edge of their scroll box. */
interface Hidden {
  x: number;
  y: number;
  n: number;
  below: boolean;
}
const hidden = shallowRef<Hidden[]>([]);
const color = ref('var(--c-accent)');
/** Wraps what this layer draws, so its own DOM changes do not invalidate the cache. */
const host = ref<HTMLElement | null>(null);
let hits: Element[] = [];

/** Hover intent: a key must stay under the pointer this long before its traces are drawn. */
const INTENT_MS = 60;

// Rect cache: valid until resize, scroll, tag change or a DOM change in the chip screen.
let rects = new WeakMap<Element, DOMRect>();
let targetsByKey = new Map<number, HTMLElement[]>();
function rectOf(el: Element): DOMRect {
  let r = rects.get(el);
  if (!r) {
    r = el.getBoundingClientRect();
    rects.set(el, r);
  }
  return r;
}
function invalidate() {
  rects = new WeakMap();
  targetsByKey = new Map();
}

function clearHits() {
  for (const el of hits) el.classList.remove('cx-hit');
  hits = [];
  props.root?.removeAttribute('data-tracing');
}

function clearAll() {
  clearHits();
  if (traces.value.length) traces.value = [];
  if (hidden.value.length) hidden.value = [];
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

function targetsOf(root: HTMLElement, k: number): HTMLElement[] {
  let list = targetsByKey.get(k);
  if (!list) {
    list = [...root.querySelectorAll<HTMLElement>('[data-opens]')].filter((el) => (el.dataset.opens ?? '').split(/\s+/).includes(String(k)));
    targetsByKey.set(k, list);
  }
  return list;
}

/** Reads every position it needs (from the cache when it can), then writes classes and traces once. */
function measure() {
  const k = chip.hoveredKey;
  const root = props.root;
  if (k === null || !root) {
    clearAll();
    return;
  }
  const anchor = root.querySelector(`[data-key-anchor="${k}"]`);
  if (!anchor) {
    clearAll();
    return;
  }
  // ---- Reads only (no DOM writes until the end) ----
  const offView = new Map<Element, { above: number; below: number; rect: DOMRect }>();
  const a = rectOf(anchor);
  const ay = a.top + a.height / 2;
  const regionEl = anchor.closest('section');
  const region = regionEl ? rectOf(regionEl) : a;
  const inspectorEl = root.querySelector('[data-inspector]');
  const inspector = inspectorEl ? rectOf(inspectorEl) : null;
  const keyEl = anchor.closest('[data-trace^="key:"]') ?? anchor;
  const targets = targetsOf(root, k);
  const out: Trace[] = [];
  let left = 0;
  let right = 0;
  for (const el of targets) {
    if (el.dataset.trace === `key:${k}`) continue;
    const t = rectOf(el);
    if (!t.width || !t.height) continue;
    // Only what is visible in its scroll box (the inspector, or the chip area) gets a trace.
    const box = el.closest('.overflow-y-auto') ?? el.closest('main');
    const clip = box ? rectOf(box) : null;
    if (box && clip && (t.bottom < clip.top + 6 || t.top > clip.bottom - 6)) {
      const o = offView.get(box) ?? { above: 0, below: 0, rect: clip };
      if (t.top > clip.bottom - 6) o.below += 1;
      else o.above += 1;
      offView.set(box, o);
      continue;
    }
    const wellEl = el.dataset.traceEntry === 'well' ? el.closest('.content, .box') : null;
    const well = wellEl ? rectOf(wellEl) : null;
    const ty = t.top + t.height / 2;
    let pts: Pt[];
    if (inspector && t.left >= inspector.left - 1) {
      // Into the inspector: out of the key's right side, down a channel at the panel's edge, then in.
      const sx = rectOf(keyEl).right;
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
    out.push({ d: chamfered(pts), end: { x: end[0], y: end[1] }, start: { x: pts[0][0], y: pts[0][1] } });
  }
  const more = [...offView.values()].flatMap((o) => [
    ...(o.above ? [{ x: o.rect.left + 10, y: o.rect.top + 8, n: o.above, below: false }] : []),
    ...(o.below ? [{ x: o.rect.left + 10, y: o.rect.bottom - 30, n: o.below, below: true }] : []),
  ]);

  // ---- Writes ----
  clearHits();
  for (const el of targets) {
    el.classList.add('cx-hit');
    hits.push(el);
  }
  root.setAttribute('data-tracing', String(k));
  color.value = `var(--key-${k})`;
  traces.value = out;
  hidden.value = more;
}

let raf = 0;
let intent: ReturnType<typeof setTimeout> | undefined;
function cancel() {
  clearTimeout(intent);
  cancelAnimationFrame(raf);
}
/** Measure in the next frame (coalesced). */
function schedule() {
  cancelAnimationFrame(raf);
  raf = requestAnimationFrame(measure);
}
/** Layout moved (resize, scroll, DOM change): forget the cached rects; redraw if traces are shown. */
function relayout() {
  invalidate();
  if (chip.hoveredKey !== null && hits.length) schedule();
}

watch(
  () => chip.hoveredKey,
  (k) => {
    cancel();
    if (k === null) {
      clearAll();
      return;
    }
    // Measured straight from the timeout (not the next animation frame): reads come
    // before writes anyway, and a paused frame loop can never leave a hover without traces.
    intent = setTimeout(measure, INTENT_MS);
  },
);
watch(present, invalidate);

// Any added/removed node or changed text in the chip screen may move things. Not
// counted: the traces' own nodes, comment placeholders and decorations marked
// data-no-layout (the antenna pulse). Class changes such as .cx-hit are not observed.
function movesLayout(r: MutationRecord): boolean {
  if (host.value?.contains(r.target)) return false;
  if (r.type !== 'childList') return true;
  const nodes = [...r.addedNodes, ...r.removedNodes];
  return nodes.some((n) => n.nodeType !== Node.COMMENT_NODE && !(n instanceof Element && n.hasAttribute('data-no-layout')));
}
const mo = new MutationObserver((records) => {
  if (records.some(movesLayout)) relayout();
});
watch(
  () => props.root,
  (root) => {
    mo.disconnect();
    if (root) mo.observe(root, { childList: true, subtree: true, characterData: true });
    invalidate();
  },
  { immediate: true },
);
onMounted(() => {
  window.addEventListener('resize', relayout, { passive: true });
  window.addEventListener('scroll', relayout, { capture: true, passive: true });
});
onBeforeUnmount(() => {
  window.removeEventListener('resize', relayout);
  window.removeEventListener('scroll', relayout, true);
  mo.disconnect();
  cancel();
  clearHits();
});
</script>

<template>
  <div ref="host" class="contents">
    <svg v-if="traces.length" class="traces" :style="{ '--tc': color }" aria-hidden="true">
      <g v-for="(t, i) in traces" :key="i">
        <path :d="t.d" class="glow" />
        <path :d="t.d" class="core" />
        <circle :cx="t.start.x" :cy="t.start.y" r="2.6" class="via" />
        <circle :cx="t.end.x" :cy="t.end.y" r="3.2" class="pad" />
      </g>
    </svg>
    <div v-for="h in hidden" :key="`${h.x}-${h.y}`" class="more" :style="{ '--tc': color, left: h.x + 'px', top: h.y + 'px' }" aria-hidden="true">
      <ChevronDown v-if="h.below" :size="12" :stroke-width="2.6" /><ChevronUp v-else :size="12" :stroke-width="2.6" />
      {{ h.n }} more {{ h.below ? 'below' : 'above' }}
    </div>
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
}
path {
  fill: none;
  stroke: var(--tc);
  stroke-linejoin: round;
  stroke-linecap: round;
}
/* Glow: a second, wider, faint stroke under the core (no filter). */
.glow {
  stroke-width: 7;
  opacity: calc(var(--trace-glow) * 0.4);
}
.core {
  stroke-width: 1.8;
}
.via {
  fill: var(--board-bg);
  stroke: var(--tc);
  stroke-width: 1.5;
}
.pad {
  fill: var(--tc);
}
</style>
