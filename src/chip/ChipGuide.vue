<script setup lang="ts">
// What the inspector shows when nothing is selected (or no tag is on the
// reader): what to do now, "Is my tag safe?" (the things anyone could abuse,
// each with the task that fixes it), how to read the chip, and the colour
// legend (one colour per key, green for Anyone, red for Never).
import { computed } from 'vue';
import { CircleCheck, MousePointerClick, Nfc, Pointer, ShieldQuestion, TriangleAlert, Usb } from '@lucide/vue';
import Explain from '../components/Explain.vue';
import { app, openTask } from '../state/app';
import { activeKey, hoverKey, present, select, summary, KEY_NUMBERS } from './chipState';
import { keyColor, keyInk, keyShort } from './keys';
import { keysUnchecked, safetyIssues } from './safety';
import SealIcon from './SealIcon.vue';

const rulesKnown = computed(() => !!summary.files[2].settings);
</script>

<template>
  <div class="px-5 py-5">
    <!-- What to do now -->
    <div v-if="!present && !app.swapping" class="now">
      <span class="now-ic"><Usb v-if="!app.reader?.connected" :size="18" /><Nfc v-else :size="18" /></span>
      <div class="min-w-0">
        <p class="text-[14px] font-semibold">{{ app.reader?.connected ? 'Place a tag on the reader' : 'Connect a reader' }}</p>
        <p class="mt-0.5 text-[12.5px] text-muted">
          {{ app.reader?.connected ? 'Then you see its files, its rules and its keys here.' : 'Plug in an NFC reader, then place a tag on it to see its files, rules and keys.' }}
        </p>
      </div>
    </div>

    <h2 class="text-[17px] font-semibold tracking-tight" :class="{ 'mt-5': !present && !app.swapping }">Your tag, as it really is</h2>
    <p class="mt-1.5 text-[13px] text-muted">
      This is the chip inside the tag: its files, who may read or change them, and the <Explain term="keys">keys</Explain> that open them.
    </p>

    <!-- Is my tag safe? -->
    <section v-if="present && rulesKnown" class="safety" :class="safetyIssues.length ? 'warn' : 'ok'" aria-label="Is my tag safe?">
      <p class="flex items-center gap-2 text-[13px] font-semibold">
        <TriangleAlert v-if="safetyIssues.length" :size="15" />
        <CircleCheck v-else :size="15" />
        {{ safetyIssues.length ? `${safetyIssues.length} ${safetyIssues.length === 1 ? 'thing' : 'things'} to fix` : 'Nobody without a key can change this tag' }}
      </p>
      <ul v-if="safetyIssues.length" class="mt-2 space-y-2">
        <li v-for="i in safetyIssues" :key="i.id" class="text-[12.5px] text-fg">
          <button type="button" class="text-left hover:underline" @click="select(i.part)">{{ i.text }}</button>
          <button v-if="i.fix" type="button" class="btn btn-sm mt-1.5 flex" @click="openTask(i.fix.task)">{{ i.fix.label }}</button>
        </li>
      </ul>
      <p v-if="keysUnchecked" class="mt-2 text-[12px] text-muted">
        The keys were not checked yet, so they may still be the factory keys.
        <button type="button" class="font-semibold text-fg hover:underline" @click="select('key:0')">Look at the master key</button>
      </p>
      <button type="button" class="mt-2.5 inline-flex items-center gap-1.5 text-[12px] font-semibold text-fg hover:underline" @click="openTask('read')">
        <ShieldQuestion :size="13" /> Is my tag safe? (summary in plain words)
      </button>
    </section>

    <ul class="mt-4 space-y-2.5 text-[12.5px]">
      <li class="flex gap-2.5"><MousePointerClick :size="15" class="mt-0.5 shrink-0 text-muted" /> <span>Click any part of the chip to see what it is and what you can do with it.</span></li>
      <li class="flex gap-2.5"><Pointer :size="15" class="mt-0.5 shrink-0 text-muted" /> <span>Point at a key to see everything it opens.</span></li>
    </ul>

    <h3 class="section-label mt-6 mb-2.5">Colours</h3>
    <ul class="space-y-1.5">
      <li v-for="n in KEY_NUMBERS" :key="n" class="legend-row" @mouseenter="hoverKey(n)" @mouseleave="hoverKey(null)">
        <span class="sw" :style="{ background: keyColor(n) }" />
        <span class="shrink-0 font-medium whitespace-nowrap" :style="{ color: keyInk(n) }">{{ keyShort(n) }}</span>
        <span v-if="n === 0" class="min-w-0 text-muted">· Master key: changes keys and rules, but does not open everything</span>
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
.now {
  display: flex;
  gap: 12px;
  padding: 12px 14px;
  border-radius: 12px;
  border: 1px solid var(--c-border-strong);
  background: var(--c-surface-2);
}
.now-ic {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 34px;
  height: 34px;
  flex-shrink: 0;
  border-radius: 10px;
  color: var(--c-muted);
  background: var(--c-surface-3);
}
.safety {
  margin-top: 16px;
  padding: 11px 13px;
  border-radius: 12px;
  border: 1px solid var(--c-border);
}
.safety.warn {
  color: var(--c-warn);
  border-color: color-mix(in srgb, var(--c-warn) 40%, transparent);
  background: var(--c-warn-soft);
}
.safety.ok {
  color: var(--c-ok);
  background: var(--c-ok-soft);
  border-color: color-mix(in srgb, var(--c-ok) 30%, transparent);
}
.legend-row {
  display: flex;
  align-items: baseline;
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
  align-self: center;
  width: 12px;
  height: 12px;
  border-radius: 4px;
  flex-shrink: 0;
  box-shadow: inset 0 0 0 1px rgb(0 0 0 / 0.15);
}
</style>
