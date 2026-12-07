<script setup lang="ts">
// What the inspector shows when nothing is selected: how to read the chip, and
// the colour legend (one colour per key, green for Anyone, red for Never).
import { MousePointerClick, Pointer } from '@lucide/vue';
import Explain from '../components/Explain.vue';
import { activeKey, hoverKey, KEY_NUMBERS } from './chipState';
import { keyColor, keyInk, keyLabel, keyShort } from './keys';
import SealIcon from './SealIcon.vue';
</script>

<template>
  <div class="px-5 py-5">
    <h2 class="text-[17px] font-semibold tracking-tight">Your tag, as it really is</h2>
    <p class="mt-1.5 text-[13px] text-muted">
      This is the chip inside the tag: its files, who may read or change them, and the <Explain term="keys">keys</Explain> that open them.
    </p>
    <ul class="mt-4 space-y-2.5 text-[12.5px]">
      <li class="flex gap-2.5"><MousePointerClick :size="15" class="mt-0.5 shrink-0 text-accent" /> <span>Click any part of the chip to see what it is and what you can do with it.</span></li>
      <li class="flex gap-2.5"><Pointer :size="15" class="mt-0.5 shrink-0 text-accent" /> <span>Point at a key to see everything it opens.</span></li>
    </ul>

    <h3 class="section-label mt-6 mb-2.5">Colours</h3>
    <ul class="space-y-1.5">
      <li v-for="n in KEY_NUMBERS" :key="n" class="legend-row" @mouseenter="hoverKey(n)" @mouseleave="hoverKey(null)">
        <span class="sw" :style="{ background: keyColor(n) }" />
        <span class="font-medium" :style="{ color: keyInk(n) }">{{ keyShort(n) }}</span>
        <span v-if="n === 0" class="text-muted">· {{ keyLabel(0) }}, can change everything</span>
        <span v-if="activeKey === n" class="ml-auto text-[11px] font-semibold" :style="{ color: keyInk(n) }">unlocked</span>
      </li>
      <li class="legend-row">
        <span class="sw" style="background: var(--access-free)" />
        <span class="font-medium" style="color: var(--access-free-ink)">Anyone</span>
        <span class="text-muted">· no key needed</span>
      </li>
      <li class="legend-row">
        <span style="color: var(--access-never-ink)"><SealIcon :size="14" /></span>
        <span class="font-medium" style="color: var(--access-never-ink)">Never</span>
        <span class="text-muted">· nobody, not even you</span>
      </li>
    </ul>

    <h3 class="section-label mt-6 mb-2">Good to know</h3>
    <p class="text-[12.5px] text-muted">
      The tag works with one key at a time. Unlocking a key shows what only it can read; locking it again hides that again.
      Reading the rules never needs a key.
    </p>
  </div>
</template>

<style scoped>
.legend-row {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 3px 6px;
  margin: 0 -6px;
  border-radius: 7px;
  font-size: 12.5px;
}
.legend-row:hover {
  background: var(--c-surface-2);
}
.sw {
  width: 12px;
  height: 12px;
  border-radius: 4px;
  flex-shrink: 0;
  box-shadow: inset 0 0 0 1px rgb(0 0 0 / 0.15);
}
</style>
