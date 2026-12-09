<script setup lang="ts">
// Classic hex dump: offset column, 16 bytes per row and an ASCII column
// (8 per row where 16 would not fit, e.g. in the inspector; no ASCII where even that would not).
// Optional ranges are highlighted (e.g. SDM mirror positions) with a legend.
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import { asciiChar, byteHex, hexToBytes, isHex } from '../lib/hex';
import type { HexRange } from '../lib/fileSettings';

const props = withDefaults(defineProps<{ hex: string; baseOffset?: number; ranges?: HexRange[]; maxHeight?: string }>(), {
  baseOffset: 0,
  ranges: () => [],
  maxHeight: '22rem',
});

const TONES: Record<string, string> = {
  sky: 'bg-info-soft text-info',
  violet: 'bg-violet-soft text-violet',
  amber: 'bg-warn-soft text-warn',
  emerald: 'bg-ok-soft text-ok',
  accent: 'bg-accent-soft text-accent',
  danger: 'bg-danger-soft text-danger',
};

const SWATCH: Record<string, string> = {
  sky: 'bg-info',
  violet: 'bg-violet',
  amber: 'bg-warn',
  emerald: 'bg-ok',
  accent: 'bg-accent',
  danger: 'bg-danger',
};

const bytes = computed(() => (isHex(props.hex) ? hexToBytes(props.hex) : new Uint8Array()));
// Row width follows the space there is, so no byte is ever cut off.
const root = ref<HTMLElement | null>(null);
const width = ref(1000);
let ro: ResizeObserver | null = null;
onMounted(() => {
  if (!root.value || typeof ResizeObserver === 'undefined') return;
  ro = new ResizeObserver(([e]) => (width.value = e.contentRect.width));
  ro.observe(root.value);
});
onBeforeUnmount(() => ro?.disconnect());
const perRow = computed(() => (width.value >= 640 ? 16 : 8));
const ascii = computed(() => width.value >= 300);
const rows = computed(() => {
  const out: { offset: number; cells: number[] }[] = [];
  const n = perRow.value;
  for (let i = 0; i < bytes.value.length; i += n) out.push({ offset: props.baseOffset + i, cells: Array.from(bytes.value.slice(i, i + n)) });
  return out;
});
const hover = ref<number | null>(null);

function rangeAt(abs: number): HexRange | undefined {
  return props.ranges.find((r) => abs >= r.start && abs < r.start + r.len);
}
/** A key's or Anyone's colour (the chip's), for tones 'key-N' / 'free'; null for the named tones. */
function toneVars(tone: string): { fill: string; ink: string } | null {
  if (tone === 'free') return { fill: 'var(--access-free)', ink: 'var(--access-free-ink)' };
  const m = /^key-([0-4])$/.exec(tone);
  return m ? { fill: `var(--key-${m[1]})`, ink: `var(--key-${m[1]}-ink)` } : null;
}
function cls(abs: number): string {
  const r = rangeAt(abs);
  const base = r && !toneVars(r.tone) ? (TONES[r.tone] ?? TONES.accent) : '';
  return hover.value === abs ? `${base} outline outline-1 outline-accent` : base;
}
function sty(abs: number): Record<string, string> | undefined {
  const r = rangeAt(abs);
  const v = r ? toneVars(r.tone) : null;
  return v ? { color: v.ink, background: `color-mix(in srgb, ${v.fill} 16%, transparent)` } : undefined;
}
/** Legend label of a key-coloured range: the key's name (a colour alone never stands for a key). */
function who(tone: string): string | null {
  if (tone === 'free') return 'Anyone';
  const m = /^key-([0-4])$/.exec(tone);
  return m ? `Key ${m[1]}` : null;
}
const hoverInfo = computed(() => {
  if (hover.value === null) return null;
  const i = hover.value - props.baseOffset;
  const b = bytes.value[i];
  if (b === undefined) return null;
  const r = rangeAt(hover.value);
  return `Offset ${hover.value} (0x${hover.value.toString(16).toUpperCase()}) · ${byteHex(b)} · ${b}${r ? ` · ${r.name}` : ''}`;
});
</script>

<template>
  <div ref="root" class="rounded-lg border border-line bg-surface-2">
    <div class="overflow-auto px-3 py-2" :style="{ maxHeight }" @mouseleave="hover = null">
      <p v-if="!rows.length" class="py-4 text-center text-muted">No data.</p>
      <table v-else class="font-mono text-[12px] leading-[1.35rem]">
        <tbody>
          <tr v-for="row in rows" :key="row.offset">
            <td class="text-subtle select-none" :class="perRow === 16 ? 'pr-4' : 'pr-3'">{{ row.offset.toString(16).toUpperCase().padStart(4, '0') }}</td>
            <td class="whitespace-nowrap" :class="ascii ? (perRow === 16 ? 'pr-4' : 'pr-2') : ''">
              <span
                v-for="(b, i) in row.cells"
                :key="i"
                class="inline-block rounded-sm text-center"
                :class="[cls(row.offset + i), i === 8 ? 'ml-2' : '', perRow === 16 ? 'w-[1.6rem]' : 'w-[1.35rem]']"
                :style="sty(row.offset + i)"
                @mouseenter="hover = row.offset + i"
              >{{ byteHex(b) }}</span>
            </td>
            <td v-if="ascii" class="border-l border-line whitespace-pre text-muted" :class="perRow === 16 ? 'pl-3' : 'pl-2'">
              <span
                v-for="(b, i) in row.cells"
                :key="i"
                class="inline-block w-[0.62rem] text-center"
                :class="cls(row.offset + i)"
                :style="sty(row.offset + i)"
                @mouseenter="hover = row.offset + i"
              >{{ asciiChar(b) }}</span>
            </td>
          </tr>
        </tbody>
      </table>
    </div>
    <div class="flex min-h-8 flex-wrap items-center justify-between gap-2 border-t border-line px-3 py-1.5 text-xs text-muted">
      <div class="flex flex-wrap items-center gap-2">
        <span v-for="r in ranges" :key="r.name + r.start" class="inline-flex items-center gap-1.5">
          <span v-if="toneVars(r.tone)" class="vbadge" :style="{ '--bc': toneVars(r.tone)!.fill, '--bi': toneVars(r.tone)!.ink }">{{ who(r.tone) }}</span>
          <span v-else class="inline-block size-2.5 rounded-sm" :class="SWATCH[r.tone] ?? SWATCH.accent" />
          {{ r.name }} <span class="mono text-subtle">@{{ r.start }}+{{ r.len }}</span>
        </span>
      </div>
      <span class="mono">{{ hoverInfo ?? `${bytes.length} bytes` }}</span>
    </div>
  </div>
</template>
