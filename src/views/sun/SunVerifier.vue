<script setup lang="ts">
// Offline SUN verifier: paste a URL, pick the SDM settings source and keys,
// and see the decrypted UID, counter, MAC check and verdict.
import { spacedHex } from '../../lib/hex';
import { computed, onActivated, ref, watch } from 'vue';
import { CircleCheck, CircleHelp, CircleX, Hand, History, LoaderCircle, Radio, ShieldCheck } from '@lucide/vue';
import * as api from '../../lib/api';
import type { KeyRef, SdmSettings, SunVerifyResult, TtState } from '../../lib/types';
/** Words for one TagTamper status byte. */
const TT_WORD: Record<TtState, string> = { close: 'closed', open: 'open', invalid: 'off', unknown: '?' };
import { FREE, NEVER } from '../../lib/fileSettings';
import { isDemo, loadMock } from '../../lib/bridge';
import { app, cardReady, loadFileSettings, run } from '../../state/app';
import { toast } from '../../state/toasts';
import KeyRefPicker from '../../components/KeyRefPicker.vue';
import CopyButton from '../../components/CopyButton.vue';
import AccessChip from '../../components/AccessChip.vue';
import { lastTemplate } from './shared';
import { reopenRef } from '../../state/knownKeys';
import { isKeyNo, keyInk } from '../../chip/keys';

const url = ref('');
const source = ref<'tag' | 'builder'>('tag');
const metaKey = ref<KeyRef | null>({ kind: 'default' });
const metaValid = ref(true);
const fileKey = ref<KeyRef | null>({ kind: 'default' });
const fileValid = ref(true);
const lastCounter = ref<number | null>(null);
/** Raw text of the "last accepted counter" field; parsed into lastCounter when valid. */
const lastCounterText = ref('');
const lastCounterError = computed(() => {
  const t = lastCounterText.value.trim();
  if (!t) return null;
  return /^\d+$/.test(t) && Number(t) <= 0xffffff ? null : 'Enter a whole number from 0 to 16777215, or leave it empty.';
});
watch(lastCounterText, (t) => {
  const v = t.trim();
  lastCounter.value = v && !lastCounterError.value ? Number(v) : null;
});
const result = ref<SunVerifyResult | null>(null);
const verifying = ref(false);
const reading = ref(false);

function takeHandoff() {
  if (app.verifyUrl) {
    url.value = app.verifyUrl;
    app.verifyUrl = '';
  }
}
takeHandoff();
onActivated(takeHandoff);
watch(() => app.verifyUrl, takeHandoff);

const sdm = computed<SdmSettings | null>(() => {
  if (source.value === 'builder') return lastTemplate.value?.settings.sdm ?? null;
  return app.fileSettings[2]?.sdm ?? null;
});
const metaKeyNo = computed(() => (sdm.value && sdm.value.metaRead <= 4 ? sdm.value.metaRead : null));
const fileKeyNo = computed(() => (sdm.value && sdm.value.fileRead <= 4 ? sdm.value.fileRead : null));
// Start each key from what this window knows about it (typed, replaced, unlocked), else the factory key.
const startRef = (n: number | null): KeyRef => (n !== null ? reopenRef(n) : null) ?? { kind: 'default' };
watch(metaKeyNo, (n) => (metaKey.value = startRef(n)), { immediate: true });
watch(fileKeyNo, (n) => (fileKey.value = startRef(n)), { immediate: true });

async function loadTagSettings() {
  if (cardReady.value) await loadFileSettings(2);
}
watch(
  source,
  (s) => {
    if (s === 'tag' && !app.fileSettings[2] && cardReady.value) void loadFileSettings(2, true);
  },
  { immediate: true },
);

let tagFile: { url: string; hex: string } | null = null;

async function readFromTag() {
  reading.value = true;
  try {
    // ndef_read reads like a phone: with SDM on, the backend ends the session
    // first so the tag mirrors fresh data instead of the static template.
    const info = await run(() => api.ndefRead(), { context: 'Read NDEF' });
    if (info?.sessionDropped) toast('info', 'Session ended', 'SDM mirrors only outside a session.');
    const uri = info?.records.find((r) => r.uri)?.uri;
    tagFile = uri && info ? { url: uri, hex: info.fileHex } : null;
    if (uri) url.value = uri;
    if (!app.fileSettings[2]) await loadTagSettings();
  } finally {
    reading.value = false;
  }
}

async function simulateTap() {
  const m = await loadMock();
  const u = await m.demoControls.tap();
  if (u) url.value = u;
}

const canVerify = computed(
  () => !!url.value.trim() && !lastCounterError.value && !!sdm.value && (metaKeyNo.value === null || metaValid.value) && (fileKeyNo.value === null || fileValid.value),
);

async function verify() {
  if (!sdm.value || !canVerify.value) return;
  verifying.value = true;
  try {
    const input = {
      url: url.value.trim(),
      sdm: JSON.parse(JSON.stringify(sdm.value)) as SdmSettings,
      metaReadKey: metaKeyNo.value !== null ? metaKey.value : null,
      fileReadKey: fileKeyNo.value !== null ? fileKey.value : null,
      lastCounter: lastCounter.value,
      // Offsets from the file read from the tag, while the link is still that one.
      fileHex: tagFile && tagFile.url === url.value.trim() ? tagFile.hex : null,
    };
    result.value = (await run(() => api.sunVerify(input), { context: 'SUN verify', noSessionSync: true })) ?? null;
  } finally {
    verifying.value = false;
  }
}

function acceptCounter() {
  if (result.value?.counter != null) lastCounterText.value = String(result.value.counter);
}

const VERDICT = {
  valid: { label: 'Valid', text: 'MAC ok · ctr fresh', cls: 'border-ok/40 bg-ok-soft text-ok', icon: CircleCheck },
  invalid: { label: 'Invalid', text: 'MAC wrong for these keys / settings', cls: 'border-danger/40 bg-danger-soft text-danger', icon: CircleX },
  replay: { label: 'Replay', text: 'MAC ok · ctr not newer', cls: 'border-warn/40 bg-warn-soft text-warn', icon: History },
  incomplete: { label: 'Incomplete', text: 'Missing data or keys', cls: 'border-line bg-surface-2 text-muted', icon: CircleHelp },
} as const;

/** An SDM code's text in the colour of the key that makes it (nothing for Anyone / Never). */
function inkOf(cond: number): Record<string, string> {
  return isKeyNo(cond) ? { color: keyInk(cond) } : {};
}
</script>

<template>
  <div class="grid grid-cols-1 gap-4 2xl:grid-cols-[1fr_1fr]">
    <section class="card">
      <div class="card-header">
        <h2 class="card-title"><ShieldCheck :size="15" /> Verify a SUN link</h2>
        <div class="flex gap-2">
          <button v-if="isDemo" class="btn btn-sm" title="Demo: NDEF read without a key" @click="simulateTap"><Hand :size="13" /> Demo read</button>
          <button class="btn btn-sm" :disabled="!cardReady || reading" @click="readFromTag">
            <LoaderCircle v-if="reading" :size="13" class="spin" /><Radio v-else :size="13" /> Read from tag
          </button>
        </div>
      </div>
      <form class="card-body space-y-4" @submit.prevent="verify">
        <div>
          <label class="label" for="sv-url">URL</label>
          <textarea id="sv-url" v-model="url" rows="3" class="textarea mono" placeholder="https://…" spellcheck="false" />
        </div>
        <div>
          <div class="mb-1 flex items-center justify-between">
            <span class="label mb-0">SDM settings</span>
            <div class="seg" role="group" aria-label="SDM settings source">
              <button type="button" :aria-pressed="source === 'tag'" @click="source = 'tag'">Tag file 02</button>
              <button type="button" :aria-pressed="source === 'builder'" @click="source = 'builder'">Builder template</button>
            </div>
          </div>
          <div v-if="sdm" class="flex flex-wrap gap-1.5 text-xs">
            <span class="inline-flex items-center gap-1">MetaRead <AccessChip :cond="sdm.metaRead" /></span>
            <span class="inline-flex items-center gap-1">FileRead <AccessChip :cond="sdm.fileRead" /></span>
            <span v-if="sdm.piccDataOffset !== null" class="chip chip-neutral" :style="inkOf(sdm.metaRead)">PICCData @{{ sdm.piccDataOffset }}</span>
            <span v-if="sdm.uidOffset !== null" class="chip chip-neutral">UID @{{ sdm.uidOffset }}</span>
            <span v-if="sdm.readCtrOffset !== null && sdm.readCtrOffset !== 0xffffff" class="chip chip-neutral">Ctr @{{ sdm.readCtrOffset }}</span>
            <span v-if="sdm.ttStatus && sdm.ttStatusOffset != null" class="chip chip-neutral">Tamper @{{ sdm.ttStatusOffset }}</span>
            <span v-if="sdm.macInputOffset !== null" class="chip chip-neutral">MAC input @{{ sdm.macInputOffset }}</span>
            <span v-if="sdm.macOffset !== null" class="chip chip-neutral" :style="inkOf(sdm.fileRead)">MAC @{{ sdm.macOffset }}</span>
          </div>
          <p v-else-if="source === 'tag'" class="help mt-0">
            {{ app.fileSettings[2] ? 'SDM off' : 'File 02 settings not read' }}
            <button v-if="!app.fileSettings[2] && cardReady" type="button" class="btn btn-sm ml-2" @click="loadTagSettings">Read</button>
          </p>
          <p v-else class="help mt-0">No SDM tokens</p>
        </div>
        <div class="grid grid-cols-1 gap-4 xl:grid-cols-2">
          <KeyRefPicker
            v-if="metaKeyNo !== null"
            :key="`m${metaKeyNo}`"
            v-model="metaKey"
            v-model:valid="metaValid"
            :key-no="metaKeyNo"
            :label="`MetaRead · Key ${metaKeyNo}`"
            id-prefix="sv-meta"
          />
          <p v-else-if="sdm" class="help mt-0">{{ sdm.metaRead === FREE ? 'MetaRead Anyone · plain UID / ctr' : 'MetaRead Never · no PICCData' }}</p>
          <KeyRefPicker
            v-if="fileKeyNo !== null"
            :key="`f${fileKeyNo}`"
            v-model="fileKey"
            v-model:valid="fileValid"
            :key-no="fileKeyNo"
            :label="`FileRead · Key ${fileKeyNo}`"
            id-prefix="sv-file"
          />
          <p v-else-if="sdm && sdm.fileRead === NEVER" class="help mt-0">FileRead Never · no SDMMAC</p>
        </div>
        <div class="flex items-end gap-3">
          <div class="w-48">
            <label class="label" for="sv-last">Last accepted counter</label>
            <input
              id="sv-last"
              v-model="lastCounterText"
              class="input mono"
              :class="{ invalid: !!lastCounterError }"
              placeholder="none"
              inputmode="numeric"
            />
          </div>
          <p v-if="lastCounterError" class="field-error mb-2">{{ lastCounterError }}</p>
          <div class="flex-1" />
          <button type="submit" class="btn btn-primary" :disabled="!canVerify || verifying">
            <LoaderCircle v-if="verifying" :size="14" class="spin" /> Verify
          </button>
        </div>
      </form>
    </section>

    <section class="card">
      <div class="card-header"><h2 class="card-title">Result</h2></div>
      <div class="card-body">
        <p v-if="!result" class="text-muted">–</p>
        <div v-else class="space-y-4">
          <div class="flex items-center gap-3 rounded-xl border px-4 py-3" :class="VERDICT[result.verdict].cls">
            <component :is="VERDICT[result.verdict].icon" :size="26" />
            <div>
              <p class="text-lg font-semibold">{{ VERDICT[result.verdict].label }}</p>
              <p class="text-xs opacity-90">
                {{ result.verdict === 'valid' && result.counterFresh === null ? 'MAC ok · replay not checked' : VERDICT[result.verdict].text }}
              </p>
            </div>
          </div>
          <dl class="dl">
            <dt>UID</dt>
            <dd class="flex items-center gap-1">
              <span class="mono font-semibold">{{ result.uid ? spacedHex(result.uid) : '—' }}</span>
              <CopyButton v-if="result.uid" :value="result.uid" />
            </dd>
            <dt>Counter</dt>
            <dd class="flex items-center gap-2">
              <span class="mono font-semibold">{{ result.counter ?? '—' }}</span>
              <span v-if="result.counterFresh === true" class="chip chip-ok">fresh</span>
              <span v-else-if="result.counterFresh === false" class="chip chip-warn">not fresh</span>
              <button v-if="result.counter !== null" type="button" class="btn btn-ghost btn-sm" @click="acceptCounter">Remember as last accepted</button>
            </dd>
            <dt>PICCDataTag</dt>
            <dd class="mono">{{ result.piccDataTag === null ? '—' : '0x' + result.piccDataTag.toString(16).toUpperCase().padStart(2, '0') }}</dd>
            <dt>MAC received</dt>
            <dd class="mono">{{ result.macReceived ?? '—' }}</dd>
            <dt>MAC expected</dt>
            <dd class="mono">{{ result.macExpected ?? '—' }}</dd>
            <dt>MAC check</dt>
            <dd>
              <span v-if="result.macValid === true" class="chip chip-ok"><CircleCheck :size="12" /> match</span>
              <span v-else-if="result.macValid === false" class="chip chip-danger"><CircleX :size="12" /> mismatch</span>
              <span v-else class="text-muted">not checked</span>
            </dd>
            <dt>MAC input</dt>
            <dd class="font-mono text-[12px] break-all">{{ result.macInput || '(empty)' }}</dd>
            <template v-if="result.ttStatus">
              <dt>Tamper loop</dt>
              <dd class="flex items-center gap-2">
                <span class="chip" :class="result.ttStatus.curr === 'open' ? 'chip-warn' : result.ttStatus.curr === 'close' ? 'chip-ok' : 'chip-neutral'">now {{ TT_WORD[result.ttStatus.curr] }}</span>
                <span class="chip" :class="result.ttStatus.perm === 'open' ? 'chip-warn' : result.ttStatus.perm === 'close' ? 'chip-ok' : 'chip-neutral'">ever opened: {{ result.ttStatus.perm === 'open' ? 'yes' : result.ttStatus.perm === 'close' ? 'no' : TT_WORD[result.ttStatus.perm] }}</span>
              </dd>
            </template>
            <template v-if="result.encPlainHex">
              <dt>Decrypted file data</dt>
              <dd class="hex">{{ result.encPlainHex }}</dd>
            </template>
          </dl>
          <ul v-if="result.notes.length" class="space-y-1 border-t border-line pt-3">
            <li v-for="n in result.notes" :key="n" class="text-xs text-muted">• {{ n }}</li>
          </ul>
        </div>
      </div>
    </section>
  </div>
</template>
