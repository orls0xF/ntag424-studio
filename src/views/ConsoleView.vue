<script setup lang="ts">
// APDU Console: send raw command APDUs with validation, decoder hints,
// history (arrow keys) and a confirmation for commands that can permanently
// change the tag (ChangeKey, ChangeFileSettings, SetConfiguration).
import { computed, ref, watch } from 'vue';
import { CornerDownLeft, CreditCard, LoaderCircle, SquareTerminal, Trash2, TriangleAlert } from '@lucide/vue';
import * as api from '../lib/api';
import { CONFIRM } from '../lib/api';
import type { CommMode, RawApduResult } from '../lib/types';
import { decodeApdu, validateApdu } from '../lib/apduDecode';
import { normalizeHex, spacedHex } from '../lib/hex';
import { app, call, cardReady } from '../state/app';
import { toast, toastError } from '../state/toasts';
import { toAppError } from '../lib/errors';
import ConfirmDialog from '../components/ConfirmDialog.vue';
import CopyButton from '../components/CopyButton.vue';
import EmptyState from '../components/EmptyState.vue';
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

// In session: a wrapped native APDU (90 CMD 00 00 Lc body 00) is sent with the
// session's secure messaging; the first `headerLen` body bytes stay plain.
const inSession = ref(false);
const smMode = ref<CommMode>('full');
const HEADER_LEN: Record<number, number> = { 0xc4: 1, 0x5f: 1, 0x5c: 1, 0xf5: 1, 0xf6: 1, 0x64: 1, 0x3c: 1, 0xad: 7, 0x8d: 7 };
const headerLen = ref(0);
const useSession = computed(() => inSession.value && !!app.session);
const native = computed(() => {
  const b = normalizeHex(input.value);
  if (!validation.value.ok || !b.startsWith('90') || b.length < 8) return null;
  const lc = b.length > 10 ? parseInt(b.slice(8, 10), 16) : 0;
  const body = b.slice(10, 10 + lc * 2);
  return { cmd: parseInt(b.slice(2, 4), 16), body };
});
watch(() => native.value?.cmd, (c) => (headerLen.value = c === undefined ? 0 : (HEADER_LEN[c] ?? 0)));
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
    const n = native.value;
    const r = await call(() =>
      useSession.value && n
        ? api.nativeInSession(n.cmd, n.body.slice(0, headerLen.value * 2), n.body.slice(headerLen.value * 2), smMode.value, api.ackFor(phrase))
        : api.apduRaw(hex, api.ackFor(phrase)),
    );
    entry.result = r;
    if (r.sessionDropped) toast('warn', 'Key relocked', 'Raw commands end the session.');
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
    <p class="banner banner-warn mb-4">
      <TriangleAlert :size="16" class="mt-0.5 shrink-0" />
      <span><b>Raw APDUs</b> · relocks the unlocked key · C4 / 5F / 5C need <span class="mono font-semibold">{{ CONFIRM.console }}</span></span>
    </p>

    <EmptyState v-if="!cardReady" :icon="CreditCard" title="No tag" />

    <div v-else class="grid grid-cols-1 gap-4 2xl:grid-cols-[1.2fr_1fr]">
      <section>
        <p class="info-title flex items-center gap-1.5"><SquareTerminal :size="13" /> C-APDU</p>
        <div class="space-y-3">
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
            <button type="submit" class="btn btn-primary h-9" :disabled="!validation.ok || sending || taskBusy || (useSession && !native)" :title="taskBusy ? 'Busy' : undefined">
              <LoaderCircle v-if="sending" :size="14" class="spin" /><CornerDownLeft v-else :size="14" /> Send
            </button>
          </form>
          <div v-if="app.session" class="flex flex-wrap items-center gap-3 text-xs">
            <label class="flex items-center gap-1.5"><input v-model="inSession" type="checkbox" class="checkbox" /> In session (key {{ app.session.keyNo }})</label>
            <template v-if="inSession">
              <select v-model="smMode" class="select h-7" aria-label="Secure messaging mode">
                <option value="plain">Plain</option>
                <option value="mac">MAC</option>
                <option value="full">Full</option>
              </select>
              <label class="flex items-center gap-1.5">Header <input v-model.number="headerLen" type="number" min="0" max="255" class="input mono h-7 w-14" /> bytes</label>
              <span v-if="!native" class="text-warn">90 CMD 00 00 Lc … 00</span>
            </template>
          </div>
          <div class="flex min-h-5 items-center gap-3 text-xs">
            <span v-if="validation.error" class="text-danger">{{ validation.error }}</span>
            <span v-else-if="validation.bytes" class="text-subtle">{{ validation.bytes }} bytes</span>
            <span v-if="validation.warning" class="text-warn">{{ validation.warning }}</span>
            <span class="flex-1" />
            <span class="text-subtle"><span class="kbd">↑</span> <span class="kbd">↓</span> · <span class="kbd">Enter</span></span>
          </div>
          <div v-if="hint">
            <div class="flex items-center gap-2">
              <span class="chip" :class="RISK_CHIP[hint.risk]">{{ hint.risk === 'danger' ? 'dangerous' : hint.risk === 'write' ? 'writes' : 'read-only' }}</span>
              <span class="font-semibold">{{ hint.name }}</span>
            </div>
            <p class="mt-1 text-muted">{{ hint.description }}</p>
            <ul v-if="hint.details.length" class="mt-1 text-xs text-muted">
              <li v-for="d in hint.details" :key="d">• {{ d }}</li>
            </ul>
          </div>
          <p v-else-if="validation.ok" class="text-xs text-subtle">Unknown INS</p>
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

      <section>
        <div class="flex items-center justify-between">
          <p class="info-title">R-APDU</p>
          <button class="btn btn-sm" :disabled="!results.length" @click="results = []"><Trash2 :size="13" /> Clear</button>
        </div>
        <div>
          <p v-if="!results.length" class="text-muted">–</p>
          <div class="space-y-2">
            <div v-for="r in results" :key="r.id" class="border-b border-line pb-2">
              <div class="flex items-center gap-2 text-xs">
                <span class="text-subtle">{{ r.at }}</span>
                <span v-if="r.name" class="font-medium">{{ r.name }}</span>
                <span class="flex-1" />
                <span v-if="r.result?.sessionDropped" class="vbadge vbadge-warn">relocked</span>
                <SwBadge v-if="r.result" :sw="r.result.sw" show-text />
              </div>
              <button type="button" class="mt-1.5 block w-full cursor-pointer text-left font-mono text-[12px] text-accent hover:underline" title="Load into the input" @click="input = spacedHex(r.cmd)">
                &gt; {{ spacedHex(r.cmd) }}
              </button>
              <div v-if="r.result" class="mt-1 flex items-start gap-1">
                <p class="hex flex-1" :class="r.result.data ? 'text-fg' : 'text-subtle'">&lt; {{ r.result.data ? spacedHex(r.result.data) : '(SW only)' }}</p>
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
      warning="No save-first, no preview: can lock the tag for good."
      :busy="sending"
      @close="confirmOpen = false"
      @confirm="send"
    >
      <p class="font-mono text-[12px] break-all">{{ spacedHex(input) }}</p>
    </ConfirmDialog>
  </div>
</template>
