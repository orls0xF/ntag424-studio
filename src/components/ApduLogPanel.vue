<script setup lang="ts">
// The command (APDU) log, shown in the command-log drawer (it fills the
// drawer's height). Rows are windowed (fixed row height) so the 1000-entry
// buffer scrolls smoothly; the selected entry is shown in full in a side pane.
//
// Props
//   embedded?: boolean   kept for clarity at the call site (the log is always shown in a drawer)
import { computed, nextTick, onMounted, ref, watch } from 'vue';
import { ArrowDownLeft, ArrowUpRight, Copy, Radio, Search, Trash2 } from '@lucide/vue';
import type { ApduLogEntry } from '../lib/types';
import { LOG_CAP, apduLog, clearApduLog } from '../state/apduLog';
import { spacedHex, swHex } from '../lib/hex';
import { describeSw, isMoreFramesSw, isSuccessSw } from '../lib/sw';
import { copyText } from '../lib/clipboard';
import { toast } from '../state/toasts';
import CopyButton from './CopyButton.vue';

defineProps<{ embedded?: boolean }>();

const ROW = 24;
const filter = ref('');
const dir = ref<'all' | 'out' | 'in'>('all');
const errorsOnly = ref(false);
const selectedId = ref<number | null>(null);

const filtered = computed<ApduLogEntry[]>(() => {
  const q = filter.value.trim().toUpperCase().replace(/\s+/g, '');
  const qLabel = filter.value.trim().toLowerCase();
  return apduLog.value.filter((e) => {
    if (dir.value !== 'all' && e.direction !== dir.value) return false;
    if (errorsOnly.value && (e.direction !== 'in' || isSuccessSw(e.sw) || isMoreFramesSw(e.sw))) return false;
    if (!qLabel) return true;
    return fullHex(e).includes(q) || (e.label ?? '').toLowerCase().includes(qLabel);
  });
});

const scroller = ref<HTMLElement | null>(null);
const scrollTop = ref(0);
const viewH = ref(200);
const atBottom = ref(true);
const start = computed(() => Math.max(0, Math.floor(scrollTop.value / ROW) - 5));
const end = computed(() => Math.min(filtered.value.length, Math.ceil((scrollTop.value + viewH.value) / ROW) + 5));
const visible = computed(() => filtered.value.slice(start.value, end.value));

function onScroll() {
  const el = scroller.value;
  if (!el) return;
  scrollTop.value = el.scrollTop;
  viewH.value = el.clientHeight;
  atBottom.value = el.scrollTop + el.clientHeight >= el.scrollHeight - ROW;
}

watch(
  () => filtered.value.length,
  async () => {
    if (!atBottom.value) return;
    await nextTick();
    const el = scroller.value;
    if (el) {
      el.scrollTop = el.scrollHeight;
      onScroll();
    }
  },
);
onMounted(async () => {
  await nextTick();
  const el = scroller.value;
  if (el) {
    el.scrollTop = el.scrollHeight;
    onScroll();
  }
});

const selected = computed(() => apduLog.value.find((e) => e.id === selectedId.value) ?? null);

/** Response entries carry the data in `hex` and the status word in `sw`: show both. */
function fullHex(e: ApduLogEntry): string {
  return e.direction === 'in' && e.sw !== null ? e.hex + swHex(e.sw) : e.hex;
}
function duration(ms: number) {
  return `${ms.toFixed(1)} ms`;
}
function time(ms: number) {
  const d = new Date(ms);
  return `${d.toLocaleTimeString('en-GB', { hour12: false })}.${String(d.getMilliseconds()).padStart(3, '0')}`;
}
function tone(e: ApduLogEntry) {
  if (e.direction === 'out') return 'text-accent';
  if (isSuccessSw(e.sw)) return 'text-ok';
  if (isMoreFramesSw(e.sw)) return 'text-warn';
  return e.sw === null ? 'text-muted' : 'text-danger';
}
/** The status of an answer in plain words. */
function statusWords(sw: number): string {
  if (isSuccessSw(sw)) return 'OK';
  if (isMoreFramesSw(sw)) return 'OK, more to come';
  return `Refused: ${describeSw(sw) ?? 'unknown reason'}`;
}
function line(e: ApduLogEntry) {
  return `${time(e.timestampMs)} ${e.direction === 'out' ? '>>' : '<<'} ${spacedHex(fullHex(e))}${e.label ? `  [${e.label}]` : ''}`;
}
async function copyAll() {
  const text = filtered.value.map(line).join('\n');
  if (await copyText(text)) toast('ok', `Copied ${filtered.value.length} log lines`);
}

function onListKey(e: KeyboardEvent) {
  if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
  e.preventDefault();
  const list = filtered.value;
  if (!list.length) return;
  let i = list.findIndex((x) => x.id === selectedId.value);
  i = e.key === 'ArrowDown' ? Math.min(list.length - 1, i + 1) : Math.max(0, i < 0 ? list.length - 1 : i - 1);
  selectedId.value = list[i].id;
  const el = scroller.value;
  if (el) {
    const top = i * ROW;
    if (top < el.scrollTop) el.scrollTop = top;
    else if (top + ROW > el.scrollTop + el.clientHeight) el.scrollTop = top + ROW - el.clientHeight;
  }
}
</script>

<template>
  <section class="flex min-h-0 flex-col bg-surface" aria-label="Command log">
    <div class="flex h-11 shrink-0 items-center gap-2 border-b border-line px-4">
      <span class="chip chip-neutral h-5 font-normal" :title="`The log keeps the last ${LOG_CAP} messages`">{{ apduLog.length }} {{ apduLog.length === 1 ? 'message' : 'messages' }}{{ apduLog.length >= LOG_CAP ? ' (full)' : '' }}</span>
      <div class="relative ml-1 w-56">
        <Search :size="13" class="absolute top-2 left-2 text-subtle" />
        <input v-model="filter" class="input h-7 pl-7 text-xs" placeholder="Search a command or bytes" aria-label="Search the log" />
      </div>
      <div class="seg" role="group" aria-label="Direction">
        <button :aria-pressed="dir === 'all'" @click="dir = 'all'">All</button>
        <button :aria-pressed="dir === 'out'" @click="dir = 'out'">Sent</button>
        <button :aria-pressed="dir === 'in'" @click="dir = 'in'">Answers</button>
      </div>
      <label class="flex items-center gap-1.5 text-xs whitespace-nowrap text-muted"><input v-model="errorsOnly" type="checkbox" class="checkbox" /> Only refusals</label>
      <div class="flex-1" />
      <button class="btn btn-ghost btn-sm" :disabled="!filtered.length" @click="copyAll"><Copy :size="13" /> Copy</button>
      <button class="btn btn-ghost btn-sm" :disabled="!apduLog.length" @click="clearApduLog(); selectedId = null"><Trash2 :size="13" /> Clear</button>
    </div>
    <div class="flex h-8 shrink-0 items-center gap-4 border-b border-line px-4 text-[11.5px] text-subtle">
      <span class="flex items-center gap-1"><ArrowUpRight :size="12" class="text-accent" /> sent to the tag</span>
      <span class="flex items-center gap-1"><ArrowDownLeft :size="12" class="text-ok" /> the tag’s answer: OK</span>
      <span class="flex items-center gap-1"><ArrowDownLeft :size="12" class="text-warn" /> more to come</span>
      <span class="flex items-center gap-1"><ArrowDownLeft :size="12" class="text-danger" /> refused</span>
      <span class="ml-auto">Click a row for details · <span class="kbd">↑</span> <span class="kbd">↓</span></span>
    </div>
    <div class="flex min-h-0 flex-1">
      <div ref="scroller" class="relative min-w-0 flex-1 overflow-y-auto outline-none" tabindex="0" @scroll="onScroll" @keydown="onListKey">
        <div v-if="!filtered.length" class="flex flex-col items-center gap-2 px-6 py-12 text-center">
          <span class="flex size-10 items-center justify-center rounded-xl bg-surface-2 text-muted"><Radio :size="18" /></span>
          <p class="font-semibold">{{ apduLog.length ? 'Nothing matches' : 'Nothing sent yet' }}</p>
          <p class="max-w-sm text-[12.5px] text-muted">
            {{ apduLog.length ? 'Try another search, or show all messages.' : 'Every command the app sends to the tag, and the tag’s answer, appears here as soon as they talk.' }}
          </p>
        </div>
        <div :style="{ height: filtered.length * ROW + 'px' }" class="relative">
          <div
            v-for="(e, i) in visible"
            :key="e.id"
            class="absolute right-0 left-0 flex cursor-pointer items-center gap-3 px-3 font-mono text-[12px]"
            :class="e.id === selectedId ? 'bg-accent-soft' : 'hover:bg-surface-2'"
            :style="{ top: (start + i) * ROW + 'px', height: ROW + 'px' }"
            :title="e.direction === 'in' && e.sw !== null ? statusWords(e.sw) : undefined"
            @click="selectedId = e.id"
          >
            <span class="w-[92px] shrink-0 text-subtle">{{ time(e.timestampMs) }}</span>
            <ArrowUpRight v-if="e.direction === 'out'" :size="13" class="shrink-0 text-accent" />
            <ArrowDownLeft v-else :size="13" class="shrink-0" :class="tone(e)" />
            <span class="w-44 shrink-0 truncate font-sans text-xs text-muted">{{ e.label ?? '' }}</span>
            <span class="min-w-0 flex-1 truncate" :class="tone(e)">{{ spacedHex(fullHex(e)) }}</span>
            <span v-if="e.durationMs !== null" class="shrink-0 text-subtle">{{ duration(e.durationMs) }}</span>
          </div>
        </div>
      </div>
      <aside v-if="selected" class="w-[340px] shrink-0 overflow-y-auto border-l border-line p-3">
        <div class="mb-2 flex items-center justify-between">
          <span class="section-label">{{ selected.direction === 'out' ? 'Sent to the tag' : 'Answer from the tag' }} · #{{ selected.id }}</span>
          <CopyButton :value="fullHex(selected)" label="Copy hex" />
        </div>
        <p v-if="selected.label" class="mb-2 font-medium">{{ selected.label }}</p>
        <p class="hex rounded-lg bg-surface-2 p-2" :class="tone(selected)">{{ spacedHex(fullHex(selected)) }}</p>
        <dl class="dl mt-3 text-xs">
          <dt>Time</dt>
          <dd class="mono">{{ time(selected.timestampMs) }}</dd>
          <dt>Length</dt>
          <dd>{{ selected.hex.length / 2 }} bytes{{ selected.direction === 'in' && selected.sw !== null ? ' + 2 status bytes' : '' }}</dd>
          <template v-if="selected.sw !== null">
            <dt>Result</dt>
            <dd>
              <span class="font-medium" :class="tone(selected)">{{ statusWords(selected.sw) }}</span>
              <span class="mono ml-1 text-subtle">{{ swHex(selected.sw) }}</span>
            </dd>
          </template>
          <template v-if="selected.durationMs !== null">
            <dt>Duration</dt>
            <dd>{{ duration(selected.durationMs) }}</dd>
          </template>
        </dl>
      </aside>
    </div>
  </section>
</template>
