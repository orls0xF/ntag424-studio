<script setup lang="ts">
// The copper of the chip drawing: one trace per real relation, from a key's
// contact (the key row, data-key-pad="N") to every pad that key grants
// (data-wire="N": the R / W / RW / C pads of the files, the SDM PICC / MAC pads,
// the tap counter's read pad, the chip settings' change pad). Nothing else is
// drawn: no trace means no relation.
//
// Routing: every key has its own vertical lane in the gutter between the files
// and the keys column (Key 0 nearest the files); a trace leaves its key row to
// the left, runs along its lane and turns into each pad horizontally, PCB
// style (orthogonal, 45° chamfers at the lane's ends). Where a trace crosses
// another key's lane, a thin board-coloured halo under it leaves a gap.
//
// The traces are always drawn, faint. Pointing at a key (chip.hoveredKey, set
// on the screen root as data-tracing by TraceLayer.vue) brightens its traces
// and dims the others: CSS opacity only (see .cx-wire in chip.css).
//
// Performance: positions are read only when the layout changes (a resize of
// the board or of any region, drawer or key row, a new tag, new rules), all
// reads in one animation frame before the single write; never on mouse move.
// The SVG lives inside the board, so scrolling moves it with the drawing.
//
// Props
//   board:   the board element (positions are relative to it)
//   width, height:  size of the board in px
import { onBeforeUnmount, onMounted, shallowRef, watch } from 'vue';
import { activeKey, present, summary } from './chipState';
import { FILE_NUMBERS } from '../state/summary';
import { KEY_NUMBERS, type KeyNo } from './keys';

const props = defineProps<{ board: HTMLElement | null; width: number; height: number }>();

interface Wire {
  k: KeyNo;
  /** The lane with its two outermost branches (chamfered corners). */
  main: string;
  /** The branches in between (straight, from the lane to the pad). */
  taps: string[];
}
const wires = shallowRef<Wire[]>([]);

/** Distance between two lanes, and the chamfer at the lane's corners. */
const LANE = 7;
const R = 5;

type Pt = [number, number];

/** An orthogonal polyline with its corners cut at 45°. */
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
    d += ` L${x - ((x - px) / (lin || 1)) * r} ${y - ((y - py) / (lin || 1)) * r} L${x + ((nx - x) / (lout || 1)) * r} ${y + ((ny - y) / (lout || 1)) * r}`;
  }
  return d;
}

const r1 = (v: number) => Math.round(v * 2) / 2;

function measure() {
  raf = 0;
  const board = props.board;
  if (!board) return;
  // ---- Reads ----
  const b = board.getBoundingClientRect();
  const files = board.querySelector('[data-col="files"]')?.getBoundingClientRect();
  const side = board.querySelector('[data-col="side"]')?.getBoundingClientRect();
  if (!files || !side || !files.width || !side.width) {
    if (wires.value.length) wires.value = [];
    return;
  }
  const keyRows = new Map<KeyNo, DOMRect>();
  for (const el of board.querySelectorAll<HTMLElement>('[data-key-pad]')) {
    keyRows.set(Number(el.dataset.keyPad) as KeyNo, el.getBoundingClientRect());
  }
  const pads: { k: KeyNo; r: DOMRect }[] = [];
  for (const el of board.querySelectorAll<HTMLElement>('[data-wire]')) {
    const r = el.getBoundingClientRect();
    if (r.width && r.height) pads.push({ k: Number(el.dataset.wire) as KeyNo, r });
  }

  // ---- Routing (no DOM access) ----
  const gl = files.right - b.left;
  const gr = side.left - b.left;
  const mid = (gl + gr) / 2;
  const out: Wire[] = [];
  for (const k of KEY_NUMBERS) {
    const row = keyRows.get(k);
    const mine = pads.filter((p) => p.k === k);
    if (!row || !mine.length) continue;
    const lx = r1(mid + (k - 2) * LANE);
    // Each branch: the pad edge that faces the lane, at the pad's middle.
    const branches: Pt[] = [[r1(row.left - b.left), r1(row.top + row.height / 2 - b.top)]];
    for (const { r } of mine) {
      const cx = r.left + r.width / 2 - b.left;
      branches.push([r1(cx < lx ? r.right - b.left : r.left - b.left), r1(r.top + r.height / 2 - b.top)]);
    }
    branches.sort((p, q) => p[1] - q[1]);
    const first = branches[0];
    const last = branches[branches.length - 1];
    out.push({
      k,
      main: chamfered([first, [lx, first[1]], [lx, last[1]], last]),
      taps: branches.slice(1, -1).map(([x, y]) => `M${lx} ${y} H${x}`),
    });
  }
  // ---- Write ---- (Key 0, which has the most branches, drawn last: on top at crossings)
  wires.value = out.reverse();
}

let raf = 0;
/** Re-route in the next frame (coalesced). */
function schedule() {
  if (!raf) raf = requestAnimationFrame(measure);
}

// Layout changes: the board, the regions, drawers and key rows changing size.
const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(schedule) : null;
function observeAll() {
  const board = props.board;
  if (!ro || !board) return;
  ro.disconnect();
  ro.observe(board);
  for (const el of board.querySelectorAll('section, article, [data-key-pad], [data-col]')) ro.observe(el);
}
watch(() => props.board, observeAll);
onMounted(() => {
  observeAll();
  schedule();
  void document.fonts?.ready.then(schedule);
});
// New tag or new rules: pads appear, move or change key (after the DOM update).
watch(
  () => [present.value, activeKey.value, ...FILE_NUMBERS.map((n) => summary.files[n].settings)],
  () => {
    observeAll();
    schedule();
  },
  { flush: 'post' },
);
onBeforeUnmount(() => {
  ro?.disconnect();
  if (raf) cancelAnimationFrame(raf);
});
</script>

<template>
  <svg v-if="wires.length" class="wires" :width="width" :height="height" aria-hidden="true">
    <g v-for="w in wires" :key="w.k" class="cx-wire" :data-k="w.k" :style="{ '--tc': `var(--key-${w.k})` }">
      <path :d="w.main" class="halo" />
      <path v-for="(t, i) in w.taps" :key="`h${i}`" :d="t" class="halo" />
      <path :d="w.main" class="core" />
      <path v-for="(t, i) in w.taps" :key="`c${i}`" :d="t" class="core" />
    </g>
  </svg>
</template>

<style scoped>
.wires {
  position: absolute;
  left: 0;
  top: 0;
  pointer-events: none;
  z-index: 2;
  overflow: visible;
}
path {
  fill: none;
  stroke-linejoin: round;
  stroke-linecap: butt;
}
.halo {
  stroke: var(--wire-halo);
  stroke-width: 5;
}
.core {
  stroke: var(--tc);
  stroke-width: 1.6;
}
</style>
