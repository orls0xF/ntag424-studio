<script setup lang="ts">
// Chip for an access condition: key N (accent), free E (green), never F (red).
import { computed } from 'vue';
import type { AccessCond } from '../lib/types';
import { FREE, NEVER, accessLabel, accessNibble } from '../lib/fileSettings';

const props = defineProps<{ cond: AccessCond; changed?: boolean }>();
const tone = computed(() => (props.cond === FREE ? 'chip-ok' : props.cond === NEVER ? 'chip-danger' : 'chip-accent'));
</script>

<template>
  <span class="chip" :class="[tone, changed ? 'ring-2 ring-warn/60' : '']" :title="`Access condition ${accessNibble(cond)}h`">
    {{ accessLabel(cond) }}
    <span class="mono opacity-60">{{ accessNibble(cond) }}</span>
  </span>
</template>
