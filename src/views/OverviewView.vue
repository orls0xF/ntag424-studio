<script setup lang="ts">
// Overview: reader and tag identity, GetVersion details, originality check,
// session state and the current NDEF message.
import { computed, ref, watch } from 'vue';
import {
  BadgeCheck, CreditCard, FileText, KeyRound, Link, LoaderCircle, LogIn, LogOut, Plug, RefreshCw, ShieldCheck, ShieldX, Usb,
} from '@lucide/vue';
import * as api from '../lib/api';
import type { NdefInfo, OriginalityResult } from '../lib/types';
import { app, cardReady, connectReader, goTo, loadTag, logout, openAuth, refreshReader, run, tagUid } from '../state/app';
import { byteHex, spacedHex } from '../lib/hex';
import { toast } from '../state/toasts';
import CopyButton from '../components/CopyButton.vue';
import EmptyState from '../components/EmptyState.vue';
import PageHeader from '../components/PageHeader.vue';

const originality = ref<OriginalityResult | null>(null);
const ndef = ref<NdefInfo | null>(null);
const busy = ref<string | null>(null);

// This view is kept alive: drop results that belong to a previous tag.
watch(
  () => app.cardGeneration,
  () => {
    originality.value = null;
    ndef.value = null;
  },
);

async function withBusy(name: string, fn: () => Promise<void>) {
  busy.value = name;
  try {
    await fn();
  } finally {
    busy.value = null;
  }
}

const checkOriginality = () =>
  withBusy('orig', async () => {
    originality.value = (await run(() => api.originalityCheck(), { context: 'Originality check' })) ?? null;
  });
const readNdef = () =>
  withBusy('ndef', async () => {
    const info = await run(() => api.ndefRead(), { context: 'Read NDEF' });
    ndef.value = info ?? null;
    if (info?.sessionDropped) toast('info', 'Session ended', 'The tag only mirrors SDM data outside a session, so the session was closed for this read.');
  });
const getRealUid = () =>
  withBusy('uid', async () => {
    const uid = await run(() => api.tagGetCardUid(), { context: 'GetCardUID' });
    if (uid) app.realUid = uid;
  });

const v = computed(() => app.tag?.version ?? null);

function verifyFirstUri() {
  const uri = ndef.value?.records.find((r) => r.uri)?.uri;
  if (!uri) return;
  app.verifyUrl = uri;
  goTo('sun');
}

function storage(n: number): string {
  const exp = n >> 1;
  return n & 1 ? `between ${2 ** exp} and ${2 ** (exp + 1)} bytes` : `${2 ** exp} bytes`;
}
/** Version as the datasheet writes it: the two raw bytes, e.g. `30h.00h` (not `48.0`). */
function ver(major: number, minor: number) {
  return `${byteHex(major)}h.${byteHex(minor)}h`;
}
</script>

<template>
  <div>
    <PageHeader title="Tag details" subtitle="Reader, tag identity, GetVersion and quick checks. Nothing here writes to the tag.">
      <button class="btn" :disabled="!cardReady || app.tagLoading" @click="loadTag">
        <RefreshCw :size="14" :class="app.tagLoading ? 'spin' : ''" /> Re-read tag
      </button>
    </PageHeader>

    <EmptyState
      v-if="!app.reader?.connected"
      :icon="Usb"
      :title="app.reader?.readers.length ? 'No reader connected' : 'No reader found'"
      :text="app.reader?.readers.length ? 'Connect to the PICC interface of your reader to start.' : 'Plug in a PC/SC reader (for example an ACS ACR1252) and refresh.'"
    >
      <button v-if="app.reader?.readers.length" class="btn btn-primary" @click="connectReader(null)"><Plug :size="14" /> Connect</button>
      <button class="btn" @click="refreshReader"><RefreshCw :size="14" /> Refresh</button>
    </EmptyState>

    <EmptyState
      v-else-if="!cardReady"
      :icon="CreditCard"
      title="Place a tag on the reader"
      text="Put an NTAG 424 DNA on the reader. Tag info is read automatically when it appears."
    />

    <div v-else-if="app.tagLoading && !app.tag" class="flex items-center gap-2 text-muted"><LoaderCircle :size="16" class="spin" /> Reading tag…</div>

    <div v-else class="grid grid-cols-1 gap-4 xl:grid-cols-2">
      <!-- Identity -->
      <section class="card">
        <div class="card-header">
          <h2 class="card-title"><CreditCard :size="15" /> Tag identity</h2>
          <span v-if="app.tag?.randomIdLikely" class="chip chip-warn">Random ID</span>
          <span v-else-if="app.tag" class="chip chip-ok">Fixed UID</span>
        </div>
        <div v-if="app.tag" class="card-body">
          <dl class="dl">
            <dt>UID</dt>
            <dd class="flex items-center gap-1">
              <span class="mono text-[14px] font-semibold">{{ tagUid ?? 'hidden by Random ID' }}</span>
              <CopyButton v-if="tagUid" :value="tagUid" label="Copy UID" />
            </dd>
            <dt>Anticollision UID</dt>
            <dd class="mono">{{ app.tag.anticollisionUid }}</dd>
            <dt>ATS</dt>
            <dd class="mono">{{ app.tag.ats ? spacedHex(app.tag.ats) : '—' }}</dd>
            <dt>Product</dt>
            <dd>{{ app.tag.version.productName }}</dd>
            <dt>NDEF application</dt>
            <dd>{{ app.tag.ndefAppSelected ? 'Selected' : 'Not selected' }}</dd>
          </dl>
          <div v-if="app.tag.randomIdLikely" class="banner banner-warn mt-4">
            <div class="flex-1">
              <p>Random ID is enabled: the anticollision UID changes at every tap. Read the real UID with GetCardUID (needs a session).</p>
              <button class="btn btn-sm mt-2" :disabled="!app.session || busy === 'uid'" @click="getRealUid">
                <LoaderCircle v-if="busy === 'uid'" :size="13" class="spin" /> Get real UID
              </button>
            </div>
          </div>
        </div>
        <div v-else class="card-body text-muted">Tag info not read yet.</div>
      </section>

      <!-- Session -->
      <section class="card">
        <div class="card-header">
          <h2 class="card-title"><KeyRound :size="15" /> Session</h2>
          <span class="chip" :class="app.session ? 'chip-ok' : 'chip-neutral'">{{ app.session ? `Key ${app.session.keyNo}` : 'None' }}</span>
        </div>
        <div class="card-body">
          <dl v-if="app.session" class="dl">
            <dt>Key</dt>
            <dd>Key {{ app.session.keyNo }}</dd>
            <dt>Transaction ID</dt>
            <dd class="mono">{{ app.session.ti }}</dd>
            <dt>Command counter</dt>
            <dd class="mono">{{ app.session.cmdCtr }}</dd>
          </dl>
          <p v-else class="text-muted">
            Not authenticated. Most writes and every key or configuration change need a session (usually with key 0).
          </p>
          <div class="mt-4 flex flex-wrap gap-2">
            <button class="btn btn-primary" @click="openAuth(app.session?.keyNo ?? 0)"><LogIn :size="14" /> Authenticate</button>
            <button v-if="app.session" class="btn" @click="logout"><LogOut :size="14" /> End session</button>
            <button v-if="app.session" class="btn" :disabled="busy === 'uid'" @click="getRealUid">
              <LoaderCircle v-if="busy === 'uid'" :size="13" class="spin" /> GetCardUID
            </button>
          </div>
          <p v-if="app.realUid" class="mt-3 text-xs text-muted">Real UID from GetCardUID: <span class="mono">{{ app.realUid }}</span></p>
        </div>
      </section>

      <!-- Version -->
      <section v-if="v" class="card">
        <div class="card-header">
          <h2 class="card-title"><BadgeCheck :size="15" /> GetVersion</h2>
          <CopyButton :value="v.raw" label="Copy raw GetVersion" />
        </div>
        <div class="card-body">
          <div class="grid grid-cols-2 gap-x-6">
            <dl class="dl">
              <dt class="section-label col-span-2 mb-1">Hardware</dt>
              <dt>Vendor</dt>
              <dd>{{ v.vendorId === 4 ? 'NXP' : '0x' + byteHex(v.vendorId) }}</dd>
              <dt>Type / subtype</dt>
              <dd class="mono">{{ byteHex(v.hwType) }} / {{ byteHex(v.hwSubType) }}</dd>
              <dt>Version</dt>
              <dd class="mono">{{ ver(v.hwMajor, v.hwMinor) }}</dd>
              <dt>Storage</dt>
              <dd>{{ storage(v.hwStorageSize) }}</dd>
              <dt>Protocol</dt>
              <dd class="mono">{{ byteHex(v.hwProtocol) }}</dd>
            </dl>
            <dl class="dl">
              <dt class="section-label col-span-2 mb-1">Software</dt>
              <dt>Vendor</dt>
              <dd>{{ v.vendorId === 4 ? 'NXP' : '0x' + byteHex(v.vendorId) }}</dd>
              <dt>Type / subtype</dt>
              <dd class="mono">{{ byteHex(v.swType) }} / {{ byteHex(v.swSubType) }}</dd>
              <dt>Version</dt>
              <dd class="mono">{{ ver(v.swMajor, v.swMinor) }}</dd>
              <dt>Storage</dt>
              <dd>{{ storage(v.swStorageSize) }}</dd>
              <dt>Protocol</dt>
              <dd class="mono">{{ byteHex(v.swProtocol) }}</dd>
            </dl>
          </div>
          <dl class="dl mt-4 border-t border-line pt-4">
            <dt>Production</dt>
            <dd>Week {{ v.productionWeek }}, {{ v.productionYear }}</dd>
            <dt>Batch</dt>
            <dd class="mono">{{ v.batchNo }}</dd>
            <dt>Fab key</dt>
            <dd class="mono">{{ byteHex(v.fabKey) }}</dd>
            <dt>Raw</dt>
            <dd class="hex text-muted">{{ spacedHex(v.raw) }}</dd>
          </dl>
        </div>
      </section>

      <div class="space-y-4">
        <!-- Originality -->
        <section class="card">
          <div class="card-header">
            <h2 class="card-title"><ShieldCheck :size="15" /> Originality signature</h2>
            <button class="btn btn-sm" :disabled="busy === 'orig'" @click="checkOriginality">
              <LoaderCircle v-if="busy === 'orig'" :size="13" class="spin" /> Check
            </button>
          </div>
          <div class="card-body">
            <p v-if="!originality" class="text-muted">Reads the 56-byte NXP signature (Read_Sig) and verifies it against the NXP secp224r1 public key.</p>
            <div v-else class="space-y-3">
              <div class="flex items-center gap-2">
                <ShieldCheck v-if="originality.valid" :size="18" class="text-ok" />
                <ShieldX v-else :size="18" :class="originality.valid === false ? 'text-danger' : 'text-warn'" />
                <span class="font-semibold" :class="originality.valid ? 'text-ok' : originality.valid === false ? 'text-danger' : 'text-warn'">
                  {{ originality.valid ? 'Genuine NXP tag' : originality.valid === false ? 'Signature invalid' : 'Could not verify' }}
                </span>
              </div>
              <p class="text-muted">{{ originality.message }}</p>
              <div v-if="originality.signature" class="flex items-start gap-1">
                <p class="hex flex-1 rounded-lg bg-surface-2 p-2 text-muted">{{ spacedHex(originality.signature) }}</p>
                <CopyButton :value="originality.signature" label="Copy signature" />
              </div>
            </div>
          </div>
        </section>

        <!-- NDEF -->
        <section class="card">
          <div class="card-header">
            <h2 class="card-title"><Link :size="15" /> NDEF message</h2>
            <button class="btn btn-sm" :disabled="busy === 'ndef'" @click="readNdef">
              <LoaderCircle v-if="busy === 'ndef'" :size="13" class="spin" /> Read
            </button>
          </div>
          <div class="card-body">
            <p v-if="!ndef" class="text-muted">Reads file 02 like a phone would. With SDM on, every read increments the counter, and an open session is closed first (the tag does not mirror inside a session).</p>
            <div v-else class="space-y-2">
              <p v-if="!ndef.records.length" class="text-muted">Empty NDEF message (NLEN {{ ndef.nlen }}).</p>
              <div v-for="(r, i) in ndef.records" :key="i" class="flex items-start gap-2 rounded-lg bg-surface-2 p-2">
                <span class="chip chip-neutral">{{ r.uri ? 'URI' : r.text !== null ? 'Text' : `TNF ${r.tnf}` }}</span>
                <span class="min-w-0 flex-1 font-mono text-[12px] break-all">{{ r.uri ?? r.text ?? r.payloadHex }}</span>
                <CopyButton :value="r.uri ?? r.text ?? r.payloadHex" label="Copy record" />
              </div>
              <div class="flex gap-2 pt-1">
                <button class="btn btn-sm" :disabled="!ndef.records.some((r) => r.uri)" @click="verifyFirstUri">Verify in SUN / SDM</button>
                <button class="btn btn-sm" @click="goTo('files')"><FileText :size="13" /> Open in Files</button>
              </div>
            </div>
          </div>
        </section>
      </div>
    </div>
  </div>
</template>
