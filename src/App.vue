<script setup lang="ts">
// Application shell: sidebar, status bar, the active view, the APDU log and
// global overlays (authentication dialog, toasts). Also wires keyboard shortcuts.
import { computed, onBeforeUnmount, onMounted, type Component } from 'vue';
import AppSidebar from './components/AppSidebar.vue';
import StatusBar from './components/StatusBar.vue';
import ApduLogPanel from './components/ApduLogPanel.vue';
import AuthDialog from './components/AuthDialog.vue';
import ToastHost from './components/ToastHost.vue';
import { NAV } from './components/nav';
import OverviewView from './views/OverviewView.vue';
import FilesView from './views/FilesView.vue';
import SunView from './views/SunView.vue';
import KeysView from './views/KeysView.vue';
import ConfigView from './views/ConfigView.vue';
import VaultView from './views/VaultView.vue';
import ConsoleView from './views/ConsoleView.vue';
import { app, boot, goTo, setLogOpen, type ViewId } from './state/app';

const VIEWS: Record<ViewId, Component> = {
  overview: OverviewView,
  files: FilesView,
  sun: SunView,
  keys: KeysView,
  config: ConfigView,
  vault: VaultView,
  console: ConsoleView,
};
const current = computed(() => VIEWS[app.view]);

function onKey(e: KeyboardEvent) {
  const mod = e.metaKey || e.ctrlKey;
  if (!mod || e.altKey) return;
  if (/^[1-7]$/.test(e.key)) {
    e.preventDefault();
    goTo(NAV[Number(e.key) - 1].id);
  } else if (e.key.toLowerCase() === 'j') {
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
            <component :is="current" :key="app.view" />
          </KeepAlive>
        </div>
      </main>
      <ApduLogPanel />
    </div>
    <AuthDialog />
    <ToastHost />
  </div>
</template>
