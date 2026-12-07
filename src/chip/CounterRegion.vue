<script setup lang="ts">
// TAP COUNTER: how many times the link was read, on an odometer whose wheels
// roll when the count changes. The counter exists only with a secure link; it
// can need a key to be read.
import { computed } from 'vue';
import { Lock } from '@lucide/vue';
import { FREE, NEVER } from '../lib/fileSettings';
import Explain from '../components/Explain.vue';
import Region from './Region.vue';
import Odometer from './Odometer.vue';
import { activeKey, present, summary } from './chipState';
import { isKeyNo, keyColor, keyInk, keyShort } from './keys';

const sdm = computed(() => {
  const fs = summary.files[2].settings;
  return fs?.sdmEnabled ? fs.sdm : null;
});
const state = computed<'absent' | 'loading' | 'off' | 'shown' | 'locked' | 'never'>(() => {
  if (!present.value) return 'absent';
  const fs = summary.files[2].settings;
  if (!fs) return 'loading';
  if (!sdm.value) return 'off';
  if (summary.counter !== null) return 'shown';
  if (sdm.value.ctrRet === NEVER) return 'never';
  if (sdm.value.ctrRet === FREE || sdm.value.ctrRet === activeKey.value) return 'loading';
  return 'locked';
});
const needKey = computed(() => (sdm.value && isKeyNo(sdm.value.ctrRet) ? sdm.value.ctrRet : null));
</script>

<template>
  <Region caption="Tap counter" part="counter">
    <div class="flex items-center gap-3">
      <div
        class="relative cx-dimmable rounded-[10px]"
        :data-opens="needKey !== null ? String(needKey) : undefined"
        data-trace="counter:read"
        :style="needKey !== null ? { '--hit-color': keyColor(needKey) } : undefined"
      >
        <Odometer :value="state === 'shown' ? summary.counter : null" />
        <div v-if="state === 'locked' && needKey !== null" class="lock-veil" :style="{ color: keyInk(needKey) }">
          <Lock :size="15" :stroke-width="2.4" /> {{ keyShort(needKey) }}
        </div>
      </div>
    </div>
    <p class="mt-1.5 text-[12px] leading-snug whitespace-nowrap text-muted">
      <template v-if="state === 'shown'">+1 at every <Explain term="tap counter">tap</Explain></template>
      <template v-else-if="state === 'off'">Off until a <Explain term="secure link">secure link</Explain> is set</template>
      <template v-else-if="state === 'locked' && needKey !== null">Reading it needs {{ keyShort(needKey) }}</template>
      <template v-else-if="state === 'never'">The tag keeps it to itself.</template>
      <template v-else-if="state === 'absent'">No tag.</template>
      <template v-else>Reading…</template>
    </p>
  </Region>
</template>

<style scoped>
.lock-veil {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  border-radius: 10px;
  font-size: 13px;
  font-weight: 700;
  background: var(--frost);
  backdrop-filter: blur(5px);
  -webkit-backdrop-filter: blur(5px);
}
</style>
