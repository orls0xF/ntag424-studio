<script setup lang="ts">
// Centered placeholder for views that cannot show anything yet.
import type { Component } from 'vue';

defineProps<{ icon: Component; title: string; text?: string }>();
</script>

<template>
  <div class="flex flex-col items-center justify-center gap-3 rounded-xl border border-dashed border-line px-6 py-12 text-center">
    <div class="flex size-11 items-center justify-center rounded-xl bg-surface-2 text-muted">
      <component :is="icon" :size="20" />
    </div>
    <div>
      <p class="font-semibold">{{ title }}</p>
      <p v-if="text" class="mx-auto mt-1 max-w-md text-muted">{{ text }}</p>
    </div>
    <div v-if="$slots.default" class="mt-1 flex flex-wrap items-center justify-center gap-2">
      <slot />
    </div>
  </div>
</template>
