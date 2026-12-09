<script setup lang="ts">
// Asks, in plain words, where a tag's keys come from: saved in "Your keys",
// the factory keys, or typed by hand. Unlocks "Your keys" in place when needed.
// Typed key bytes stay in this component and in the emitted choice only.
//
// Props
//   name:        string          radio group name
//   tagUid:      string | null   serial number of the tag on the reader (null when unknown)
//   allowAuto?:  boolean         offer "Find the tag automatically" among the saved tags (default false)
//   keyNo?:      number | null   key number that must be saved for the chosen tag (default null = any)
//   secondKey?:  boolean         allow a second, different typed key for the signature (default false)
//   initial?:    'vault' | 'factory' | 'paste'   option selected at first (default 'vault')
//   offerSession?: boolean       offer "Unlocked" when Key `keyNo` is the key unlocked now (default false)
//   offerKnown?:   boolean       offer the value of Key `keyNo` known in this window (typed / replaced; default false)
//   knownPair?:    { meta, sig } | null   both SDM key values known in this window: offered as "Known values"
// Model
//   v-model:     KeyChoice | null   null while the choice is not complete
import { computed, ref, watch } from 'vue';
import { Eye, EyeOff } from '@lucide/vue';
import { normalizeHex } from '../../../lib/hex';
import { app } from '../../../state/app';
import { knownKey } from '../../../state/knownKeys';
import { keyStates } from '../../../chip/chipState';
import ChoiceOption from './ChoiceOption.vue';
import VaultUnlock from '../../../components/VaultUnlock.vue';
import { entryName, savedSlots, type KeyChoice } from './keyChoice';

const props = withDefaults(
  defineProps<{
    name: string;
    tagUid: string | null;
    allowAuto?: boolean;
    keyNo?: number | null;
    secondKey?: boolean;
    initial?: 'vault' | 'factory' | 'paste';
    offerSession?: boolean;
    offerKnown?: boolean;
    knownPair?: { meta: string; sig: string } | null;
  }>(),
  { allowAuto: false, keyNo: null, secondKey: false, initial: 'vault', offerSession: false, offerKnown: false, knownPair: null },
);
const model = defineModel<KeyChoice | null>({ default: null });

const AUTO = '*';
const sessionOk = computed(() => props.offerSession && props.keyNo !== null && app.session?.keyNo === props.keyNo);
const known = computed(() => {
  if (props.knownPair) return { hex: props.knownPair.sig, source: 'this window' };
  const k = props.offerKnown && props.keyNo !== null ? knownKey(props.keyNo) : null;
  return k && k.source !== 'factory' ? k : null;
});
/** The app already has this key: it is the factory key (accepted by the tag, or checked). */
const factoryKnown = computed(
  () => props.keyNo !== null && (knownKey(props.keyNo)?.source === 'factory' || keyStates.value[props.keyNo] === 'factory'),
);
/** Pre-select a source that needs nothing more from the user when there is one. */
function bestSource(): KeyChoice['source'] {
  if (sessionOk.value) return 'session';
  if (known.value) return 'known';
  if (factoryKnown.value) return 'factory';
  return props.initial;
}
const source = ref<KeyChoice['source']>(bestSource());
/** The app already has the key (unlocked, known, factory accepted): only that choice shows, the others on request. */
const showAll = ref(!(sessionOk.value || known.value || factoryKnown.value));
// The unlocked key or the known value went away: back to the first choice.
watch([sessionOk, known], () => {
  if ((source.value === 'session' && !sessionOk.value) || (source.value === 'known' && !known.value)) {
    source.value = bestSource();
    showAll.value = true;
  }
});
const picked = ref<string>('');
/** The user chose a saved tag themselves: keep it. */
const touched = ref(false);
const first = ref('');
const second = ref('');
const useSecond = ref(false);
const reveal = ref(false);

const unlocked = computed(() => !!app.vault?.unlocked);
const entries = computed(() => app.vaultEntries);
const tagEntry = computed(() => (props.tagUid ? (entries.value.find((e) => e.uid === props.tagUid) ?? null) : null));
/** Show a list of saved tags (the tag on the reader is unknown, or any saved tag may have made a link). */
const showPicker = computed(() => props.allowAuto || !props.tagUid);

// Default pick: the tag on the reader when it is saved, else "find automatically" (or the first saved tag).
watch(
  [entries, tagEntry],
  () => {
    if (touched.value && (picked.value === AUTO || entries.value.some((e) => e.uid === picked.value))) return;
    picked.value = tagEntry.value?.uid ?? (props.allowAuto ? AUTO : (entries.value[0]?.uid ?? ''));
  },
  { immediate: true },
);

const chosenEntry = computed(() => {
  if (!showPicker.value) return tagEntry.value;
  return picked.value === AUTO ? null : (entries.value.find((e) => e.uid === picked.value) ?? null);
});

/** Plain problem with the saved keys, or null when they can be used. */
const vaultProblem = computed<string | null>(() => {
  if (!unlocked.value) return 'locked';
  if (!entries.value.length) return 'No saved tags yet';
  if (showPicker.value && picked.value === AUTO) return null;
  const e = chosenEntry.value;
  if (!e) return 'No saved keys for this tag';
  if (props.keyNo !== null && !savedSlots(e).includes(props.keyNo)) {
    return props.keyNo === 0
      ? `Key 0 of “${entryName(e)}” not saved`
      : `Key ${props.keyNo} of “${entryName(e)}” is not saved. Choose another option.`;
  }
  return null;
});

function hexProblem(v: string): string | null {
  const h = normalizeHex(v);
  if (!h) return null;
  if (!/^[0-9A-F]*$/.test(h)) return 'Only 0–9 and A–F';
  if (h.length !== 32) return `${h.length} of 32 characters`;
  return null;
}
const firstProblem = computed(() => hexProblem(first.value));
const secondProblem = computed(() => hexProblem(second.value));

watch(
  [source, picked, chosenEntry, vaultProblem, first, second, useSecond, known],
  () => {
    switch (source.value) {
      case 'session':
        model.value = { source: 'session' };
        break;
      case 'known':
        if (props.knownPair) {
          const { meta, sig } = props.knownPair;
          model.value = { source: 'paste', first: meta, second: sig === meta ? null : sig };
        } else model.value = known.value ? { source: 'known', hex: known.value.hex } : null;
        break;
      case 'vault':
        model.value = vaultProblem.value ? null : { source: 'vault', uid: showPicker.value && picked.value === AUTO ? null : (chosenEntry.value?.uid ?? null) };
        break;
      case 'factory':
        model.value = { source: 'factory' };
        break;
      case 'paste': {
        const a = normalizeHex(first.value);
        const b = normalizeHex(second.value);
        const okA = a.length === 32 && !firstProblem.value;
        const okB = !useSecond.value || (b.length === 32 && !secondProblem.value);
        model.value = okA && okB ? { source: 'paste', first: a, second: useSecond.value ? b : null } : null;
        break;
      }
    }
  },
  { immediate: true },
);
</script>

<template>
  <div class="space-y-2" role="radiogroup">
    <ChoiceOption v-if="sessionOk && (showAll || source === 'session')" v-model="source" :name="name" value="session" title="Unlocked" :description="`Key ${keyNo} · this window`" />
    <ChoiceOption v-if="known && (showAll || source === 'known')" v-model="source" :name="name" value="known" :title="knownPair ? 'Known values' : 'Known value'" :description="known.source" />
    <ChoiceOption v-if="showAll || source === 'vault'" v-model="source" :name="name" value="vault" title="Your keys">
      <VaultUnlock v-if="!unlocked">
        <template #missing>
          <p class="text-muted">No keys file yet</p>
        </template>
      </VaultUnlock>
      <template v-else>
        <div v-if="showPicker && entries.length" class="max-w-md">
          <label class="label" :for="`${name}-tag`">Tag</label>
          <select :id="`${name}-tag`" v-model="picked" class="select" @change="touched = true">
            <option v-if="allowAuto" :value="AUTO">Auto (try every saved tag)</option>
            <option v-for="e in entries" :key="e.uid" :value="e.uid">{{ entryName(e) }}{{ e.label.trim() ? ` · ${e.uid}` : '' }}</option>
          </select>
        </div>
        <p v-else-if="chosenEntry" class="text-muted">
          Saved for <span class="font-semibold text-fg">{{ entryName(chosenEntry) }}</span>
        </p>
        <p v-if="vaultProblem" class="mt-1 text-warn">{{ vaultProblem }}</p>
      </template>
    </ChoiceOption>

    <ChoiceOption v-if="showAll || source === 'factory'" v-model="source" :name="name" value="factory" title="Factory keys" description="All zeros" />

    <ChoiceOption v-if="showAll || source === 'paste'" v-model="source" :name="name" value="paste" title="Paste" description="32 hex characters">
      <div class="max-w-md space-y-2">
        <div class="relative">
          <input
            v-model="first"
            :type="reveal ? 'text' : 'password'"
            class="input mono pr-9"
            :class="{ invalid: !!firstProblem }"
            :aria-label="useSecond ? 'First key' : 'Key'"
            placeholder="32 characters"
            autocomplete="off"
            spellcheck="false"
          />
          <button type="button" class="btn btn-ghost btn-sm btn-icon absolute top-0.5 right-0.5" :aria-label="reveal ? 'Hide key' : 'Show key'" @click="reveal = !reveal">
            <EyeOff v-if="reveal" :size="14" />
            <Eye v-else :size="14" />
          </button>
        </div>
        <p v-if="firstProblem" class="field-error">{{ firstProblem }}</p>
        <template v-if="secondKey">
          <label class="flex items-center gap-2 text-muted">
            <input v-model="useSecond" type="checkbox" class="checkbox" />
            Different key for MAC
          </label>
          <template v-if="useSecond">
            <input
              v-model="second"
              :type="reveal ? 'text' : 'password'"
              class="input mono"
              :class="{ invalid: !!secondProblem }"
              aria-label="Signature key"
              placeholder="32 characters"
              autocomplete="off"
              spellcheck="false"
            />
            <p v-if="secondProblem" class="field-error">{{ secondProblem }}</p>
          </template>
        </template>
      </div>
    </ChoiceOption>
    <button v-if="!showAll" type="button" class="text-[12px] text-accent hover:underline" @click="showAll = true">Other source</button>
  </div>
</template>
