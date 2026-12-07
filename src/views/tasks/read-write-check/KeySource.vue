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
// Model
//   v-model:     KeyChoice | null   null while the choice is not complete
import { computed, ref, watch } from 'vue';
import { Eye, EyeOff } from '@lucide/vue';
import { normalizeHex } from '../../../lib/hex';
import { app } from '../../../state/app';
import Explain from '../../../components/Explain.vue';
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
    initial?: KeyChoice['source'];
  }>(),
  { allowAuto: false, keyNo: null, secondKey: false, initial: 'vault' },
);
const model = defineModel<KeyChoice | null>({ default: null });

const AUTO = '*';
const source = ref<KeyChoice['source']>(props.initial);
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
  if (!entries.value.length) return 'You have not saved keys for any tag yet. Choose another option.';
  if (showPicker.value && picked.value === AUTO) return null;
  const e = chosenEntry.value;
  if (!e) return 'No keys are saved for the tag on the reader. Choose another option.';
  if (props.keyNo !== null && !savedSlots(e).includes(props.keyNo)) {
    return props.keyNo === 0
      ? `The master key of “${entryName(e)}” is not saved. Choose another option.`
      : `Key ${props.keyNo} of “${entryName(e)}” is not saved. Choose another option.`;
  }
  return null;
});

function hexProblem(v: string): string | null {
  const h = normalizeHex(v);
  if (!h) return null;
  if (!/^[0-9A-F]*$/.test(h)) return 'Use only the digits 0–9 and the letters A–F.';
  if (h.length !== 32) return `A key has 32 characters; this one has ${h.length}.`;
  return null;
}
const firstProblem = computed(() => hexProblem(first.value));
const secondProblem = computed(() => hexProblem(second.value));

watch(
  [source, picked, chosenEntry, vaultProblem, first, second, useSecond],
  () => {
    switch (source.value) {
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
    <ChoiceOption v-model="source" :name="name" value="vault" title="Saved in Your keys" description="Use the keys you saved on this computer when you set up the tag.">
      <VaultUnlock v-if="!unlocked" reason="Your keys are locked. Type your password to use them.">
        <template #missing>
          <p class="text-muted">You have not saved any keys on this computer yet, so there is nothing to use here. Choose another option.</p>
        </template>
      </VaultUnlock>
      <template v-else>
        <div v-if="showPicker && entries.length" class="max-w-md">
          <label class="label" :for="`${name}-tag`">Which tag?</label>
          <select :id="`${name}-tag`" v-model="picked" class="select" @change="touched = true">
            <option v-if="allowAuto" :value="AUTO">Find it automatically (try every saved tag)</option>
            <option v-for="e in entries" :key="e.uid" :value="e.uid">{{ entryName(e) }}{{ e.label.trim() ? ` · ${e.uid}` : '' }}</option>
          </select>
        </div>
        <p v-else-if="chosenEntry" class="text-muted">
          Using the keys saved for <span class="font-semibold text-fg">{{ entryName(chosenEntry) }}</span>.
        </p>
        <p v-if="vaultProblem" class="mt-1 text-warn">{{ vaultProblem }}</p>
      </template>
    </ChoiceOption>

    <ChoiceOption v-model="source" :name="name" value="factory" title="Factory keys" description="The tag still has the keys it came with." />

    <ChoiceOption v-model="source" :name="name" value="paste" title="Type or paste a key" description="A key is 32 characters long, made of 0–9 and A–F.">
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
          <button type="button" class="btn btn-ghost btn-sm btn-icon absolute top-0.5 right-0.5" :aria-label="reveal ? 'Hide the key' : 'Show the key'" @click="reveal = !reveal">
            <EyeOff v-if="reveal" :size="14" />
            <Eye v-else :size="14" />
          </button>
        </div>
        <p v-if="firstProblem" class="field-error">{{ firstProblem }}</p>
        <template v-if="secondKey">
          <label class="flex items-center gap-2 text-muted">
            <input v-model="useSecond" type="checkbox" class="checkbox" />
            The tag uses a different key for the signature at the end of the link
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
    <p class="help">
      Not sure? <Explain term="factory keys">Factory keys</Explain> are right for a tag nobody has protected with keys yet.
    </p>
  </div>
</template>
