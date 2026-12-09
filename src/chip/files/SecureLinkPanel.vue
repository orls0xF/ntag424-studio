<script setup lang="ts">
// SDM test of file 2, for the ACTIONS zone of the file inspector: reads the
// NDEF file without a key (as any reader does: the SDM read counter moves on
// by one) and verifies PICC / MAC on this computer with the same logic as the
// "Check a link" task (checkLink), with the factory keys or Your keys.
//
// Props: none (file 2 only)
// Events
//   close   the panel's close button
import { computed, ref, watch } from 'vue';
import { CircleCheck, CircleHelp, CircleX, History, LoaderCircle, SearchCheck, X } from '@lucide/vue';
import { FREE } from '../../lib/fileSettings';
import { plainError } from '../../lib/plainErrors';
import { app, tagUid } from '../../state/app';
import { noteFactoryKeys } from '../../state/summary';
import { FACTORY_KEY_HEX, knownKey } from '../../state/knownKeys';
import VaultUnlock from '../../components/VaultUnlock.vue';
import { checkLink, type CheckOutcome } from '../../views/tasks/read-write-check/checkLink';
import { checkThisLink } from '../../views/tasks/read-write-check/handoff';
import { savedSlots, type KeyChoice } from '../../views/tasks/read-write-check/keyChoice';
import { activeKey, fileViews, holdTag, keyStates, lockAgain, present, reread, summary } from '../chipState';
import { isKeyNo, keyShort, type KeyNo } from '../keys';

const emit = defineEmits<{ close: [] }>();

const view = computed(() => fileViews.value[2]);
const sdm = computed(() => (view.value.settings?.sdmEnabled ? view.value.settings.sdm : null));

// ---- Test it now
const sigKey = computed<KeyNo | null>(() => (sdm.value && isKeyNo(sdm.value.fileRead) ? sdm.value.fileRead : null));
const metaKey = computed<KeyNo | null>(() => (sdm.value && isKeyNo(sdm.value.metaRead) ? sdm.value.metaRead : null));
const entry = computed(() => (tagUid.value ? (app.vaultEntries.find((e) => e.uid === tagUid.value) ?? null) : null));
const savedHere = computed(() => {
  const e = entry.value;
  if (!e || sigKey.value === null) return false;
  const slots = savedSlots(e);
  return slots.includes(sigKey.value) && (metaKey.value === null || slots.includes(metaKey.value));
});

const busy = ref(false);
const error = ref<string | null>(null);
const outcome = ref<CheckOutcome | null>(null);
const tested = ref<string | null>(null);

/** The value of key `k` this window has (typed, replaced, factory accepted), or null. */
function knownHex(k: KeyNo): string | null {
  return knownKey(k)?.hex ?? (keyStates.value[k] === 'factory' ? FACTORY_KEY_HEX : null);
}
/** Both SDM keys are known in this window, and one is not the factory key: no vault needed. */
const knownPair = computed(() => {
  if (sigKey.value === null) return null;
  const sig = knownHex(sigKey.value);
  const meta = metaKey.value === null ? sig : knownHex(metaKey.value);
  if (!sig || !meta || (sig === FACTORY_KEY_HEX && meta === FACTORY_KEY_HEX)) return null;
  return { meta, sig };
});

type Source = 'factory' | 'vault' | 'known';
function defaultSource(): Source {
  if (knownPair.value) return 'known';
  if (app.vault?.unlocked && savedHere.value) return 'vault';
  const ks = [sigKey.value, metaKey.value].filter((k): k is KeyNo => k !== null);
  return ks.some((k) => keyStates.value[k] === 'custom') ? 'vault' : 'factory';
}
const source = ref<Source>(defaultSource());
watch([savedHere, () => app.vault?.unlocked, knownPair], () => {
  if (!busy.value && !outcome.value) source.value = defaultSource();
});

const choice = computed<KeyChoice | null>(() => {
  if (source.value === 'factory') return { source: 'factory' };
  if (source.value === 'known') return knownPair.value ? { source: 'paste', first: knownPair.value.meta, second: knownPair.value.sig } : null;
  if (!app.vault?.unlocked) return null;
  return { source: 'vault', uid: entry.value?.uid ?? null };
});

const phonesCanRead = computed(() => {
  const a = view.value.settings?.access;
  return !!a && (a.read === FREE || a.readWrite === FREE);
});
const blocked = computed<string | null>(() => {
  if (!present.value) return 'No tag';
  if (!phonesCanRead.value) return 'R needs a key';
  if (sigKey.value === null) return 'No MAC';
  if (!choice.value) return 'Your keys locked';
  return null;
});

async function testNow() {
  if (blocked.value || busy.value || !choice.value) return;
  busy.value = true;
  error.value = null;
  outcome.value = null;
  const keys = choice.value;
  try {
    // The tag writes fresh codes only for a read without a key, like a phone's.
    await holdTag(async () => {
      if (activeKey.value !== null) await lockAgain();
      await reread();
    });
    const url = summary.link.url;
    if (!url || summary.files[2].template) {
      error.value = summary.linkNote ?? 'Link unreadable. Retry.';
      return;
    }
    tested.value = url;
    const fs = summary.files[2].settings;
    outcome.value = await checkLink({
      url,
      tagSdm: fs?.sdmEnabled ? fs.sdm : null,
      tagUid: tagUid.value,
      choice: keys,
      entries: app.vaultEntries,
    });
    if (keys.source === 'factory' && outcome.value.kind !== 'invalid' && outcome.value.kind !== 'cant') noteFactoryKeys([metaKey.value, sigKey.value].filter((k): k is KeyNo => k !== null));
  } catch (e) {
    error.value = plainError(e);
  } finally {
    busy.value = false;
  }
}

const VERDICT = {
  genuine: { title: 'Valid', icon: CircleCheck, tone: 'ok' },
  reused: { title: 'Replayed', icon: History, tone: 'warn' },
  invalid: { title: 'Invalid', icon: CircleX, tone: 'danger' },
  cant: { title: 'Not checked', icon: CircleHelp, tone: 'muted' },
} as const;
const verdict = computed(() => (outcome.value ? VERDICT[outcome.value.kind] : null));
</script>

<template>
  <div v-if="sdm" class="test">
    <div class="flex items-center gap-2">
      <p class="act-title m-0! flex-1">Test SDM</p>
      <div class="seg seg-xs" role="group" aria-label="Keys">
        <button v-if="knownPair" type="button" :aria-pressed="source === 'known'" title="Values known in this window" @click="source = 'known'">Known</button>
        <button type="button" :aria-pressed="source === 'factory'" @click="source = 'factory'">Factory</button>
        <button type="button" :aria-pressed="source === 'vault'" @click="source = 'vault'">Your keys</button>
      </div>
      <button type="button" class="btn btn-ghost btn-sm btn-icon -mr-1" aria-label="Close" @click="emit('close')"><X :size="14" /></button>
    </div>
    <VaultUnlock v-if="source === 'vault' && !app.vault?.unlocked" class="mt-2" />
    <button type="button" class="btn btn-primary mt-2 w-full" :disabled="!!blocked || busy" :title="blocked ?? (activeKey !== null ? `Locks ${keyShort(activeKey)}` : undefined)" @click="testNow">
      <LoaderCircle v-if="busy" :size="14" class="spin" /><SearchCheck v-else :size="14" /> Read &amp; verify
    </button>
    <p v-if="error" class="mt-2 text-[12px] text-danger" role="status">{{ error }}</p>

    <div v-if="outcome && verdict" class="verdict" :class="`v-${verdict.tone}`" role="status">
      <component :is="verdict.icon" :size="16" class="shrink-0" />
      <span class="font-semibold">{{ verdict.title }}</span>
      <span class="min-w-0 flex-1 truncate text-fg/80" :title="outcome.kind === 'genuine' || outcome.kind === 'reused' ? undefined : outcome.reason">
        <template v-if="outcome.kind === 'genuine' || outcome.kind === 'reused'"><template v-if="outcome.counter !== null">read ctr {{ outcome.counter }}</template></template>
        <template v-else>{{ outcome.reason }}</template>
      </span>
      <button v-if="tested" type="button" class="btn btn-sm" @click="checkThisLink(tested)">Details</button>
    </div>
  </div>
</template>

<style scoped>
.seg-xs > button {
  height: 22px;
  padding: 0 8px;
  font-size: 11px;
}
.verdict {
  display: flex;
  align-items: center;
  gap: 7px;
  margin-top: 8px;
  font-size: 12.5px;
}
.v-ok {
  color: var(--c-ok);
}
.v-warn {
  color: var(--c-warn);
}
.v-danger {
  color: var(--c-danger);
}
.v-muted {
  color: var(--c-muted);
}
</style>
