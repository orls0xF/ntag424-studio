<script setup lang="ts">
// Top status bar in plain words: reader, tag on the reader or not, and whether
// "Your keys" (the vault) is locked. The session chip appears only while the
// Advanced sidebar group is open.
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import {
  ChevronDown, CreditCard, KeyRound, LoaderCircle, Lock, LockOpen, LogOut, Plug, RefreshCw, Unplug, Usb,
} from '@lucide/vue';
import { app, cardReady, connectReader, disconnectReader, goTo, logout, openAuth, refreshReader, refreshVault, run, tagUid } from '../state/app';
import * as api from '../lib/api';
import { isDemo, loadMock } from '../lib/bridge';
import type { DemoPreset } from '../lib/mock';

const readerMenu = ref(false);
const menuRoot = ref<HTMLElement | null>(null);

function onDocClick(e: MouseEvent) {
  if (readerMenu.value && menuRoot.value && !menuRoot.value.contains(e.target as Node)) readerMenu.value = false;
}
function onKey(e: KeyboardEvent) {
  if (e.key === 'Escape') readerMenu.value = false;
}
onMounted(() => {
  document.addEventListener('mousedown', onDocClick);
  document.addEventListener('keydown', onKey);
});
onBeforeUnmount(() => {
  document.removeEventListener('mousedown', onDocClick);
  document.removeEventListener('keydown', onKey);
});

const readerName = computed(() => {
  if (app.reader?.connected) return 'Reader connected';
  return app.reader?.readers.length ? 'Reader not connected' : 'No reader';
});

const vaultLabel = computed(() => {
  if (app.vault?.unlocked) return 'Your keys: unlocked';
  return app.vault?.exists ? 'Your keys: locked' : 'Your keys: not set up';
});

async function lockVault() {
  await run(() => api.vaultLock(), { success: 'Your keys are locked', noSessionSync: true });
  await refreshVault();
}

// Demo-only: simulate removing or placing the tag, or swapping it for a tag in another state.
const demoCard = ref(true);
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
  demoCard.value = !m.demoControls.cardPresent();
  m.demoControls.setCardPresent(demoCard.value);
}
async function loadDemoPreset() {
  const m = await loadMock();
  m.demoControls.loadPreset(demoPreset.value);
  demoCard.value = true;
}
</script>

<template>
  <header class="flex h-14 shrink-0 items-center gap-2 border-b border-line bg-surface px-4 whitespace-nowrap">
    <!-- Reader -->
    <div ref="menuRoot" class="relative">
      <button
        class="btn btn-sm h-8 gap-2"
        :aria-expanded="readerMenu"
        aria-haspopup="dialog"
        :title="app.reader?.connected ?? 'Choose a reader'"
        @click="readerMenu = !readerMenu"
      >
        <span class="size-2 rounded-full" :class="app.reader?.connected ? 'bg-ok' : 'bg-subtle'" />
        <Usb :size="14" class="text-muted" />
        <span class="max-w-[90px] truncate xl:max-w-[150px] 2xl:max-w-[260px]">{{ readerName }}</span>
        <ChevronDown :size="13" class="text-subtle" />
      </button>
      <div v-if="readerMenu" role="dialog" aria-label="Readers" class="absolute top-10 left-0 z-40 w-[380px] rounded-xl border border-line bg-surface p-2 shadow-pop">
        <div class="flex items-center justify-between px-2 pt-1 pb-2">
          <span class="section-label">Readers</span>
          <button class="btn btn-ghost btn-sm" @click="refreshReader"><RefreshCw :size="13" /> Refresh</button>
        </div>
        <p v-if="!app.reader?.readers.length" class="px-2 pb-2 text-muted">No reader found. Plug one in and refresh.</p>
        <div
          v-for="r in app.reader?.readers ?? []"
          :key="r.name"
          class="flex items-center gap-2 rounded-lg px-2 py-2 hover:bg-surface-2"
        >
          <span class="size-2 shrink-0 rounded-full" :class="r.name === app.reader?.connected ? 'bg-ok' : 'bg-line-strong'" />
          <div class="min-w-0 flex-1">
            <p class="truncate text-[13px]" :title="r.name">{{ r.name }}</p>
            <p class="text-xs text-subtle">{{ r.cardPresent ? 'Tag present' : 'No tag' }}<template v-if="r.atr && app.advancedOpen"> · ATR <span class="mono">{{ r.atr }}</span></template></p>
          </div>
          <button v-if="r.name === app.reader?.connected" class="btn btn-sm" @click="disconnectReader(); readerMenu = false">
            <Unplug :size="13" /> Disconnect
          </button>
          <button v-else class="btn btn-sm" @click="connectReader(r.name); readerMenu = false"><Plug :size="13" /> Connect</button>
        </div>
      </div>
    </div>

    <!-- Tag -->
    <div class="flex h-8 items-center gap-2 rounded-lg border border-line bg-surface-2 px-2.5">
      <span class="size-2 rounded-full" :class="cardReady ? 'bg-ok' : 'bg-subtle'" />
      <CreditCard :size="14" class="text-muted" />
      <template v-if="!app.reader?.connected"><span class="text-muted">No tag</span></template>
      <template v-else-if="!cardReady"><span class="text-muted">No tag on the reader</span></template>
      <template v-else-if="app.tagLoading"><LoaderCircle :size="13" class="spin text-muted" /><span class="text-muted">Reading the tag…</span></template>
      <template v-else>
        <span>Tag on the reader</span>
        <template v-if="app.advancedOpen && app.tag">
          <span class="mono text-xs text-subtle">{{ tagUid ?? app.tag.anticollisionUid }}</span>
          <span v-if="app.tag.randomIdLikely && !app.realUid" class="chip chip-warn h-5">Random ID</span>
        </template>
      </template>
    </div>

    <!-- Session (Advanced only) -->
    <div v-if="app.advancedOpen" class="flex h-8 items-center rounded-lg border" :class="app.session ? 'border-ok/30 bg-ok-soft' : 'border-line bg-surface-2'">
      <button class="flex h-full cursor-pointer items-center gap-2 px-2.5 disabled:cursor-not-allowed" :disabled="!cardReady" :title="app.session ? `Session key ${app.session.keyNo} · TI ${app.session.ti} · CmdCtr ${app.session.cmdCtr}` : 'Authenticate'" @click="openAuth(app.session?.keyNo ?? 0)">
        <KeyRound :size="14" :class="app.session ? 'text-ok' : 'text-muted'" />
        <span v-if="app.session">Key {{ app.session.keyNo }} <span class="mono hidden text-xs text-subtle 2xl:inline">TI {{ app.session.ti }} · ctr {{ app.session.cmdCtr }}</span></span>
        <span v-else class="text-muted">No session</span>
      </button>
      <button v-if="app.session" class="btn btn-ghost btn-sm btn-icon mr-0.5" title="End session" aria-label="End session" @click="logout">
        <LogOut :size="13" />
      </button>
    </div>

    <!-- Vault -->
    <div class="flex h-8 items-center rounded-lg border" :class="app.vault?.unlocked ? 'border-ok/30 bg-ok-soft' : 'border-line bg-surface-2'">
      <button class="flex h-full cursor-pointer items-center gap-2 px-2.5" title="Open “Your keys”" @click="goTo('vault')">
        <LockOpen v-if="app.vault?.unlocked" :size="14" class="text-ok" />
        <Lock v-else :size="14" class="text-muted" />
        <span :class="app.vault?.unlocked ? '' : 'text-muted'" :title="app.vault?.path ?? undefined">{{ vaultLabel }}</span>
      </button>
      <button v-if="app.vault?.unlocked" class="btn btn-ghost btn-sm btn-icon mr-0.5" title="Lock your keys" aria-label="Lock your keys" @click="lockVault">
        <Lock :size="13" />
      </button>
    </div>

    <div class="flex-1" />

    <div v-if="isDemo" class="flex h-8 items-center gap-1 rounded-lg bg-violet-soft text-violet xl:pl-2.5" title="Not running inside Tauri: commands go to an in-memory simulation">
      <span class="hidden text-xs font-medium xl:inline">Demo mode</span>
      <select v-model="demoPreset" class="select h-7 w-[176px] border-transparent bg-transparent text-xs text-violet" aria-label="Demo tag" title="Swap the simulated tag for one in another state" :disabled="!app.reader?.connected" @change="loadDemoPreset">
        <option v-for="p in demoPresets" :key="p.id" :value="p.id">{{ p.label }}</option>
      </select>
      <button class="btn btn-ghost btn-sm text-violet" :disabled="!app.reader?.connected" @click="toggleDemoCard">
        {{ demoCard ? 'Remove tag' : 'Place tag' }}
      </button>
    </div>
  </header>
</template>
