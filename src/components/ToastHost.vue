<script setup lang="ts">
// Renders toast notifications in the bottom-right corner.
import { CircleCheck, CircleX, Info, TriangleAlert, X } from '@lucide/vue';
import { dismissToast, toasts } from '../state/toasts';
import { swHex } from '../lib/hex';
import { describeSw } from '../lib/sw';

const ICONS = { ok: CircleCheck, info: Info, warn: TriangleAlert, error: CircleX } as const;
const TONES = { ok: 'text-ok', info: 'text-info', warn: 'text-warn', error: 'text-danger' } as const;
</script>

<template>
  <div class="pointer-events-none fixed right-4 bottom-4 z-[60] flex w-[380px] flex-col gap-2" aria-live="polite">
    <TransitionGroup
      enter-active-class="transition duration-200 ease-out"
      enter-from-class="translate-y-2 opacity-0"
      leave-active-class="transition duration-150 ease-in"
      leave-to-class="opacity-0"
    >
      <div
        v-for="t in toasts"
        :key="t.id"
        class="pointer-events-auto flex items-start gap-3 rounded-xl border bg-surface px-3.5 py-3 shadow-pop"
        :class="t.kind === 'error' ? 'border-danger/40' : 'border-line'"
        role="status"
      >
        <component :is="ICONS[t.kind]" :size="18" class="mt-0.5 shrink-0" :class="TONES[t.kind]" />
        <div class="min-w-0 flex-1">
          <p class="font-semibold">{{ t.title }}</p>
          <p v-if="t.message" class="mt-0.5 break-words text-muted">{{ t.message }}</p>
          <p v-if="t.sw !== null" class="mt-1.5">
            <span class="chip chip-danger mono">SW {{ swHex(t.sw) }}</span>
            <span v-if="describeSw(t.sw)" class="ml-2 text-xs text-subtle">{{ describeSw(t.sw) }}</span>
          </p>
        </div>
        <button class="btn btn-ghost btn-sm btn-icon -mt-1 -mr-1" aria-label="Dismiss" @click="dismissToast(t.id)">
          <X :size="14" />
        </button>
      </div>
    </TransitionGroup>
  </div>
</template>
