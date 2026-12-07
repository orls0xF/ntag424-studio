<script setup lang="ts">
// APDU Console: send raw command APDUs with validation, decoder hints,
// history (arrow keys) and a confirmation for commands that can permanently
// change the tag (ChangeKey, ChangeFileSettings, SetConfiguration).
import { computed, ref } from 'vue';
import { CornerDownLeft, CreditCard, LoaderCircle, SquareTerminal, Trash2, TriangleAlert } from '@lucide/vue';
import * as api from '../lib/api';
import { CONFIRM } from '../lib/api';
import type { RawApduResult } from '../lib/types';
import { decodeApdu, validateApdu } from '../lib/apduDecode';
import { normalizeHex, spacedHex } from '../lib/hex';
import { app, call, cardReady } from '../state/app';
import { toast, toastError } from '../state/toasts';
import { toAppError } from '../lib/errors';
import ConfirmDialog from '../components/ConfirmDialog.vue';
import CopyButton from '../components/CopyButton.vue';
import EmptyState from '../components/EmptyState.vue';
import PageHeader from '../components/PageHeader.vue';
import { keyShort } from '../chip/keys';
import SwBadge from '../components/SwBadge.vue';

const EXAMPLES = [
  { label: 'GetVersion', hex: '90 60 00 00 00' },
  { label: 'Next frame', hex: '90 AF 00 00 00' },
  { label: 'Select NDEF app', hex: '00 A4 04 00 07 D2 76 00 00 85 01 01 00' },
  { label: 'GetFileSettings 02', hex: '90 F5 00 00 01 02 00' },
  { label: 'GetKeyVersion 0', hex: '90 64 00 00 01 00 00' },
  { label: 'Reader UID', hex: 'FF CA 00 00 00' },
];

interface Sent {
  id: number;
  at: string;
  cmd: string;
  name: string | null;
  result: RawApduResult | null;
  error: string | null;
}

const input = ref('');
const history = ref<string[]>([]);
const histIndex = ref<number | null>(null);
const results = ref<Sent[]>([]);
const sending = ref(false);
const confirmOpen = ref(false);
let nextId = 1;

const validation = computed(() => validateApdu(input.value));
const hint = computed(() => (validation.value.ok ? decodeApdu(input.value) : null));

function onKey(e: KeyboardEvent) {
  if (e.key === 'ArrowUp' && history.value.length) {
    e.preventDefault();
    histIndex.value = histIndex.value === null ? history.value.length - 1 : Math.max(0, histIndex.value - 1);
    input.value = spacedHex(history.value[histIndex.value]);
  } else if (e.key === 'ArrowDown' && histIndex.value !== null) {
    e.preventDefault();
    if (histIndex.value >= history.value.length - 1) {
      histIndex.value = null;
      input.value = '';
    } else {
      histIndex.value += 1;
      input.value = spacedHex(history.value[histIndex.value]);
    }
  }
}

function submit() {
  if (!validation.value.ok || sending.value) return;
  if (hint.value?.needsConfirm) confirmOpen.value = true;
  else void send(null);
}

/** A dialog over the chip is in the middle of its own commands: a raw command now would break it. */
const taskBusy = computed(() => !!app.modal?.busy);

async function send(phrase: string | null) {
  if (taskBusy.value) return;
  const hex = normalizeHex(input.value);
  sending.value = true;
  const entry: Sent = { id: nextId++, at: new Date().toLocaleTimeString('en-GB'), cmd: hex, name: hint.value?.name ?? null, result: null, error: null };
  try {
    const r = await call(() => api.apduRaw(hex, phrase));
    entry.result = r;
    if (r.sessionDropped) toast('warn', 'Key locked again', 'A typed command ends the unlocked key’s session. Unlock the key again to go on.');
  } catch (e) {
    const err = toAppError(e);
    entry.error = err.message;
    toastError(err, 'Typed command');
  } finally {
    sending.value = false;
  }
  results.value.unshift(entry);
  if (results.value.length > 200) results.value.length = 200;
  if (history.value[history.value.length - 1] !== hex) history.value.push(hex);
  if (history.value.length > 100) history.value.shift();
  histIndex.value = null;
  confirmOpen.value = false;
}

const RISK_CHIP = { info: 'chip-info', write: 'chip-warn', danger: 'chip-danger' } as const;
</script>

<template>
  <div>
    <PageHeader title="Raw console" subtitle="Type commands (APDUs) for the tag yourself." />

    <div class="banner banner-warn mb-4">
      <TriangleAlert :size="16" class="mt-0.5 shrink-0 text-warn" />
      <div>
        <p class="font-medium">For experts. What you type goes straight to the tag, without the app’s safety checks.</p>
        <p class="text-muted">
          Sending anything locks the unlocked key again (the app cannot follow a session it did not drive). Commands that can change the tag for
          good (keys, file rules, chip settings) ask you to type {{ CONFIRM.console }} first.
        </p>
      </div>
    </div>

    <EmptyState v-if="!cardReady" :icon="CreditCard" title="No tag on the reader" text="Place a tag on the reader to send it commands." />

    <div v-else class="grid grid-cols-1 gap-4 2xl:grid-cols-[1.2fr_1fr]">
      <section class="card">
        <div class="card-header">
          <h2 class="card-title"><SquareTerminal :size="15" /> Type a command</h2>
          <span v-if="app.session" class="chip chip-warn">Sending locks {{ keyShort(app.session.keyNo) }} again</span>
        </div>
        <div class="card-body space-y-3">
          <form class="flex gap-2" @submit.prevent="submit">
            <input
              v-model="input"
              class="input mono h-9 flex-1"
              :class="{ invalid: !!validation.error }"
              placeholder="90 60 00 00 00"
              spellcheck="false"
              autocomplete="off"
              aria-label="Command in hex"
              autofocus
              @keydown="onKey"
            />
            <button type="submit" class="btn btn-primary h-9" :disabled="!validation.ok || sending || taskBusy" :title="taskBusy ? 'Wait until the dialog over the chip has finished talking to the tag' : undefined">
              <LoaderCircle v-if="sending" :size="14" class="spin" /><CornerDownLeft v-else :size="14" /> Send
            </button>
          </form>
          <div class="flex min-h-5 items-center gap-3 text-xs">
            <span v-if="validation.error" class="text-danger">{{ validation.error }}</span>
            <span v-else-if="validation.bytes" class="text-subtle">{{ validation.bytes }} bytes</span>
            <span v-if="validation.warning" class="text-warn">{{ validation.warning }}</span>
            <span class="flex-1" />
            <span class="text-subtle"><span class="kbd">↑</span> <span class="kbd">↓</span> history · <span class="kbd">Enter</span> send</span>
          </div>
          <div v-if="hint" class="rounded-lg border p-3" :class="hint.risk === 'danger' ? 'border-danger/40 bg-danger-soft' : 'border-line bg-surface-2'">
            <div class="flex items-center gap-2">
              <span class="chip" :class="RISK_CHIP[hint.risk]">{{ hint.risk === 'danger' ? 'Dangerous' : hint.risk === 'write' ? 'Writes' : 'Read only' }}</span>
              <span class="font-semibold">{{ hint.name }}</span>
            </div>
            <p class="mt-1 text-muted">{{ hint.description }}</p>
            <ul v-if="hint.details.length" class="mt-1 text-xs text-muted">
              <li v-for="d in hint.details" :key="d">• {{ d }}</li>
            </ul>
          </div>
          <p v-else-if="validation.ok" class="text-xs text-subtle">The app does not know this command, so it cannot describe it.</p>
          <div>
            <p class="section-label mb-1.5">Examples</p>
            <div class="flex flex-wrap gap-1.5">
              <button v-for="x in EXAMPLES" :key="x.label" type="button" class="btn btn-sm" :title="x.hex" @click="input = x.hex">{{ x.label }}</button>
            </div>
          </div>
          <div v-if="history.length">
            <p class="section-label mb-1.5">History</p>
            <div class="max-h-36 space-y-0.5 overflow-y-auto">
              <button
                v-for="(h, i) in [...history].reverse()"
                :key="i"
                type="button"
                class="block w-full cursor-pointer truncate rounded px-2 py-1 text-left font-mono text-[12px] text-muted hover:bg-surface-2 hover:text-fg"
                @click="input = spacedHex(h)"
              >
                {{ spacedHex(h) }}
              </button>
            </div>
          </div>
        </div>
      </section>

      <section class="card">
        <div class="card-header">
          <h2 class="card-title">Answers</h2>
          <button class="btn btn-ghost btn-sm" :disabled="!results.length" @click="results = []"><Trash2 :size="13" /> Clear</button>
        </div>
        <div class="card-body">
          <p v-if="!results.length" class="text-muted">The tag’s answers appear here, newest first. Everything is also in the command log.</p>
          <div class="space-y-2">
            <div v-for="r in results" :key="r.id" class="rounded-lg border border-line p-3">
              <div class="flex items-center gap-2 text-xs">
                <span class="text-subtle">{{ r.at }}</span>
                <span v-if="r.name" class="font-medium">{{ r.name }}</span>
                <span class="flex-1" />
                <span v-if="r.result?.sessionDropped" class="chip chip-warn h-5">key locked again</span>
                <SwBadge v-if="r.result" :sw="r.result.sw" show-text />
              </div>
              <button type="button" class="mt-1.5 block w-full cursor-pointer text-left font-mono text-[12px] text-accent hover:underline" title="Load into the input" @click="input = spacedHex(r.cmd)">
                &gt; {{ spacedHex(r.cmd) }}
              </button>
              <div v-if="r.result" class="mt-1 flex items-start gap-1">
                <p class="hex flex-1" :class="r.result.data ? 'text-fg' : 'text-subtle'">&lt; {{ r.result.data ? spacedHex(r.result.data) : '(no data, status only)' }}</p>
                <CopyButton v-if="r.result.data" :value="r.result.data" />
              </div>
              <p v-else-if="r.error" class="mt-1 text-xs text-danger">{{ r.error }}</p>
            </div>
          </div>
        </div>
      </section>
    </div>

    <ConfirmDialog
      :open="confirmOpen"
      :title="`Send ${hint?.name ?? 'command'}`"
      confirm-label="Send anyway"
      :phrase="CONFIRM.console"
      irreversible
      :busy="sending"
      @close="confirmOpen = false"
      @confirm="send"
    >
      <p>{{ hint?.description }}</p>
      <p class="mt-2 font-mono text-[12px] break-all">{{ spacedHex(input) }}</p>
      <p class="mt-2 text-muted">
        Typed here, the command skips every check of this app: no key is saved first, and there is no before-and-after of the rules. A wrong value
        can lock the tag for good.
      </p>
    </ConfirmDialog>
  </div>
</template>
