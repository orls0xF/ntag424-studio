<script setup lang="ts">
// What the inspector shows when nothing is selected: the issues anyone could
// abuse (one line each, with the task that fixes it) and the colour key (one
// colour per key, green for Anyone, red for Never). No tag: only the colour key
// (the chip itself says "Place a tag on the reader").
import { computed } from 'vue';
import { CircleCheck, TriangleAlert } from '@lucide/vue';
import { openTask } from '../state/app';
import { activeKey, hoverKey, present, select, summary, KEY_NUMBERS } from './chipState';
import { keyColor, keyInk, keyShort } from './keys';
import { keysUnchecked, safetyIssues } from './safety';
import SealIcon from './SealIcon.vue';

const rulesKnown = computed(() => !!summary.files[2].settings);
</script>

<template>
  <div class="px-5 py-5">
    <section v-if="present && rulesKnown" class="safety" :class="safetyIssues.length ? 'warn' : keysUnchecked ? '' : 'ok'" aria-label="Issues">
      <p class="flex items-center gap-2 text-[13px] font-semibold">
        <TriangleAlert v-if="safetyIssues.length" :size="15" />
        <CircleCheck v-else :size="15" />
        {{ safetyIssues.length ? `${safetyIssues.length} to fix` : keysUnchecked ? 'No issues found' : 'Nothing to fix' }}
      </p>
      <ul v-if="safetyIssues.length || keysUnchecked" class="mt-2 space-y-1.5">
        <li v-for="i in safetyIssues" :key="i.id" class="issue text-fg">
          <button type="button" class="min-w-0 flex-1 text-left hover:underline" @click="select(i.part)">{{ i.text }}</button>
          <button v-if="i.fix" type="button" class="btn btn-sm shrink-0" @click="openTask(i.fix.task)">{{ i.fix.label }}</button>
        </li>
        <li v-if="keysUnchecked" class="issue text-muted">
          <span class="min-w-0 flex-1">Master key not checked</span>
          <button type="button" class="btn btn-sm shrink-0" @click="select('key:0')">Check</button>
        </li>
      </ul>
    </section>

    <ul class="chips" :class="{ 'mt-4': present && rulesKnown }" aria-label="Colour key">
      <li v-for="n in KEY_NUMBERS" :key="n" class="chip" @mouseenter="hoverKey(n)" @mouseleave="hoverKey(null)">
        <span class="sw" :style="{ background: keyColor(n) }" />
        <span :style="{ color: keyInk(n) }">{{ keyShort(n) }}</span>
        <span v-if="activeKey === n" class="text-[10.5px] font-semibold" :style="{ color: keyInk(n) }">unlocked</span>
      </li>
      <li class="chip">
        <span class="sw" style="background: var(--access-free)" />
        <span style="color: var(--access-free-ink)">Anyone</span>
      </li>
      <li class="chip">
        <span style="color: var(--access-never-ink)"><SealIcon :size="12" /></span>
        <span style="color: var(--access-never-ink)">Never</span>
      </li>
    </ul>
  </div>
</template>

<style scoped>
.safety {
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
.issue {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 12.5px;
}
.chips {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
.chip {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 2px 8px;
  border-radius: 99px;
  border: 1px solid var(--c-border);
  font-size: 12px;
  font-weight: 500;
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
