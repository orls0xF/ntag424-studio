<script setup lang="ts">
// Whether this key is saved in "Your keys" (the vault) for the tag on the
// reader, with a masked field and the vault's reveal / copy flow (masked again
// after 20 seconds). Nothing here talks to the tag.
//
// Props
//   keyNo:       0..4
//   tagVersion:  key version read from the tag, or null (to spot a saved key that does not match)
import { computed } from 'vue';
import { Copy, Eye, EyeOff, LoaderCircle, TriangleAlert, Vault } from '@lucide/vue';
import { app, openVault, tagUid } from '../../state/app';
import Explain from '../../components/Explain.vue';
import VaultUnlock from '../../components/VaultUnlock.vue';
import { keyStates, present, type KeyNo } from '../chipState';
import { keyColor, keyInk, keyShort } from '../keys';
import { savedKey } from './keyFacts';
import { REVEAL_SECONDS, useReveal } from './useReveal';

const props = defineProps<{ keyNo: KeyNo; tagVersion: number | null }>();

const { shown, left, busy: revealing, toggle, copy } = useReveal();
const unlocked = computed(() => !!app.vault?.unlocked);
const saved = computed(() => savedKey(props.keyNo));
const rec = computed(() => saved.value.current);
const state = computed(() => keyStates.value[props.keyNo]);
const versionMismatch = computed(() => rec.value !== null && props.tagVersion !== null && rec.value.version !== props.tagVersion);

function day(iso: string): string {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? iso : d.toLocaleDateString([], { day: 'numeric', month: 'short', year: 'numeric' });
}
</script>

<template>
  <div class="vault-card" :style="{ '--kc': keyColor(keyNo), '--ki': keyInk(keyNo) }">
    <p v-if="!present" class="text-[12.5px] text-muted">Place a tag on the reader to see whether its {{ keyShort(keyNo) }} is saved.</p>

    <p v-else-if="!tagUid" class="text-[12.5px] text-warn">
      This tag hides its serial number (<Explain term="random UID">random ID</Explain>), so the app cannot tell which saved keys belong to it. Look it up in Your keys by its name.
    </p>

    <template v-else-if="!unlocked">
      <VaultUnlock :reason="`Unlock Your keys to see whether ${keyShort(keyNo)} of this tag is saved there.`" boxed />
    </template>

    <template v-else-if="!rec">
      <p class="text-[12.5px]">
        <span class="font-semibold">Not saved.</span>
        <span class="text-muted">
          <template v-if="state === 'factory'"> The tag still has the factory key here, so there is nothing secret to save.</template>
          <template v-else-if="state === 'custom'"> The tag has its own key here, but Your keys has no copy of it. Keep it somewhere safe, or replace it so the new one is saved.</template>
          <template v-else> Your keys has no key for this slot of this tag.</template>
        </span>
      </p>
    </template>

    <template v-else>
      <div class="flex flex-wrap items-center gap-x-2 gap-y-1 text-[12.5px]">
        <span class="status" :class="rec.status">{{ rec.status === 'active' ? 'Saved' : 'Waiting (pending)' }}</span>
        <span class="text-muted">version {{ rec.version }} · since {{ day(rec.createdAt) }}</span>
      </div>
      <p v-if="rec.note" class="mt-1 text-[12px] text-subtle">“{{ rec.note }}”</p>

      <div class="field mt-2.5">
        <span class="hex min-w-0 flex-1" :class="shown ? 'text-fg break-all' : 'truncate text-subtle'" :aria-label="shown ? `${keyShort(keyNo)}, shown` : `${keyShort(keyNo)}, hidden`">
          {{ shown ?? '•'.repeat(32) }}
        </span>
        <span v-if="shown" class="shrink-0 text-[11px] text-subtle tabular-nums" aria-live="polite">{{ left }} s</span>
        <button
          type="button"
          class="btn btn-ghost btn-sm btn-icon"
          :disabled="revealing"
          :aria-label="shown ? `Hide ${keyShort(keyNo)}` : `Reveal ${keyShort(keyNo)}`"
          :title="shown ? 'Hide' : `Reveal for ${REVEAL_SECONDS} seconds`"
          @click="tagUid && toggle(tagUid, rec)"
        >
          <LoaderCircle v-if="revealing" :size="13" class="spin" />
          <EyeOff v-else-if="shown" :size="13" />
          <Eye v-else :size="13" />
        </button>
        <button type="button" class="btn btn-ghost btn-sm btn-icon" :aria-label="`Copy ${keyShort(keyNo)}`" title="Copy" @click="tagUid && copy(tagUid, rec)">
          <Copy :size="13" />
        </button>
      </div>
      <p class="mt-1.5 text-[11.5px] text-subtle">Hidden by default. Revealed keys hide again after {{ REVEAL_SECONDS }} seconds. Anyone who sees it can use it.</p>

      <p v-if="rec.status === 'pending'" class="note warn">
        <TriangleAlert :size="13" class="shrink-0" />
        <span>This key was saved before a replacement that was not confirmed. If unlocking with Your keys works, the tag has it.</span>
      </p>
      <p v-else-if="saved.newerPending" class="note warn">
        <TriangleAlert :size="13" class="shrink-0" />
        <span>A newer key for this slot is waiting (pending, {{ day(saved.newerPending.createdAt) }}): a replacement may have been cut short. Open Your keys to sort it out.</span>
      </p>
      <p v-if="versionMismatch" class="note warn">
        <TriangleAlert :size="13" class="shrink-0" />
        <span>The tag says version {{ tagVersion }}, the saved key is version {{ rec.version }}: they may not be the same key.</span>
      </p>
      <p v-if="saved.retired" class="mt-1.5 text-[11.5px] text-subtle">{{ saved.retired }} older {{ saved.retired === 1 ? 'key is' : 'keys are' }} kept as history.</p>
    </template>

    <button v-if="present && (!tagUid || unlocked)" type="button" class="btn btn-ghost btn-sm mt-2 -ml-2" @click="openVault()"><Vault :size="13" /> Open Your keys</button>
  </div>
</template>

<style scoped>
.status {
  display: inline-flex;
  align-items: center;
  height: 20px;
  padding: 0 8px;
  border-radius: 99px;
  font-size: 11px;
  font-weight: 650;
}
.status.active {
  color: var(--c-ok);
  background: var(--c-ok-soft);
}
.status.pending {
  color: var(--c-warn);
  background: var(--c-warn-soft);
}
.field {
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 3px 4px 3px 10px;
  border-radius: 9px;
  border: 1px solid color-mix(in srgb, var(--kc) 30%, var(--c-border));
  background: var(--c-surface-2);
}
.field .hex {
  letter-spacing: 0.04em;
}
.note {
  display: flex;
  gap: 6px;
  margin-top: 8px;
  font-size: 12px;
  line-height: 1.4;
}
.note.warn {
  color: var(--c-warn);
}
</style>
