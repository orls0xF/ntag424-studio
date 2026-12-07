<script setup lang="ts">
// A collapsed section opened by a "Show …" button, for details a non-expert
// does not need (raw values, hex).
//
// Props
//   label?: string   button text when closed (default 'Show technical details'); "Show" becomes "Hide" when open
// Model
//   v-model:open (boolean, default false)
import { computed, useId } from 'vue';
import { ChevronRight } from '@lucide/vue';

const props = withDefaults(defineProps<{ label?: string }>(), { label: 'Show technical details' });
const open = defineModel<boolean>('open', { default: false });
const id = `disclosure-${useId()}`;
const text = computed(() => (open.value ? props.label.replace(/^Show\b/, 'Hide') : props.label));
</script>

<template>
  <div>
    <button type="button" class="btn btn-ghost btn-sm -ml-2" :aria-expanded="open" :aria-controls="id" @click="open = !open">
      <ChevronRight :size="14" class="transition-transform" :class="open ? 'rotate-90' : ''" />
      {{ text }}
    </button>
    <div v-if="open" :id="id" class="mt-2">
      <slot />
    </div>
  </div>
</template>
