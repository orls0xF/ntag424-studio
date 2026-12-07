<script setup lang="ts">
// Application shell: sidebar, status bar, the active view, the command (APDU)
// log and global overlays (authentication dialog, toasts). Also wires keyboard
// shortcuts. The app always opens on Home; tasks open from Home.
import { computed, onBeforeUnmount, onMounted, type Component } from 'vue';
import AppSidebar from './components/AppSidebar.vue';
import StatusBar from './components/StatusBar.vue';
import ApduLogPanel from './components/ApduLogPanel.vue';
import AuthDialog from './components/AuthDialog.vue';
import ToastHost from './components/ToastHost.vue';
import { visibleNav } from './components/nav';
import HomeView from './views/HomeView.vue';
import OverviewView from './views/OverviewView.vue';
import FilesView from './views/FilesView.vue';
import SunView from './views/SunView.vue';
import KeysView from './views/KeysView.vue';
import ConfigView from './views/ConfigView.vue';
import VaultView from './views/VaultView.vue';
import ConsoleView from './views/ConsoleView.vue';
import { TASK_VIEWS } from './views/tasks/views';
import { app, boot, goTo, inTask, logShown, setLogOpen, type TaskId, type ViewId } from './state/app';
import { useTagSummary } from './state/summary';

type PageId = Exclude<ViewId, `task-${string}`>;
const VIEWS: Record<PageId, Component> = {
  home: HomeView,
  overview: OverviewView,
  files: FilesView,
  sun: SunView,
  keys: KeysView,
  config: ConfigView,
  vault: VaultView,
  console: ConsoleView,
};
/** Regular views are kept alive; a task starts fresh every time it is opened. */
const page = computed(() => (inTask.value ? null : VIEWS[app.view as PageId]));
const task = computed(() => (inTask.value ? TASK_VIEWS[app.view.slice(5) as TaskId] : null));

// Installs the automatic tag summary (read on tag arrival, reset on removal).
useTagSummary();

function onKey(e: KeyboardEvent) {
  const mod = e.metaKey || e.ctrlKey;
  if (!mod || e.altKey) return;
  const nav = visibleNav(app.advancedOpen);
  if (/^[1-9]$/.test(e.key) && Number(e.key) <= nav.length) {
    e.preventDefault();
    goTo(nav[Number(e.key) - 1].id);
  } else if (e.key.toLowerCase() === 'j' && logShown.value) {
    e.preventDefault();
    setLogOpen(!app.logOpen);
  }
}

onMounted(() => {
  document.addEventListener('keydown', onKey);
  void boot();
});
onBeforeUnmount(() => document.removeEventListener('keydown', onKey));
</script>

<template>
  <div class="flex h-full overflow-hidden">
    <AppSidebar />
    <div class="flex min-w-0 flex-1 flex-col">
      <StatusBar />
      <main class="min-h-0 flex-1 overflow-y-auto">
        <div class="mx-auto max-w-[1400px] px-6 py-6">
          <KeepAlive>
            <component :is="page" v-if="page" :key="app.view" />
          </KeepAlive>
          <component :is="task" v-if="task" :key="`${app.view}-${app.taskRun}`" />
        </div>
      </main>
      <ApduLogPanel v-if="logShown" />
    </div>
    <AuthDialog />
    <ToastHost />
  </div>
</template>
