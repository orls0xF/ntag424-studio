<script setup lang="ts">
// Step 5 of "Set up SDM" (optional): reads the link from the tag like a phone
// (ndefRead closes any open session, so the tag fills in fresh codes), checks
// it with sunVerify and the PICC / MAC keys chosen here, and shows the read
// counter. Reads on "Read & verify".
//
// Props
//   sdm:      SdmSettings   the settings just applied (where the codes are in the link)
//   uid:      string|null   tag serial number, for the vault keys
// Events
//   checked(ok, url)   after each read: ok = the link passed the check, url = the link read (null when none)
import { computed, ref } from 'vue';
import { CircleCheck, CircleHelp, CircleX, Hand, History, LoaderCircle, RefreshCw } from '@lucide/vue';
import * as api from '../../../lib/api';
import type { SdmSettings, SunVerifyResult } from '../../../lib/types';
import { isDemo, loadMock } from '../../../lib/bridge';
import { plainError } from '../../../lib/plainErrors';
import { call } from '../../../state/app';
import { noteFactoryKeys } from '../../../state/summary';
import LinkText from './LinkText.vue';
import KeyNeed from '../read-write-check/KeyNeed.vue';
import { choiceKeyRef, type KeyChoice } from '../read-write-check/keyChoice';

const props = defineProps<{ sdm: SdmSettings; uid: string | null }>();

const piccNo = computed(() => (props.sdm.metaRead <= 4 ? props.sdm.metaRead : null));
const macNo = computed(() => (props.sdm.fileRead <= 4 ? props.sdm.fileRead : null));
const piccKeyNo = ref(piccNo.value ?? 0);
const macKeyNo = ref(macNo.value ?? 0);
const piccChoice = ref<KeyChoice | null>(null);
const macChoice = ref<KeyChoice | null>(null);
/** PICC and MAC use the same key: one choice. */
const same = computed(() => piccNo.value !== null && piccNo.value === macNo.value);
const ready = computed(() => (piccNo.value === null || !!piccChoice.value) && (macNo.value === null || same.value || !!macChoice.value));
const emit = defineEmits<{ checked: [ok: boolean, url: string | null] }>();

interface Read {
  url: string;
  counter: number | null;
  verdict: SunVerifyResult['verdict'];
}

const reads = ref<Read[]>([]);
const busy = ref(false);
const error = ref<string | null>(null);
const phoneUrl = ref<string | null>(null);

const latest = computed(() => reads.value[reads.value.length - 1] ?? null);
const previous = computed(() => (reads.value.length > 1 ? reads.value[reads.value.length - 2] : null));
/** How much the tap count went up since the previous read. */
const step = computed(() => {
  const a = previous.value?.counter;
  const b = latest.value?.counter;
  return a != null && b != null ? b - a : null;
});

async function read() {
  if (busy.value) return;
  busy.value = true;
  error.value = null;
  try {
    const info = await call(() => api.ndefRead());
    const url = info.records.find((r) => r.uri)?.uri;
    if (!url) {
      error.value = 'No URI returned.';
      emit('checked', false, null);
      return;
    }
    const res = await call(() =>
      api.sunVerify({
        url,
        sdm: JSON.parse(JSON.stringify(props.sdm)) as SdmSettings,
        metaReadKey: piccNo.value === null ? null : choiceKeyRef(piccChoice.value, piccNo.value, props.uid),
        fileReadKey: macNo.value === null ? null : choiceKeyRef(same.value ? piccChoice.value : macChoice.value, macNo.value, props.uid),
        lastCounter: latest.value?.counter ?? null,
        fileHex: info.fileHex,
      }),
    );
    reads.value = [...reads.value, { url, counter: res.counter, verdict: res.verdict }].slice(-5);
    if (res.verdict === 'valid' || res.verdict === 'replay') {
      const factory: number[] = [];
      if (piccNo.value !== null && piccChoice.value?.source === 'factory') factory.push(piccNo.value);
      if (macNo.value !== null && (same.value ? piccChoice.value : macChoice.value)?.source === 'factory') factory.push(macNo.value);
      noteFactoryKeys(factory);
    }
    emit('checked', res.verdict === 'valid', url);
  } catch (e) {
    error.value = plainError(e);
  } finally {
    busy.value = false;
  }
}

async function simulatePhoneTap() {
  const m = await loadMock();
  phoneUrl.value = await m.demoControls.tap();
}


const RESULT = {
  valid: { icon: CircleCheck, cls: 'banner-ok', iconCls: 'text-ok', title: 'Valid' },
  replay: { icon: History, cls: 'banner-warn', iconCls: 'text-warn', title: 'Valid, read ctr not increased' },
  invalid: { icon: CircleX, cls: 'banner-danger', iconCls: 'text-danger', title: 'Invalid: PICC / MAC do not match the keys' },
  incomplete: { icon: CircleHelp, cls: 'banner-warn', iconCls: 'text-warn', title: 'PICC / MAC unreadable' },
} as const;
</script>

<template>
  <div class="space-y-4">
    <div class="grid gap-4 md:grid-cols-2">
      <KeyNeed v-if="piccNo !== null" v-model="piccChoice" v-model:key-no="piccKeyNo" name="sl-picc" :role="same ? 'PICC · MAC' : 'PICC'" :keys="[piccNo]" :tag-uid="uid" :offer-session="false" />
      <KeyNeed v-if="macNo !== null && !same" v-model="macChoice" v-model:key-no="macKeyNo" name="sl-mac" role="MAC" :keys="[macNo]" :tag-uid="uid" :offer-session="false" />
    </div>

    <div v-if="busy && !latest" class="flex items-center gap-2 text-muted">
      <LoaderCircle :size="16" class="spin" /> Reading…
    </div>

    <p v-if="error" class="banner banner-danger" role="alert"><CircleX :size="16" class="mt-0.5 shrink-0" /> {{ error }}</p>

    <template v-if="latest">
      <p class="banner font-semibold" :class="RESULT[latest.verdict].cls">
        <component :is="RESULT[latest.verdict].icon" :size="16" class="mt-0.5 shrink-0" />
        {{ RESULT[latest.verdict].title }}
        <span v-if="latest.verdict === 'valid' && latest.counter !== null" class="font-normal text-fg">· read ctr {{ latest.counter }}<template v-if="step !== null && step > 0"> (+{{ step }})</template></span>
      </p>

      <div>
        <p class="info-title">Reads</p>
        <ul class="space-y-1.5">
          <li v-for="(r, i) in [...reads].reverse()" :key="r.url" class="flex items-start gap-3" :class="i > 0 ? 'opacity-60' : ''">
            <span class="w-16 shrink-0 text-xs text-muted">{{ r.counter !== null ? `ctr ${r.counter}` : '—' }}</span>
            <LinkText :url="r.url" :picc-key="piccNo ?? undefined" :mac-key="macNo ?? undefined" class="min-w-0 flex-1" />
          </li>
        </ul>
      </div>

      <p v-if="phoneUrl" class="text-xs text-muted">Demo read: <LinkText :url="phoneUrl" :picc-key="piccNo ?? undefined" :mac-key="macNo ?? undefined" /></p>
    </template>

    <div class="flex flex-wrap gap-2">
      <button class="btn" :class="latest ? '' : 'btn-primary'" :disabled="busy || !ready" @click="read">
        <LoaderCircle v-if="busy" :size="14" class="spin" />
        <RefreshCw v-else :size="14" />
        {{ latest ? 'Read again' : 'Read & verify' }}
      </button>
      <button v-if="isDemo && latest" class="btn text-violet" title="Demo only" @click="simulatePhoneTap"><Hand :size="14" /> Demo: external read</button>
    </div>
  </div>
</template>
