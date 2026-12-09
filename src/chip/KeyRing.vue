<script setup lang="ts">
// The five key slots, one row each: a bar in the key's colour, the key drawn
// lying down (KeyGlyph: solid = own key, dashed = factory key, grey with "?" =
// unknown), "Key N" (Key 0 with a small "master" tag) and what is known about
// it: factory, own, unknown, checking. The unlocked key (one at a time: the
// chip works with a single key per session) is tinted with its colour, its
// drawing glows and it says "unlocked".
// Each row's left edge is that key's contact (data-key-pad="N"), where its
// copper traces start (BoardTraces.vue). Pointing at a row lights its traces
// (chip.hoveredKey); clicking it selects it for the inspector.
// Keyboard: Tab reaches the list, the arrow keys (and Home / End) move between
// the keys, Enter or Space selects one; a focused key lights its traces too.
import { computed, ref } from 'vue';
import { TriangleAlert } from '@lucide/vue';
import { app } from '../state/app';
import { activeKey, chip, hoverKey, keyOpens, keyStates, present, select, KEY_NUMBERS, type KeyNo } from './chipState';
import { keyInk } from './keys';
import KeyGlyph from './KeyGlyph.vue';

const GLYPH = 58; // key length in px (drawn lying down: 58 × 23)

const states = computed(() => keyStates.value);

function stateText(n: KeyNo): string {
  if (activeKey.value === n) return 'unlocked';
  const s = states.value[n];
  return s === 'factory' ? 'factory' : s === 'custom' ? 'own' : s === 'checking' ? 'checking…' : 'unknown';
}

/** Full name for screen readers: "Key 2: own, unlocked, opens 3". */
function ariaLabel(n: KeyNo): string {
  const parts = [`Key ${n}${n === 0 ? ' (master)' : ''}: ${stateText(n)}`];
  if (present.value) parts.push(`opens ${keyOpens.value[n].length}`);
  return parts.join(', ');
}

// Roving focus: one key is in the Tab order (the selected one, else the unlocked one, else key 0).
const keyEls = ref<HTMLButtonElement[]>([]);
const tabKey = computed<KeyNo>(() => {
  const sel = chip.selected?.startsWith('key:') ? (Number(chip.selected.slice(4)) as KeyNo) : null;
  return sel ?? activeKey.value ?? 0;
});
function onKeydown(e: KeyboardEvent, n: KeyNo) {
  let next: number | null = null;
  if (e.key === 'ArrowDown' || e.key === 'ArrowRight') next = (n + 1) % 5;
  else if (e.key === 'ArrowUp' || e.key === 'ArrowLeft') next = (n + 4) % 5;
  else if (e.key === 'Home') next = 0;
  else if (e.key === 'End') next = 4;
  if (next === null) return;
  e.preventDefault();
  keyEls.value[next]?.focus();
}
</script>

<template>
  <div class="rows" :class="{ off: !present }" role="group" aria-label="Keys 0 to 4">
    <button
      v-for="n in KEY_NUMBERS"
      :key="n"
      :ref="(el) => { if (el) keyEls[n] = el as HTMLButtonElement; }"
      type="button"
      :tabindex="n === tabKey ? 0 : -1"
      class="key cx-dimmable"
      :class="{ selected: chip.selected === `key:${n}` && (present || app.swapping), unlocked: activeKey === n, [`st-${states[n]}`]: true }"
      :style="{ '--kc': `var(--key-${n})`, '--ki': keyInk(n) }"
      :data-opens="String(n)"
      :data-trace="`key:${n}`"
      :data-key-pad="n"
      :aria-pressed="chip.selected === `key:${n}`"
      :aria-label="ariaLabel(n)"
      @click.stop="select(`key:${n}`)"
      @keydown="onKeydown($event, n)"
      @mouseenter="hoverKey(n)"
      @mouseleave="hoverKey(null)"
      @focus="hoverKey(n)"
      @blur="hoverKey(null)"
    >
      <span class="bar" aria-hidden="true" />
      <span class="glyph" aria-hidden="true">
        <KeyGlyph :key-no="n" :state="states[n]" :height="GLYPH" :glow="activeKey === n || chip.hoveredKey === n" lying />
      </span>
      <span class="text">
        <span class="line">
          <span class="name">Key {{ n }}</span>
          <span v-if="n === 0" class="master">master</span>
        </span>
        <span class="line">
          <span class="state">{{ stateText(n) }}</span>
          <TriangleAlert v-if="n === 0 && states[n] === 'factory' && activeKey !== n" :size="10" :stroke-width="2.6" class="warn" aria-hidden="true" />
        </span>
      </span>
    </button>
  </div>
</template>

<style scoped>
.rows {
  display: flex;
  flex-direction: column;
  gap: 3px;
}
.key {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 40px;
  padding: 0 8px 0 0;
  border-radius: 6px;
  border: 1px solid var(--region-border);
  background: var(--drawer-bg);
  cursor: pointer;
  outline: none;
  white-space: nowrap;
  text-align: left;
  transition: border-color 0.15s;
}
.key:hover {
  border-color: color-mix(in srgb, var(--kc) 60%, transparent);
}
.key:focus-visible {
  box-shadow: 0 0 0 2px var(--c-ring);
}
.key.selected {
  border-color: var(--region-selected);
  box-shadow: 0 0 0 1px var(--region-selected);
}
/* The key's colour bar: also its contact, where its traces start. */
.bar {
  align-self: stretch;
  width: 5px;
  margin-left: -1px;
  border-radius: 5px 0 0 5px;
  background: var(--kc);
}
/* The key lying down, bow on the left (KeyGlyph is drawn upright, 40:100). */
.glyph {
  position: relative;
  flex-shrink: 0;
  width: 58px;
  height: 24px;
  transition: transform 0.2s ease;
  transform-origin: 8px 50%;
}
.glyph > :deep(svg) {
  position: absolute;
  left: 50%;
  top: 50%;
  transform: translate(-50%, -50%) rotate(-90deg);
}
.key:hover .glyph {
  transform: rotate(-6deg);
}
.text {
  display: flex;
  min-width: 0;
  flex-direction: column;
  line-height: 1.2;
}
.line {
  display: flex;
  align-items: center;
  gap: 5px;
}
.name {
  font-size: 12px;
  font-weight: 650;
  color: var(--ki);
}
.master {
  padding: 0 4px;
  border-radius: 3px;
  font-size: 9.5px;
  font-weight: 650;
  line-height: 13px;
  color: var(--c-muted);
  border: 1px solid var(--region-border-hover);
}
.state {
  font-size: 10.5px;
  color: var(--c-subtle);
}
.st-custom .state {
  color: var(--c-fg);
}
.warn {
  color: var(--c-warn);
}
/* The unlocked key: tinted with its colour, its drawing glows. */
.key.unlocked {
  background: color-mix(in srgb, var(--kc) 16%, var(--drawer-bg));
  border-color: var(--kc);
}
.key.unlocked .state {
  color: var(--ki);
  font-weight: 700;
}
.rows.off .state {
  opacity: 0.5;
}
@media (prefers-reduced-motion: reduce) {
  .glyph {
    transition: none;
  }
}
</style>
