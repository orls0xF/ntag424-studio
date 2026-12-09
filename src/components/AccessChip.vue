<script setup lang="ts">
// Badge for an access condition, in the chip screen's colours: Key N in its key
// colour, Anyone green, Never red; the nibble as a small mono suffix. A value,
// never a control.
import type { AccessCond } from '../lib/types';
import { accessLabel, accessNibble } from '../lib/fileSettings';
import { NEVER } from '../lib/fileSettings';
import { accessColor, accessInk } from '../chip/keys';
import SealIcon from '../chip/SealIcon.vue';

defineProps<{ cond: AccessCond; changed?: boolean }>();
</script>

<template>
  <span class="vbadge" :class="{ 'ring-2 ring-warn/60': changed }" :style="{ '--bc': accessColor(cond), '--bi': accessInk(cond) }">
    <SealIcon v-if="cond === NEVER" :size="11" />{{ accessLabel(cond) }}
    <span class="mono text-[10px] opacity-60">{{ accessNibble(cond) }}</span>
  </span>
</template>
