<script setup lang="ts">
// Slim top bar of the chip screen: reader (with the reader menu), tag on the
// reader, the unlocked key ("Unlocked with: Key N", with Lock again), and on
// the right the demo controls (browser demo only), "Your keys" (vault drawer),
// the command log drawer, the theme toggle and Settings.
import { forgetConfigFacts } from './chipConfig';
import { forgetKnownKeys } from '../state/knownKeys';
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import { ChevronDown, Cpu, Hand, Lock, LockOpen, Moon, Nfc, Plug, RadioTower, RefreshCw, ScrollText, Settings, Sun, TriangleAlert, Unplug, Usb, X } from '@lucide/vue';
import { app, cardReady, connectReader, disconnectReader, refreshReader, refreshVault, run, toggleDrawer } from '../state/app';
import { apduLog } from '../state/apduLog';
import { theme, toggleTheme } from '../state/theme';
import { toast } from '../state/toasts';
import * as api from '../lib/api';
import { isDemo, loadMock } from '../lib/bridge';
import type { DemoPreset } from '../lib/mock';
import { activeKey, lockAgain, readTapCounter, select, summary } from './chipState';
import { safetyIssues } from './safety';
import { keyColor, keyInk, keyShort } from './keys';
import KeyMark from './KeyMark.vue';

const readerMenu = ref(false);
const menuRoot = ref<HTMLElement | null>(null);

function onDocClick(e: MouseEvent) {
  if (readerMenu.value && menuRoot.value && !menuRoot.value.contains(e.target as Node)) readerMenu.value = false;
}
function onKey(e: KeyboardEvent) {
  if (e.key === 'Escape' && readerMenu.value) {
    readerMenu.value = false;
    e.stopPropagation();
  }
}
onMounted(() => {
  document.addEventListener('mousedown', onDocClick);
  document.addEventListener('keydown', onKey, true);
});
onBeforeUnmount(() => {
  document.removeEventListener('mousedown', onDocClick);
  document.removeEventListener('keydown', onKey, true);
});

const readerLabel = computed(() => {
  if (app.reader?.connected) return 'Reader';
  return app.reader?.readers.length ? 'Reader not connected' : 'No reader';
});

async function lockVault() {
  await run(() => api.vaultLock(), { success: 'Your keys locked', noSessionSync: true });
  await refreshVault();
}

// Demo only: swap the simulated tag, take it off the reader, or tap it with a "phone".
const demoPresets = ref<{ id: DemoPreset; label: string }[]>([]);
const demoPreset = ref<DemoPreset>('secure-link');
if (isDemo) {
  void loadMock().then((m) => {
    demoPresets.value = m.DEMO_PRESETS;
    demoPreset.value = m.demoControls.preset();
  });
}
async function toggleDemoCard() {
  const m = await loadMock();
  m.demoControls.setCardPresent(!m.demoControls.cardPresent());
}
/** Swaps the simulated tag quietly (no "Tag removed" toast, no "Place a tag" card in between). */
async function loadDemoPreset() {
  const m = await loadMock();
  app.swapping = true;
  m.demoControls.loadPreset(demoPreset.value);
  forgetConfigFacts();
  forgetKnownKeys();
  setTimeout(() => (app.swapping = false), 3000);
}
async function phoneTap() {
  const m = await loadMock();
  const url = await m.demoControls.tap();
  if (url) toast('info', 'External NDEF read', url);
  // An external reader read the NDEF file: the SDM read counter moved on. Read the counter (this does not count as a tap).
  // The link shown on the chip stays the one this app read last.
  void readTapCounter();
}
</script>

<template>
  <header class="topbar flex h-12 min-w-0 shrink-0 items-center gap-2 overflow-hidden border-b border-line bg-surface px-3 whitespace-nowrap">
    <div class="mr-1 flex shrink-0 items-center gap-2 pl-1">
      <span class="logo"><Cpu :size="15" /></span>
      <span class="hidden text-[13px] font-semibold tracking-tight xl:inline">NTAG 424 Studio</span>
    </div>

    <!-- Reader -->
    <div ref="menuRoot" class="relative shrink-0">
      <button class="pill" :aria-expanded="readerMenu" aria-haspopup="dialog" :title="app.reader?.connected ?? 'Choose a reader'" @click="readerMenu = !readerMenu">
        <span class="dot" :class="app.reader?.connected ? 'bg-ok' : 'bg-subtle'" />
        <Usb :size="13" class="text-muted" />
        {{ readerLabel }}
        <ChevronDown :size="12" class="text-subtle" />
      </button>
      <div v-if="readerMenu" role="dialog" aria-label="Readers" class="absolute top-10 left-0 z-50 w-[380px] rounded-xl border border-line bg-surface p-2 shadow-pop">
        <div class="flex items-center justify-between px-2 pt-1 pb-2">
          <span class="section-label">Readers</span>
          <button class="btn btn-ghost btn-sm" @click="refreshReader"><RefreshCw :size="13" /> Refresh</button>
        </div>
        <p v-if="!app.reader?.readers.length" class="px-2 pb-2 text-muted">No reader found.</p>
        <div v-for="r in app.reader?.readers ?? []" :key="r.name" class="flex items-center gap-2 rounded-lg px-2 py-2 hover:bg-surface-2">
          <span class="size-2 shrink-0 rounded-full" :class="r.name === app.reader?.connected ? 'bg-ok' : 'bg-line-strong'" />
          <div class="min-w-0 flex-1">
            <p class="truncate text-[13px]" :title="r.name">{{ r.name }}</p>
            <p class="text-xs text-subtle">{{ r.cardPresent ? 'Tag present' : 'No tag' }}</p>
          </div>
          <button v-if="r.name === app.reader?.connected" class="btn btn-sm" @click="disconnectReader(); readerMenu = false"><Unplug :size="13" /> Disconnect</button>
          <button v-else class="btn btn-sm" @click="connectReader(r.name); readerMenu = false"><Plug :size="13" /> Connect</button>
        </div>
      </div>
    </div>

    <!-- Tag -->
    <div class="pill is-static shrink-0">
      <span class="dot" :class="cardReady ? 'bg-ok' : 'bg-subtle'" />
      {{ !app.reader?.connected ? 'No tag' : cardReady ? (summary.loading ? 'Reading…' : 'Tag present') : 'No tag' }}
    </div>

    <!-- Unlocked key -->
    <div v-if="cardReady" class="pill is-static key-pill shrink-0" :class="{ on: activeKey !== null }" :style="activeKey !== null ? { '--kc': keyColor(activeKey), color: keyInk(activeKey) } : undefined">
      <template v-if="activeKey !== null">
        <KeyMark :key-no="activeKey" :length="28" />
        <span><span class="hidden text-muted min-[1600px]:inline">Unlocked with: </span><b>{{ keyShort(activeKey) }}</b></span>
        <button type="button" class="relock" title="Lock again" aria-label="Lock again" @click="lockAgain"><X :size="12" :stroke-width="2.6" /></button>
      </template>
      <template v-else><Lock :size="13" class="text-subtle" /> <span class="text-muted">No key unlocked</span></template>
    </div>

    <!-- Is my tag safe? -->
    <button
      v-if="safetyIssues.length"
      type="button"
      class="pill warn-pill shrink-0"
      :title="safetyIssues.map((i) => i.text).join('\n')"
      @click="select(null)"
    >
      <TriangleAlert :size="13" /> {{ safetyIssues.length }} to fix
    </button>

    <div class="min-w-2 flex-1" />

    <div v-if="isDemo" class="demo min-w-0 shrink overflow-hidden" title="Browser demo: simulated tag">
      <span class="hidden text-[11px] font-semibold min-[1600px]:inline">Demo</span>
      <select v-model="demoPreset" class="select h-7 w-[180px] border-transparent bg-transparent text-xs text-violet" aria-label="Demo preset" title="Demo preset" :disabled="!app.reader?.connected" @change="loadDemoPreset">
        <option v-for="p in demoPresets" :key="p.id" :value="p.id">{{ p.label }}</option>
      </select>
      <button class="btn btn-ghost btn-sm text-violet" :disabled="!cardReady" title="Simulate an external NDEF read" aria-label="Simulate an external NDEF read" @click="phoneTap"><RadioTower :size="13" /><span class="hidden min-[1600px]:inline">NDEF read</span></button>
      <button
        class="btn btn-ghost btn-sm text-violet"
        :disabled="!app.reader?.connected"
        :title="app.reader?.cardPresent ? 'Remove tag' : 'Place tag'"
        :aria-label="app.reader?.cardPresent ? 'Remove tag' : 'Place tag'"
        @click="toggleDemoCard"
      >
        <Hand v-if="app.reader?.cardPresent" :size="13" /><Nfc v-else :size="13" />
        <span class="hidden min-[1600px]:inline">{{ app.reader?.cardPresent ? 'Remove tag' : 'Place tag' }}</span>
      </button>
    </div>

    <!-- Vault -->
    <div class="pill is-static shrink-0 p-0" :class="app.vault?.unlocked ? 'vault-on' : ''">
      <button class="flex h-full items-center gap-1.5 pr-1 pl-2.5" title="Your keys (V)" @click="toggleDrawer('vault')">
        <LockOpen v-if="app.vault?.unlocked" :size="13" class="text-ok" />
        <Lock v-else :size="13" class="text-muted" />
        Your keys
      </button>
      <button v-if="app.vault?.unlocked" class="btn btn-ghost btn-sm btn-icon mr-0.5 size-6" title="Lock your keys" aria-label="Lock your keys" @click="lockVault"><Lock :size="12" /></button>
      <span v-else class="pr-2.5" />
    </div>

    <!-- Command log -->
    <button class="pill shrink-0" :class="{ active: app.drawer === 'log' || app.drawer === 'console' }" title="Command log (L)" aria-label="Command log" @click="toggleDrawer('log')">
      <ScrollText :size="13" class="text-muted" />
      <span class="hidden min-[1600px]:inline">Commands</span>
      <span class="count">{{ apduLog.length }}</span>
    </button>

    <button class="btn btn-ghost btn-sm btn-icon shrink-0" :title="theme === 'dark' ? 'Light theme' : 'Dark theme'" aria-label="Switch theme" @click="toggleTheme">
      <Sun v-if="theme === 'dark'" :size="15" />
      <Moon v-else :size="15" />
    </button>
    <button class="btn btn-ghost btn-sm btn-icon shrink-0" :class="{ 'text-accent': app.drawer === 'settings' }" title="Settings (,)" aria-label="Settings" @click="toggleDrawer('settings')"><Settings :size="15" /></button>
  </header>
</template>

<style scoped>
.logo {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  border-radius: 8px;
  color: #1b1405;
  background: linear-gradient(135deg, var(--brass-hi), var(--brass));
}
.pill {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 30px;
  padding: 0 10px;
  border-radius: 9px;
  border: 1px solid var(--c-border);
  background: var(--c-surface-2);
  font-size: 12.5px;
  color: var(--c-fg);
  cursor: pointer;
  transition: border-color 0.15s, background 0.15s;
}
.pill:hover:not(.is-static) {
  border-color: var(--c-border-strong);
}
.pill.is-static {
  cursor: default;
}
.pill.is-static button {
  cursor: pointer;
}
.pill.active {
  border-color: var(--c-accent);
  background: var(--c-accent-soft);
}
.dot {
  width: 7px;
  height: 7px;
  border-radius: 99px;
}
.key-pill.on {
  border-color: color-mix(in srgb, var(--kc) 55%, transparent);
  background: color-mix(in srgb, var(--kc) 12%, transparent);
}
.relock {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 18px;
  height: 18px;
  margin-right: -4px;
  border-radius: 5px;
}
.relock:hover {
  background: color-mix(in srgb, var(--kc) 25%, transparent);
}
.warn-pill {
  color: var(--c-warn);
  border-color: color-mix(in srgb, var(--c-warn) 40%, transparent);
  background: var(--c-warn-soft);
}
.vault-on {
  border-color: color-mix(in srgb, var(--c-ok) 35%, transparent);
  background: var(--c-ok-soft);
}
.count {
  min-width: 20px;
  padding: 0 5px;
  border-radius: 6px;
  font: 500 10.5px/16px var(--font-mono);
  text-align: center;
  color: var(--c-muted);
  background: var(--c-surface-3);
}
.demo {
  display: flex;
  align-items: center;
  gap: 2px;
  height: 30px;
  padding-left: 10px;
  border-radius: 9px;
  color: var(--c-violet);
  background: var(--c-violet-soft);
}
</style>
