<script setup lang="ts">
// IDENTITY: the UID, the product and production week (GetVersion), and the
// originality signature check. The badge's row keeps the same height whatever
// the badge, so nothing below moves when the check result arrives. `compact`
// (short windows) puts the product line on the UID's row.
import { computed } from 'vue';
import { app } from '../state/app';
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
  return v ? `${v.productionYear} W${String(v.productionWeek).padStart(2, '0')}` : null;
});
</script>

<template>
  <Region caption="Identity" part="identity">
    <template #aside><div class="badge-slot"><GenuineBadge v-if="present" /></div></template>
    <div :class="compact ? 'flex min-w-0 items-baseline gap-3' : ''">
    <p v-if="uidText" class="uid cx-etched" :class="{ ghost: !summary.identified, 'shrink-0': compact }">{{ uidText }}</p>
    <p v-else class="uid cx-etched hidden-uid">Random ID</p>
    <p class="flex min-w-0 flex-wrap items-center gap-x-1.5 text-[12px] text-muted" :class="compact ? 'flex-nowrap overflow-hidden' : 'mt-1'">
      <span class="font-medium text-fg">{{ summary.productName ?? (present ? '…' : '–') }}</span>
      <template v-if="made"><span>·</span><span class="font-mono" title="Production year and week">{{ made }}</span></template>
    </p>
    </div>
  </Region>
</template>

<style scoped>
.badge-slot {
  /* the badge does not make the caption row taller */
  display: flex;
  align-items: center;
  height: 24px;
  margin: -3px 0;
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
