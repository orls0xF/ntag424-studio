<script setup lang="ts">
// What the inspector shows when nothing is selected: the issues anyone could
// abuse (one line each, with the button that fixes it) and the colour key (one
// coloured chip per key, Anyone, Never). No tag: only the colour key.
import { computed } from 'vue';
import { CircleCheck, TriangleAlert } from '@lucide/vue';
import { openTask } from '../state/app';
import { activeKey, present, select, summary, KEY_NUMBERS } from './chipState';
import { keyColor, keyInk, keyShort } from './keys';
import { keysUnchecked, safetyIssues } from './safety';
import SealIcon from './SealIcon.vue';

const rulesKnown = computed(() => !!summary.files[2].settings);
</script>

<template>
  <div class="zones">
    <div class="zone-info">
      <template v-if="present && rulesKnown">
        <p class="info-title">Issues</p>
        <ul class="issues" aria-label="Issues">
          <li v-for="i in safetyIssues" :key="i.id" class="issue">
            <TriangleAlert :size="14" class="shrink-0 text-warn" />
            <span class="min-w-0 flex-1 truncate" :title="i.text">{{ i.text }}</span>
            <button v-if="i.fix" type="button" class="btn btn-sm shrink-0" @click="openTask(i.fix.task)">{{ i.fix.label }}</button>
            <button v-else type="button" class="btn btn-sm shrink-0" @click="select(i.part)">Open</button>
          </li>
          <li v-if="keysUnchecked" class="issue">
            <TriangleAlert :size="14" class="shrink-0 text-subtle" />
            <span class="min-w-0 flex-1 truncate">Key 0 · unknown</span>
            <button type="button" class="btn btn-sm shrink-0" @click="select('key:0')">Check</button>
          </li>
          <li v-if="!safetyIssues.length && !keysUnchecked" class="issue text-ok">
            <CircleCheck :size="14" class="shrink-0" /> <span>None</span>
          </li>
        </ul>
      </template>

      <p class="info-title">Colours</p>
      <ul class="chips" aria-label="Colour key">
        <li v-for="n in KEY_NUMBERS" :key="n" class="kchip" :style="{ '--cc': keyColor(n), color: keyInk(n) }" :class="{ on: activeKey === n }">
          {{ keyShort(n) }}<template v-if="activeKey === n"> · unlocked</template>
        </li>
        <li class="kchip" style="--cc: var(--access-free); color: var(--access-free-ink)">Anyone</li>
        <li class="kchip" style="--cc: var(--access-never); color: var(--access-never-ink)"><SealIcon :size="12" /> Never</li>
      </ul>
    </div>
  </div>
</template>

<style scoped>
.issues {
  display: flex;
  flex-direction: column;
  gap: 6px;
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
  gap: 5px;
}
.kchip {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  height: 22px;
  padding: 0 8px;
  border-radius: 6px;
  font-size: 11.5px;
  font-weight: 650;
  background: color-mix(in srgb, var(--cc) 16%, transparent);
  box-shadow: inset 3px 0 0 var(--cc);
  cursor: default;
}
.kchip.on {
  color: #11151b !important;
  background: var(--cc);
}
</style>
