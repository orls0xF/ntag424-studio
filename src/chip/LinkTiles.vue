<script setup lang="ts">
// A link split into its fixed text and the codes the tag writes at every tap
// (p= hidden tag ID and count, c= signature). Each code is a tile in the colour
// of the key that makes it; when a new reading arrives the tile's characters
// shuffle into the new value. Placeholders (zeros, read inside a session) are
// shown faded with a note.
//
// Props
//   parts:     LinkPart[]   from content.ts splitLink()
//   template?: boolean      the codes are placeholders
//   compact?:  boolean      one line, truncated (drawer preview)
import { computed, onBeforeUnmount, ref, watch } from 'vue';
import type { LinkPart } from './content';
import { CODE_NAMES } from './content';
import { keyColor, keyInk, keyShort } from './keys';

const props = withDefaults(defineProps<{ parts: LinkPart[]; template?: boolean; compact?: boolean }>(), { template: false, compact: false });

const HEX = '0123456789ABCDEF';
const reduce = typeof window !== 'undefined' && window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;

/** Displayed value of each code (scrambles towards the real value). */
const shown = ref<string[]>(props.parts.map((p) => (p.kind === 'code' ? p.value : '')));
const flash = ref(0);
let timer: ReturnType<typeof setInterval> | null = null;

watch(
  () => props.parts.map((p) => (p.kind === 'code' ? p.value : '')).join('|'),
  (now, before) => {
    if (now === before) return;
    const target = props.parts.map((p) => (p.kind === 'code' ? p.value : ''));
    if (reduce || !before) {
      shown.value = target;
      return;
    }
    flash.value += 1;
    let step = 0;
    if (timer) clearInterval(timer);
    timer = setInterval(() => {
      step += 1;
      shown.value = target.map((t) =>
        [...t].map((c, i) => (i < (step * t.length) / 10 ? c : HEX[Math.floor(Math.random() * 16)])).join(''),
      );
      if (step >= 10 && timer) {
        clearInterval(timer);
        timer = null;
        shown.value = target;
      }
    }, 45);
  },
);
onBeforeUnmount(() => timer && clearInterval(timer));

const hasCodes = computed(() => props.parts.some((p) => p.kind === 'code'));

function chunks(v: string): string[] {
  return v.match(/.{1,4}/g) ?? [v];
}
</script>

<template>
  <div class="tiles" :class="{ compact }">
    <template v-for="(p, i) in parts" :key="i">
      <span v-if="p.kind === 'text'" class="txt">{{ p.value }}</span>
      <span
        v-else
        :key="`${i}-${flash}`"
        class="tile cx-dimmable"
        :class="{ tpl: template }"
        :style="p.key !== null ? { '--tc': keyColor(p.key), '--ti': keyInk(p.key), '--hit-color': keyColor(p.key) } : undefined"
        :data-opens="p.key !== null ? String(p.key) : undefined"
        :data-trace="p.code === 'picc' ? 'file:2:picc' : p.code === 'mac' ? 'file:2:mac' : undefined"
        data-trace-entry="well"
        :title="`${CODE_NAMES[p.code].title}${p.key !== null ? ` · made with ${keyShort(p.key)}` : ''}${template ? ' · placeholder: the tag fills it in at each tap' : ''}`"
      >
        <template v-if="compact">{{ shown[i] }}</template>
        <template v-else><template v-for="(c, j) in chunks(shown[i] ?? '')" :key="j"><wbr v-if="j" /><span class="chunk">{{ c }}</span></template></template>
      </span>
    </template>
    <p v-if="hasCodes && !compact" class="legend">
      <template v-for="(p, i) in parts" :key="`l${i}`">
        <span v-if="p.kind === 'code'" class="leg">
          <span class="dot" :style="{ background: p.key !== null ? keyColor(p.key) : 'var(--c-subtle)' }" />
          <b>{{ p.name }}=</b> {{ CODE_NAMES[p.code].title }}<template v-if="p.key !== null">, made with {{ keyShort(p.key) }}</template>
        </span>
      </template>
      <span v-if="template" class="leg text-subtle">Placeholders: the tag fills them in at each tap, but not while a key is unlocked.</span>
    </p>
  </div>
</template>

<style scoped>
.tiles {
  font: 500 12.5px/1.9 var(--font-mono);
  /* a code wraps only between its groups of 4; only the fixed link text may break anywhere */
  word-break: normal;
  overflow-wrap: anywhere;
  color: var(--c-fg);
}
.tiles.compact {
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  word-break: normal;
  line-height: 1.6;
}
.txt {
  color: var(--c-fg);
  overflow-wrap: anywhere;
}
.tile {
  --tc: var(--c-subtle);
  --ti: var(--c-fg);
  display: inline;
  padding: 1px 3px;
  margin: 0 1px;
  border-radius: 5px;
  color: var(--ti);
  background: color-mix(in srgb, var(--tc) 14%, transparent);
  box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--tc) 40%, transparent);
  animation: tile-in 0.5s ease-out;
  -webkit-box-decoration-break: clone;
  box-decoration-break: clone;
}
.tile.tpl {
  opacity: 0.55;
  background: repeating-linear-gradient(135deg, color-mix(in srgb, var(--tc) 10%, transparent) 0 4px, transparent 4px 8px);
}
.chunk {
  white-space: nowrap;
}
.chunk + .chunk {
  margin-left: 0.28em;
}
.legend {
  display: flex;
  flex-wrap: wrap;
  gap: 2px 14px;
  margin-top: 4px;
  font: 400 11.5px/1.5 var(--font-sans);
  color: var(--c-muted);
  word-break: normal;
}
.leg {
  display: inline-flex;
  align-items: center;
  gap: 5px;
}
.leg b {
  font-family: var(--font-mono);
  font-weight: 600;
  color: var(--c-fg);
}
.dot {
  width: 7px;
  height: 7px;
  border-radius: 99px;
}
@keyframes tile-in {
  0% {
    box-shadow: inset 0 0 0 1px var(--tc), 0 0 12px 2px color-mix(in srgb, var(--tc) 60%, transparent);
  }
}
@media (prefers-reduced-motion: reduce) {
  .tile {
    animation: none;
  }
}
</style>
