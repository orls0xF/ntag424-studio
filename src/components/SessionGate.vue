<script setup lang="ts">
// Inline notice for actions that need an authenticated session with a given
// key. Shows the current state and a shortcut to authenticate.
import { computed } from 'vue';
import { KeyRound, LogIn, ShieldCheck } from '@lucide/vue';
import { app, cardReady, openAuth } from '../state/app';

const props = withDefaults(defineProps<{ keyNo: number | null; what?: string }>(), { what: 'This action' });

const ok = computed(() => !!app.session && (props.keyNo === null || app.session.keyNo === props.keyNo));
</script>

<template>
  <div
    class="flex items-center justify-between gap-3 rounded-lg border px-3 py-2"
    :class="ok ? 'border-ok/30 bg-ok-soft' : 'border-warn/30 bg-warn-soft'"
  >
    <div class="flex min-w-0 items-center gap-2">
      <ShieldCheck v-if="ok" :size="16" class="shrink-0 text-ok" />
      <KeyRound v-else :size="16" class="shrink-0 text-warn" />
      <span v-if="ok" class="truncate">Authenticated with key {{ app.session?.keyNo }}.</span>
      <span v-else class="truncate">
        {{ what }} needs a session with {{ keyNo === null ? 'any key' : `key ${keyNo}` }}<template v-if="app.session"> (current: key {{ app.session.keyNo }})</template>.
      </span>
    </div>
    <button v-if="!ok" class="btn btn-sm" :disabled="!cardReady" @click="openAuth(keyNo ?? 0)">
      <LogIn :size="14" /> Authenticate
    </button>
  </div>
</template>
