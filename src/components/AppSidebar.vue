<script setup lang="ts">
// Left navigation sidebar: Home, "Your keys" (the vault) and the collapsible
// "Advanced" group with the expert views and the command log switch.
import { computed } from 'vue';
import { ChevronDown, ChevronRight, Moon, Nfc, ScrollText, Sun } from '@lucide/vue';
import { app, goTo, inTask, setAdvancedOpen, setLogVisible, type ViewId } from '../state/app';
import { theme, toggleTheme } from '../state/theme';
import { isDemo } from '../lib/bridge';
import { ADVANCED_NAV, MAIN_NAV, isAdvancedView } from './nav';

const mod = computed(() => (navigator.platform.toLowerCase().includes('mac') ? '⌘' : 'Ctrl'));

/** Tasks belong to Home: keep Home highlighted while a task is open. */
function active(id: ViewId): boolean {
  return app.view === id || (id === 'home' && inTask.value);
}
const advancedActive = computed(() => isAdvancedView(app.view));
</script>

<template>
  <aside class="flex w-[220px] shrink-0 flex-col border-r border-line bg-surface">
    <div class="flex h-14 items-center gap-2.5 border-b border-line px-4">
      <div class="flex size-8 items-center justify-center rounded-lg bg-accent text-accent-fg">
        <Nfc :size="18" />
      </div>
      <div class="leading-tight">
        <p class="text-[13px] font-semibold">NTAG 424 Studio</p>
        <p class="text-[11px] text-subtle">{{ isDemo ? 'Browser demo' : 'NFC tag tool' }}</p>
      </div>
    </div>
    <nav class="flex-1 overflow-y-auto p-2" aria-label="Main">
      <div class="space-y-0.5">
        <button
          v-for="(item, i) in MAIN_NAV"
          :key="item.id"
          class="group flex h-9 w-full cursor-pointer items-center gap-2.5 rounded-lg px-2.5 text-left text-[13px] font-medium transition-colors"
          :class="active(item.id) ? 'bg-accent-soft text-accent' : 'text-muted hover:bg-surface-2 hover:text-fg'"
          :aria-current="active(item.id) ? 'page' : undefined"
          @click="goTo(item.id)"
        >
          <component :is="item.icon" :size="16" class="shrink-0" />
          <span class="flex-1 truncate">{{ item.label }}</span>
          <span class="text-[10px] text-subtle opacity-0 transition-opacity group-hover:opacity-100">{{ mod }}{{ i + 1 }}</span>
        </button>
      </div>

      <div class="mt-4 border-t border-line pt-3">
        <button
          class="flex h-8 w-full cursor-pointer items-center gap-2 rounded-lg px-2.5 text-left text-xs font-semibold tracking-wider uppercase transition-colors hover:bg-surface-2"
          :class="advancedActive && !app.advancedOpen ? 'text-accent' : 'text-subtle hover:text-fg'"
          :aria-expanded="app.advancedOpen"
          aria-controls="nav-advanced"
          @click="setAdvancedOpen(!app.advancedOpen)"
        >
          <ChevronDown v-if="app.advancedOpen" :size="14" />
          <ChevronRight v-else :size="14" />
          <span class="flex-1">Advanced</span>
          <span v-if="advancedActive && !app.advancedOpen" class="size-1.5 rounded-full bg-accent"><span class="sr-only">(the current page is in this group)</span></span>
        </button>
        <div v-if="app.advancedOpen" id="nav-advanced" class="mt-1 space-y-0.5">
          <p class="px-2.5 pb-1 text-[11px] leading-4 text-subtle">Expert tools that show the chip's internals.</p>
          <button
            v-for="(item, i) in ADVANCED_NAV"
            :key="item.id"
            class="group flex h-9 w-full cursor-pointer items-center gap-2.5 rounded-lg px-2.5 text-left text-[13px] font-medium transition-colors"
            :class="app.view === item.id ? 'bg-accent-soft text-accent' : 'text-muted hover:bg-surface-2 hover:text-fg'"
            :aria-current="app.view === item.id ? 'page' : undefined"
            @click="goTo(item.id)"
          >
            <component :is="item.icon" :size="16" class="shrink-0" />
            <span class="flex-1 truncate">{{ item.label }}</span>
            <span class="text-[10px] text-subtle opacity-0 transition-opacity group-hover:opacity-100">{{ mod }}{{ MAIN_NAV.length + i + 1 }}</span>
          </button>
          <label class="mt-1 flex h-9 cursor-pointer items-center gap-2.5 rounded-lg px-2.5 text-[13px] font-medium text-muted hover:bg-surface-2 hover:text-fg">
            <ScrollText :size="16" class="shrink-0" />
            <span class="flex-1">Show command log</span>
            <input type="checkbox" class="checkbox" :checked="app.logVisible" @change="setLogVisible(($event.target as HTMLInputElement).checked)" />
          </label>
        </div>
      </div>
    </nav>
    <div class="flex items-center gap-1 border-t border-line p-2">
      <button class="btn btn-ghost btn-sm flex-1 justify-start" title="Toggle theme" @click="toggleTheme">
        <Sun v-if="theme === 'dark'" :size="14" />
        <Moon v-else :size="14" />
        {{ theme === 'dark' ? 'Light theme' : 'Dark theme' }}
      </button>
    </div>
  </aside>
</template>
