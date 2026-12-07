<script setup lang="ts">
// Status word badge coloured by outcome, with its description as a tooltip.
import { computed } from 'vue';
import { swHex } from '../lib/hex';
import { describeSw, isMoreFramesSw, isSuccessSw } from '../lib/sw';

const props = defineProps<{ sw: number; showText?: boolean }>();
const tone = computed(() => (isSuccessSw(props.sw) ? 'chip-ok' : isMoreFramesSw(props.sw) ? 'chip-warn' : 'chip-danger'));
const text = computed(() => describeSw(props.sw));
</script>

<template>
  <span class="chip mono" :class="tone" :title="text ?? 'Unknown status word'">
    {{ swHex(sw) }}<span v-if="showText && text" class="font-sans opacity-80">· {{ text }}</span>
  </span>
</template>
