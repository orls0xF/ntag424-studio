<script setup lang="ts">
// IDENTITY: the serial number (UID), etched like a laser engraving, the
// product, and the originality check result (holographic "Genuine NXP").
// The badge's row keeps the same height whatever the badge, so nothing below
// moves when the check result arrives. `compact` (short windows) puts the
// product line on the serial number's row.
import { computed } from 'vue';
import { app } from '../state/app';
import Explain from '../components/Explain.vue';
import Region from './Region.vue';

defineProps<{ compact?: boolean }>();
import GenuineBadge from './GenuineBadge.vue';
import { present, summary } from './chipState';

const uidText = computed(() => {
  if (!present.value || !summary.identified) return '–– –– –– –– –– –– ––';
  if (!summary.uid) return null;
  return summary.uid.match(/.{2}/g)?.join(' ') ?? summary.uid;
});
const made = computed(() => {
  const v = app.tag?.version;
  return v ? `made ${v.productionYear}, week ${v.productionWeek}` : null;
});
</script>

<template>
  <Region caption="Identity" part="identity">
    <template #aside><div class="badge-slot"><GenuineBadge v-if="present" /></div></template>
    <div :class="compact ? 'flex min-w-0 items-baseline gap-3' : ''">
    <p v-if="uidText" class="uid cx-etched" :class="{ ghost: !summary.identified, 'shrink-0': compact }">{{ uidText }}</p>
    <p v-else class="uid cx-etched hidden-uid">Hidden <span class="text-[12px] font-normal tracking-normal text-muted">· changes at every tap</span></p>
    <p class="flex min-w-0 flex-wrap items-center gap-x-1.5 text-[12px] text-muted" :class="compact ? 'flex-nowrap overflow-hidden' : 'mt-1'">
      <span class="font-medium text-fg">{{ summary.productName ?? 'NTAG 424 DNA' }}</span>
      <span>·</span>
      <Explain :term="summary.uidRandom ? 'random UID' : 'UID'">serial number</Explain>
      <template v-if="made"><span>·</span><span>{{ made }}</span></template>
    </p>
    </div>
  </Region>
</template>

<style scoped>
.badge-slot {
  /* as tall as the "Genuine NXP" seal, but it does not make the caption row taller */
  display: flex;
  align-items: center;
  height: 38px;
  margin: -9px 0;
}
.uid {
  font: 600 19px/1.3 var(--font-mono);
  letter-spacing: 0.12em;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.uid.ghost {
  opacity: 0.45;
}
.hidden-uid {
  letter-spacing: 0.04em;
}
</style>
