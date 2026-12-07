<script setup lang="ts">
// Step 5 of "Set up a secure link": reads the link from the tag like a phone
// (ndefRead closes any open session, so the tag fills in fresh codes), checks
// it with sunVerify and the keys, and shows the tap count. Reads once on mount,
// then on "Read again".
//
// Props
//   sdm:      SdmSettings   the settings just applied (where the codes are in the link)
//   keyMode:  KeyMode       own keys (from the vault) or factory keys
//   uid:      string|null   tag serial number, for the vault keys
// Events
//   checked(ok, url)   after each read: ok = the link passed the check, url = the link read (null when none)
import { computed, onMounted, ref } from 'vue';
import { CircleCheck, CircleHelp, CircleX, Hand, History, LoaderCircle, RefreshCw, Smartphone } from '@lucide/vue';
import * as api from '../../../lib/api';
import type { SdmSettings, SunVerifyResult } from '../../../lib/types';
import { isDemo, loadMock } from '../../../lib/bridge';
import { plainError } from '../../../lib/plainErrors';
import { call } from '../../../state/app';
import Explain from '../../../components/Explain.vue';
import { LINK_KEYS, keyRef, type KeyMode } from './secureLink';
import LinkText from './LinkText.vue';

const props = defineProps<{ sdm: SdmSettings; keyMode: KeyMode; uid: string | null }>();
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
      error.value = 'No link returned. Set it up again.';
      emit('checked', false, null);
      return;
    }
    const res = await call(() =>
      api.sunVerify({
        url,
        sdm: JSON.parse(JSON.stringify(props.sdm)) as SdmSettings,
        metaReadKey: keyRef(props.keyMode, props.uid, LINK_KEYS.picc),
        fileReadKey: keyRef(props.keyMode, props.uid, LINK_KEYS.mac),
        lastCounter: latest.value?.counter ?? null,
      }),
    );
    reads.value = [...reads.value, { url, counter: res.counter, verdict: res.verdict }].slice(-5);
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

onMounted(read);

const RESULT = {
  valid: { icon: CircleCheck, cls: 'banner-ok', iconCls: 'text-ok', title: 'Working' },
  replay: { icon: History, cls: 'banner-warn', iconCls: 'text-warn', title: 'Valid codes, counter did not increase' },
  invalid: { icon: CircleX, cls: 'banner-danger', iconCls: 'text-danger', title: 'Check failed' },
  incomplete: { icon: CircleHelp, cls: 'banner-warn', iconCls: 'text-warn', title: 'Check incomplete' },
} as const;
</script>

<template>
  <div class="space-y-4">
    <div v-if="busy && !latest" class="flex items-center gap-2 text-muted">
      <LoaderCircle :size="16" class="spin" /> Reading link…
    </div>

    <div v-if="error" class="banner banner-danger" role="alert">
      <CircleX :size="18" class="mt-0.5 shrink-0 text-danger" />
      <p>{{ error }}</p>
    </div>

    <template v-if="latest">
      <div class="banner" :class="RESULT[latest.verdict].cls">
        <component :is="RESULT[latest.verdict].icon" :size="20" class="mt-0.5 shrink-0" :class="RESULT[latest.verdict].iconCls" />
        <div class="min-w-0">
          <p class="text-[15px] font-semibold">{{ RESULT[latest.verdict].title }}</p>
          <p v-if="latest.verdict === 'valid'" class="mt-0.5">
            Codes match.
            <template v-if="latest.counter !== null">
              <Explain term="tap counter">Tap count</Explain>: <span class="font-semibold">{{ latest.counter }}</span><template v-if="step !== null && step > 0"> (+{{ step }})</template>.
            </template>
          </p>
          <p v-else-if="latest.verdict === 'replay'" class="mt-0.5">Same link as before.</p>
          <p v-else-if="latest.verdict === 'invalid'" class="mt-0.5">Codes do not match the keys. Set it up again.</p>
          <p v-else class="mt-0.5">Codes unreadable. Set it up again.</p>
        </div>
      </div>

      <div>
        <p class="section-label mb-2">{{ reads.length > 1 ? 'Reads' : 'Link read' }}</p>
        <ul class="space-y-1.5">
          <li v-for="(r, i) in [...reads].reverse()" :key="r.url" class="flex items-start gap-3 rounded-lg border border-line px-3 py-2" :class="i > 0 ? 'opacity-60' : ''">
            <span class="w-16 shrink-0 text-xs text-muted">{{ r.counter !== null ? `Tap ${r.counter}` : '—' }}</span>
            <LinkText :url="r.url" class="min-w-0 flex-1" />
          </li>
        </ul>
      </div>

      <div v-if="latest.verdict === 'valid'" class="flex items-start gap-3 rounded-xl border border-line bg-surface-2 px-4 py-3">
        <Smartphone :size="20" class="mt-0.5 shrink-0 text-accent" />
        <div class="min-w-0 flex-1">
          <p class="font-semibold">Try a phone tap, then Read again</p>
          <p v-if="phoneUrl" class="mt-2 text-xs text-muted">Simulated phone opened: <LinkText :url="phoneUrl" /></p>
        </div>
      </div>
    </template>

    <div class="flex flex-wrap gap-2">
      <button class="btn" :disabled="busy" @click="read">
        <LoaderCircle v-if="busy" :size="14" class="spin" />
        <RefreshCw v-else :size="14" />
        Read again
      </button>
      <button v-if="isDemo && latest" class="btn text-violet" title="Demo only" @click="simulatePhoneTap"><Hand :size="14" /> Demo: phone tap</button>
    </div>
  </div>
</template>
