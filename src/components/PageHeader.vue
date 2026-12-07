<script setup lang="ts">
// Title row at the top of a view. Inside a dialog or a drawer (which show their
// own title) only the action buttons are kept.
import { useEmbed } from '../chip/embed';

defineProps<{ title: string; subtitle?: string }>();
const embedded = !!useEmbed();
</script>

<template>
  <header v-if="!embedded" class="mb-5 flex flex-wrap items-end justify-between gap-3">
    <div class="min-w-0">
      <h1 class="text-xl font-semibold tracking-tight">{{ title }}</h1>
      <p v-if="subtitle" class="mt-1 max-w-3xl text-muted">{{ subtitle }}</p>
    </div>
    <div v-if="$slots.default" class="flex flex-wrap items-center gap-2">
      <slot />
    </div>
  </header>
  <div v-else-if="$slots.default" class="mb-4 flex flex-wrap items-center gap-2">
    <slot />
  </div>
</template>
