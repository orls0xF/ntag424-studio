<script setup lang="ts">
// Guided task "secure-link" (placeholder). Replace this file with the real task; keep
// TaskPage for the frame and the "Back to Home" control (see tasks.ts).
import { Construction } from '@lucide/vue';
import EmptyState from '../../components/EmptyState.vue';
import TaskPage from '../../components/TaskPage.vue';
import { taskById } from './tasks';

const task = taskById('secure-link');
</script>

<template>
  <TaskPage :title="task.title" :subtitle="task.description">
    <EmptyState :icon="Construction" title="Coming soon" :text="`“${task.title}” is being built. Use the Advanced section in the sidebar in the meantime.`" />
  </TaskPage>
</template>
