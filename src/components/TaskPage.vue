<script setup lang="ts">
// TaskPage: the page frame of a guided task: a "Back to Home" control, the
// task's title and a one-line subtitle, then the content (usually a WizardShell).
//
// Props
//   title:     string    task title (use the title from TASKS in src/views/tasks/tasks.ts)
//   subtitle?: string    one plain sentence about what the task does
//   refreshOnBack?: boolean  re-read the tag summary when going back (set it after the task wrote to the tag; default false)
// Slots
//   default   the task content
//   actions   optional buttons at the right of the title
import { ArrowLeft } from '@lucide/vue';
import { goHome } from '../views/tasks/tasks';

const props = withDefaults(defineProps<{ title: string; subtitle?: string; refreshOnBack?: boolean }>(), {
  subtitle: undefined,
  refreshOnBack: false,
});
</script>

<template>
  <div class="mx-auto max-w-4xl">
    <button type="button" class="btn btn-ghost btn-sm -ml-2 mb-3" @click="goHome({ refresh: props.refreshOnBack })">
      <ArrowLeft :size="14" /> Back to Home
    </button>
    <header class="mb-5 flex flex-wrap items-end justify-between gap-3">
      <div class="min-w-0">
        <h1 class="text-xl font-semibold tracking-tight">{{ title }}</h1>
        <p v-if="subtitle" class="mt-1 max-w-2xl text-muted">{{ subtitle }}</p>
      </div>
      <div v-if="$slots.actions" class="flex flex-wrap items-center gap-2">
        <slot name="actions" />
      </div>
    </header>
    <slot />
  </div>
</template>
