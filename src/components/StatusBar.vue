<script setup lang="ts">
// Top status bar: reader, tag, session and vault chips with quick actions.
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import {
  ChevronDown, CreditCard, KeyRound, LoaderCircle, Lock, LockOpen, LogOut, Plug, RefreshCw, Unplug, Usb,
} from '@lucide/vue';
import { app, cardReady, connectReader, disconnectReader, goTo, loadTag, logout, openAuth, refreshReader, refreshVault, run, tagUid } from '../state/app';
import * as api from '../lib/api';
import { isDemo, loadMock } from '../lib/bridge';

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
  const n = app.reader?.connected;
  if (!n) return app.reader?.readers.length ? 'Not connected' : 'No reader';
  return n.length > 34 ? n.slice(0, 32) + '…' : n;
});

async function lockVault() {
  await run(() => api.vaultLock(), { success: 'Vault locked', noSessionSync: true });
  await refreshVault();
}

// Demo-only: simulate removing or placing the tag.
const demoCard = ref(true);
async function toggleDemoCard() {
  const m = await loadMock();
  demoCard.value = !m.demoControls.cardPresent();
  m.demoControls.setCardPresent(demoCard.value);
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
        :title="app.reader?.connected ?? 'Reader'"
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
        <p v-if="!app.reader?.readers.length" class="px-2 pb-2 text-muted">No PC/SC reader found. Plug one in and refresh.</p>
        <div
          v-for="r in app.reader?.readers ?? []"
          :key="r.name"
          class="flex items-center gap-2 rounded-lg px-2 py-2 hover:bg-surface-2"
        >
          <span class="size-2 shrink-0 rounded-full" :class="r.name === app.reader?.connected ? 'bg-ok' : 'bg-line-strong'" />
          <div class="min-w-0 flex-1">
            <p class="truncate text-[13px]" :title="r.name">{{ r.name }}</p>
            <p class="text-xs text-subtle">{{ r.cardPresent ? 'Card present' : 'No card' }}<template v-if="r.atr"> · ATR <span class="mono">{{ r.atr }}</span></template></p>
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
      <CreditCard :size="14" class="text-muted" />
      <template v-if="!app.reader?.connected"><span class="text-muted">No reader</span></template>
      <template v-else-if="!cardReady"><span class="text-muted">No tag on the reader</span></template>
      <template v-else-if="app.tagLoading"><LoaderCircle :size="13" class="spin text-muted" /><span class="text-muted">Reading tag…</span></template>
      <template v-else-if="app.tag">
        <span class="mono">{{ tagUid ?? app.tag.anticollisionUid }}</span>
        <span v-if="app.tag.randomIdLikely && !app.realUid" class="chip chip-warn h-5">Random ID</span>
        <span class="hidden text-xs text-subtle 2xl:inline">{{ app.tag.version.productName }}</span>
      </template>
      <template v-else><span class="text-muted">Tag present</span></template>
      <button v-if="cardReady" class="btn btn-ghost btn-sm btn-icon -mr-1.5" title="Re-read tag info" aria-label="Re-read tag info" :disabled="app.tagLoading" @click="loadTag">
        <RefreshCw :size="13" />
      </button>
    </div>

    <!-- Session -->
    <div class="flex h-8 items-center rounded-lg border" :class="app.session ? 'border-ok/30 bg-ok-soft' : 'border-line bg-surface-2'">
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
      <button class="flex h-full cursor-pointer items-center gap-2 px-2.5" title="Open the vault view" @click="goTo('vault')">
        <LockOpen v-if="app.vault?.unlocked" :size="14" class="text-ok" />
        <Lock v-else :size="14" class="text-muted" />
        <span :class="app.vault?.unlocked ? '' : 'text-muted'" :title="app.vault?.path ?? undefined">Vault {{ app.vault?.unlocked ? 'unlocked' : app.vault?.exists ? 'locked' : 'not set' }}</span>
      </button>
      <button v-if="app.vault?.unlocked" class="btn btn-ghost btn-sm btn-icon mr-0.5" title="Lock the vault" aria-label="Lock the vault" @click="lockVault">
        <Lock :size="13" />
      </button>
    </div>

    <div class="flex-1" />

    <div v-if="isDemo" class="flex h-8 items-center gap-1 rounded-lg bg-violet-soft text-violet 2xl:pl-2.5" title="Not running inside Tauri: commands go to an in-memory simulation">
      <span class="hidden text-xs font-medium 2xl:inline">Demo mode</span>
      <button class="btn btn-ghost btn-sm text-violet" :disabled="!app.reader?.connected" @click="toggleDemoCard">
        {{ demoCard ? 'Remove tag' : 'Place tag' }}
      </button>
    </div>
  </header>
</template>
