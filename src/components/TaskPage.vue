<script setup lang="ts">
// TaskPage: the frame of a guided task inside its dialog over the chip: the
// task's title and a one-line subtitle, a Close control (back to the chip, the
// tag is then read again), then the content (usually a WizardShell). Close is
// disabled while the task is talking to the tag (WizardShell `busy`).
//
// Props
//   title:     string    task title (use the title from TASKS in src/views/tasks/tasks.ts)
//   subtitle?: string    one plain sentence about what the task does
//   refreshOnBack?: boolean  kept for compatibility: closing always re-reads the tag when it may have changed
// Slots
//   default   the task content
//   actions   optional buttons at the right of the title
import { computed } from 'vue';
import { X } from '@lucide/vue';
import { app } from '../state/app';
import { goHome } from '../views/tasks/tasks';

const props = withDefaults(defineProps<{ title: string; subtitle?: string; refreshOnBack?: boolean }>(), {
  subtitle: undefined,
  refreshOnBack: false,
});
const busy = computed(() => !!app.modal?.busy);
</script>

<template>
  <div class="task-page">
    <header class="flex items-start justify-between gap-4 px-6 pt-5 pb-4">
      <div class="min-w-0">
        <h1 class="text-lg font-semibold tracking-tight">{{ title }}</h1>
        <p v-if="subtitle" class="mt-1 max-w-2xl text-muted">{{ subtitle }}</p>
      </div>
      <div class="flex shrink-0 items-center gap-2">
        <slot name="actions" />
        <button
          type="button"
          class="btn btn-ghost btn-sm btn-icon -mr-2"
          :disabled="busy"
          :title="busy ? 'Wait until the tag has finished' : 'Close and go back to the chip'"
          aria-label="Close"
          @click="goHome({ refresh: props.refreshOnBack })"
        >
          <X :size="16" />
        </button>
      </div>
    </header>
    <div class="px-6 pb-6">
      <slot />
    </div>
  </div>
</template>
