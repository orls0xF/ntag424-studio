<script setup lang="ts">
// The five keys on a ring, under the chip's keyhole.
//   factory key   dashed outline + "factory"
//   your own key  solid + "yours"
//   not checked   grey with "?" + "not checked"
// The unlocked key (one at a time: the chip works with a single key per
// session) slides into the keyhole and glows; its place on the ring keeps a
// faint outline. Pointing at a key draws the traces to everything it opens
// (chip.hoveredKey); clicking it selects it for the inspector.
// Each key on the ring carries data-key-anchor="N" (where its traces start).
// Keyboard: Tab reaches the ring, the arrow keys (and Home / End) move between
// the keys, Enter or Space selects one; a focused key shows its traces too.
import { computed, ref } from 'vue';
import { TriangleAlert } from '@lucide/vue';
import { activeKey, chip, hoverKey, keyOpens, keyStates, present, select, KEY_NUMBERS, type KeyNo } from './chipState';
import { keyInk, keyShort } from './keys';
import KeyGlyph from './KeyGlyph.vue';

const GLYPH = 68; // key length in px (drawn lying down)
const states = computed(() => keyStates.value);

function stateText(n: KeyNo): string {
  if (activeKey.value === n) return 'in the lock';
  const s = states.value[n];
  return s === 'factory' ? 'factory' : s === 'custom' ? 'yours' : s === 'checking' ? 'checking…' : 'not checked';
}

/** Full name for screen readers: "Key 2: your own key, unlocked, opens 3 things on this tag". */
function ariaLabel(n: KeyNo): string {
  const s = states.value[n];
  const what = s === 'factory' ? 'factory key' : s === 'custom' ? 'your own key' : s === 'checking' ? 'being checked' : 'not checked';
  const uses = keyOpens.value[n].length;
  const parts = [`${n === 0 ? 'Master key (key 0)' : keyShort(n)}: ${what}`];
  if (activeKey.value === n) parts.push('unlocked');
  if (present.value) parts.push(uses ? `opens ${uses} ${uses === 1 ? 'thing' : 'things'} on this tag` : 'opens nothing on this tag');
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
  <div>
    <!-- Keyhole -->
    <div class="hole-row" :class="{ on: activeKey !== null }" role="status" aria-live="polite" :style="activeKey !== null ? { '--kc': `var(--key-${activeKey})` } : undefined">
      <div class="slot">
        <Transition name="insert">
          <div v-if="activeKey !== null" :key="activeKey" class="inserted">
            <span class="lying"><KeyGlyph :key-no="activeKey" state="custom" :height="GLYPH" glow lying /></span>
          </div>
        </Transition>
        <svg class="plate" viewBox="0 0 40 40" width="38" height="38" aria-hidden="true">
          <circle cx="20" cy="20" r="18" class="plate-ring" />
          <path d="M20 10a5 5 0 0 0-2.6 9.3L15.5 30h9l-1.9-10.7A5 5 0 0 0 20 10z" class="hole" />
        </svg>
      </div>
      <div class="min-w-0 leading-tight">
        <p class="text-[12px] font-semibold" :style="activeKey !== null ? { color: keyInk(activeKey) } : undefined">
          {{ activeKey === null ? 'Locked' : activeKey === 0 ? 'Master key' : keyShort(activeKey) }}
        </p>
        <p class="text-[10.5px] text-subtle">{{ activeKey !== null ? 'unlocked' : 'no key in use' }}</p>
        <p class="text-[10.5px] text-subtle">one at a time</p>
      </div>
    </div>

    <!-- Ring -->
    <div class="rack" :class="{ off: !present }" role="group" aria-label="The tag's five keys. Use the arrow keys to move between them.">
      <span class="rail" aria-hidden="true" />
      <button
        v-for="n in KEY_NUMBERS"
        :key="n"
        :ref="(el) => { if (el) keyEls[n] = el as HTMLButtonElement; }"
        type="button"
        :tabindex="n === tabKey ? 0 : -1"
        class="key cx-dimmable"
        :class="{ selected: chip.selected === `key:${n}`, hovered: chip.hoveredKey === n }"
        :style="{ '--hit-color': `var(--key-${n})` }"
        :data-opens="String(n)"
        :data-trace="`key:${n}`"
        :aria-pressed="chip.selected === `key:${n}`"
        :aria-label="ariaLabel(n)"
        @click.stop="select(`key:${n}`)"
        @keydown="onKeydown($event, n)"
        @mouseenter="hoverKey(n)"
        @mouseleave="hoverKey(null)"
        @focus="hoverKey(n)"
        @blur="hoverKey(null)"
      >
        <span class="glyph" :data-key-anchor="n">
          <span class="lying"><KeyGlyph :key-no="n" :state="states[n]" :height="GLYPH" :ghost="activeKey === n" :glow="chip.hoveredKey === n && activeKey !== n" lying /></span>
        </span>
        <span class="min-w-0 text-left leading-tight">
          <span class="block truncate text-[12px] font-semibold" :style="{ color: keyInk(n) }">{{ n === 0 ? 'Master key' : keyShort(n) }}</span>
          <span class="flex items-center gap-1 text-[10.5px] text-subtle">
            {{ stateText(n) }}
            <TriangleAlert v-if="n === 0 && states[n] === 'factory' && activeKey !== n" :size="10" :stroke-width="2.6" class="text-warn" aria-hidden="true" />
          </span>
        </span>
      </button>
    </div>
  </div>
</template>

<style scoped>
.hole-row {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-bottom: 6px;
  padding: 5px 8px;
  border-radius: 10px;
  background: color-mix(in srgb, var(--etch) 4%, transparent);
  border: 1px solid var(--region-border);
  --kc: var(--brass);
  transition: border-color 0.3s, box-shadow 0.3s;
}
.hole-row.on {
  border-color: color-mix(in srgb, var(--kc) 45%, transparent);
  box-shadow: 0 0 18px -8px var(--kc);
}
.slot {
  position: relative;
  width: 74px;
  height: 38px;
  flex-shrink: 0;
}
.plate {
  position: absolute;
  right: 0;
  top: 0;
  z-index: 2;
}
.plate-ring {
  fill: var(--keyhole-plate);
  stroke: var(--brass);
  stroke-width: 1.6;
  transition: stroke 0.3s;
}
.hole {
  fill: var(--keyhole);
  stroke: color-mix(in srgb, black 40%, transparent);
  stroke-width: 0.8;
}
.on .plate-ring {
  stroke: var(--kc);
  filter: drop-shadow(0 0 5px color-mix(in srgb, var(--kc) 80%, transparent));
}
.on .hole {
  fill: color-mix(in srgb, var(--kc) 40%, var(--keyhole));
}
.inserted {
  position: absolute;
  left: 4px;
  top: 50%;
  z-index: 1;
  height: 27px;
  margin-top: -14px;
  /* the blade goes into the hole, behind the plate */
  clip-path: inset(-12px 22px -12px -12px);
}
.lying {
  display: block;
  width: 68px;
  height: 27px;
  position: relative;
}
.lying > :deep(svg) {
  position: absolute;
  left: 50%;
  top: 50%;
  transform: translate(-50%, -50%) rotate(-90deg);
}
.insert-enter-active {
  transition: transform 0.55s cubic-bezier(0.25, 1.3, 0.5, 1), opacity 0.3s ease;
}
.insert-leave-active {
  transition: transform 0.35s ease-in, opacity 0.3s ease-in;
}
.insert-enter-from,
.insert-leave-to {
  opacity: 0;
  transform: translateX(-26px);
}

.rack {
  position: relative;
  display: flex;
  flex-direction: column;
  gap: 1px;
}
/* the brass rail the keys hang from (through the hole in each bow) */
.rail {
  position: absolute;
  left: 6px;
  top: 10px;
  bottom: 10px;
  width: 2px;
  border-radius: 2px;
  background: linear-gradient(180deg, var(--brass-hi), var(--brass));
  opacity: 0.7;
}
.key {
  position: relative;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 4px 6px 4px 0;
  border-radius: 9px;
  cursor: pointer;
  outline: none;
  transition: background 0.15s;
}
.key:hover,
.key.hovered {
  background: color-mix(in srgb, var(--hit-color) 9%, transparent);
}
.key:focus-visible {
  box-shadow: 0 0 0 2px var(--c-ring);
}
.key.selected {
  background: color-mix(in srgb, var(--hit-color) 14%, transparent);
  box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--hit-color) 50%, transparent);
}
.glyph {
  display: block;
  flex-shrink: 0;
  transition: transform 0.25s ease;
  transform-origin: 8px 50%;
}
.key:hover .glyph {
  transform: rotate(-5deg);
}
@media (prefers-reduced-motion: reduce) {
  .insert-enter-active,
  .insert-leave-active,
  .glyph {
    transition: none;
  }
}
</style>
