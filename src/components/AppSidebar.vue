<script setup lang="ts">
// Left navigation sidebar.
import { computed } from 'vue';
import { Moon, Nfc, PanelBottom, Sun } from '@lucide/vue';
import { app, goTo, setLogOpen } from '../state/app';
import { theme, toggleTheme } from '../state/theme';
import { isDemo } from '../lib/bridge';
import { NAV } from './nav';

const mod = computed(() => (navigator.platform.toLowerCase().includes('mac') ? '⌘' : 'Ctrl'));
</script>

<template>
  <aside class="flex w-[212px] shrink-0 flex-col border-r border-line bg-surface">
    <div class="flex h-14 items-center gap-2.5 border-b border-line px-4">
      <div class="flex size-8 items-center justify-center rounded-lg bg-accent text-accent-fg">
        <Nfc :size="18" />
      </div>
      <div class="leading-tight">
        <p class="text-[13px] font-semibold">NTAG 424 Studio</p>
        <p class="text-[11px] text-subtle">{{ isDemo ? 'Browser demo' : 'Developer tool' }}</p>
      </div>
    </div>
    <nav class="flex-1 space-y-0.5 overflow-y-auto p-2" aria-label="Main">
      <button
        v-for="(item, i) in NAV"
        :key="item.id"
        class="group flex h-9 w-full cursor-pointer items-center gap-2.5 rounded-lg px-2.5 text-left text-[13px] font-medium transition-colors"
        :class="app.view === item.id ? 'bg-accent-soft text-accent' : 'text-muted hover:bg-surface-2 hover:text-fg'"
        :aria-current="app.view === item.id ? 'page' : undefined"
        @click="goTo(item.id)"
      >
        <component :is="item.icon" :size="16" class="shrink-0" />
        <span class="flex-1 truncate">{{ item.label }}</span>
        <span class="text-[10px] text-subtle opacity-0 transition-opacity group-hover:opacity-100">{{ mod }}{{ i + 1 }}</span>
      </button>
    </nav>
    <div class="flex items-center gap-1 border-t border-line p-2">
      <button class="btn btn-ghost btn-sm flex-1 justify-start" :title="`Toggle theme`" @click="toggleTheme">
        <Sun v-if="theme === 'dark'" :size="14" />
        <Moon v-else :size="14" />
        {{ theme === 'dark' ? 'Light theme' : 'Dark theme' }}
      </button>
      <button
        class="btn btn-ghost btn-sm btn-icon"
        :class="app.logOpen ? 'text-accent' : ''"
        :title="`${app.logOpen ? 'Hide' : 'Show'} APDU log (${mod}J)`"
        :aria-pressed="app.logOpen"
        aria-label="Toggle APDU log"
        @click="setLogOpen(!app.logOpen)"
      >
        <PanelBottom :size="14" />
      </button>
    </div>
  </aside>
</template>
