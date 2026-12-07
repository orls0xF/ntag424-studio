<script setup lang="ts">
// TAP COUNTER: the SDM read counter on an odometer whose wheels roll when the
// count changes. It exists only with SDM on the NDEF file. Its read pad (R, on
// the edge facing the keys) shows who may read it (SDMCtrRet); when that is a
// key, the key's trace lands there.
import { computed } from 'vue';
import { Lock } from '@lucide/vue';
import { FREE, NEVER } from '../lib/fileSettings';
import Explain from '../components/Explain.vue';
import Region from './Region.vue';
import Odometer from './Odometer.vue';
import PermissionBadge from './PermissionBadge.vue';
import { activeKey, present, summary } from './chipState';
import { isKeyNo, keyInk, keyShort } from './keys';
import { TERMS } from './terms';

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
  <Region caption="SDM read counter" part="counter">
    <div class="flex items-center gap-2">
      <div class="relative cx-dimmable rounded-[10px]" :data-opens="needKey !== null ? String(needKey) : undefined" data-trace="counter:value">
        <Odometer :value="state === 'shown' ? summary.counter : null" />
        <div v-if="state === 'locked' && needKey !== null" class="lock-veil cx-locked" :style="{ color: keyInk(needKey) }">
          <Lock :size="14" :stroke-width="2.4" /> {{ keyShort(needKey) }}
        </div>
      </div>
    </div>
    <div v-if="sdm" class="pad-row">
      <PermissionBadge label="R" title="Read counter (SDMCtrRet)" :cond="sdm.ctrRet" trace="counter:read" side="left" />
    </div>
    <p v-else-if="state === 'off'" class="note" @click.stop><Explain :title="TERMS.sdm.title" :text="TERMS.sdm.text">SDM</Explain> off</p>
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
}
.note {
  margin-top: 8px;
  font-size: 12px;
  line-height: 20px;
  color: var(--c-muted);
  white-space: nowrap;
}
/* The pad sits on the region's left edge (the side facing the gutter). */
.pad-row {
  display: flex;
  margin: 8px 0 0 -13px;
}
</style>
