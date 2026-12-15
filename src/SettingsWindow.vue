<script setup lang="ts">
// The Settings window (app menu › Settings…, Cmd+, / Ctrl+,): the same
// preferences the main window reads, kept in sync through localStorage.
import { RotateCcw } from '@lucide/vue';
import SettingsView from './views/SettingsView.vue';
import { resetSettings, settingsAreDefault } from './state/settings';
</script>

<template>
  <div class="flex h-full flex-col bg-bg">
    <header class="flex h-11 shrink-0 items-center gap-3 border-b border-line px-5">
      <!-- the window title bar already says "Settings" -->
      <h1 class="sr-only">Settings</h1>
      <div class="flex-1" />
      <button type="button" class="btn btn-ghost btn-sm" :disabled="settingsAreDefault" :title="settingsAreDefault ? 'All defaults' : 'Restore defaults'" @click="resetSettings"><RotateCcw :size="13" /> Reset</button>
    </header>
    <main class="min-h-0 flex-1 overflow-y-auto px-5 py-5">
      <SettingsView />
    </main>
  </div>
</template>
