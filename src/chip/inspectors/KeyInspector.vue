<script setup lang="ts">
// Key inspector: everything about one key slot of the tag.
//   This key          its colour and name, factory / your own / not checked, how we know, key version
//   Unlock            the unlock control, preset to this key (one key at a time, wrong tries)
//   What it opens     file permissions and secure-link roles on this tag (same data as the traces)
//   In Your keys      saved or not, masked, with the vault's reveal / copy flow
//   What you can do   Replace this key (change-key wizard, save-first) and Protect with new keys
// Helpers live in ../keysui/.
//
// Props
//   keyNo: 0..4
import { computed, watch } from 'vue';
import { KeyRound, LoaderCircle, LockOpen, RefreshCcw, RotateCw, ShieldCheck } from '@lucide/vue';
import { app, openTask } from '../../state/app';
import Explain from '../../components/Explain.vue';
import { activeKey, hoverKey, keyStates, present, summary, type KeyNo } from '../chipState';
import { keyColor, keyInk, keyLabel, keyShort } from '../keys';
import ActionButton from '../ActionButton.vue';
import KeyGlyph from '../KeyGlyph.vue';
import UnlockKey from '../UnlockKey.vue';
import KeyOpensList from '../keysui/KeyOpensList.vue';
import KeyVaultCard from '../keysui/KeyVaultCard.vue';
import { KEY_COLOR_NAMES } from '../keysui/colorNames';
import { evidenceText, keyVersions, knownVersions, readKeyVersion } from '../keysui/keyFacts';
import Section from './Section.vue';

const props = defineProps<{ keyNo: KeyNo }>();

const state = computed(() => keyStates.value[props.keyNo]);
const isOpen = computed(() => activeKey.value === props.keyNo);
const version = computed(() => keyVersions[props.keyNo]);
const how = computed(() => evidenceText(props.keyNo, state.value));

const status = computed(() => {
  switch (state.value) {
    case 'factory':
      return { label: 'Factory key', tone: 'warn', text: 'The same key every new tag ships with, so anyone could use it.' };
    case 'custom':
      return { label: 'Your own key', tone: 'ok', text: 'A secret key of its own: the tag refuses the factory key here.' };
    case 'checking':
      return { label: 'Checking…', tone: 'neutral', text: 'Asking the tag…' };
    default:
      return { label: 'Not checked', tone: 'neutral', text: 'The tag never says which key it holds. Only trying a key tells: unlock it below.' };
  }
});

const versionText = computed(() => {
  const v = version.value;
  if (!present.value) return null;
  if (!v || (v.loading && v.value === null)) return 'Reading…';
  if (v.note) return v.note;
  if (v.value === 0) return state.value === 'custom' ? '0. Keys are usually given a new number when they are replaced.' : '0, as on every new tag.';
  return `${v.value}. It was set when this key was last replaced.`;
});

// Read the key version once the chip is idle (read-only, needs no key).
watch(
  () => [props.keyNo, present.value, !!app.tag, summary.loading, !!app.modal, app.authOpen, app.drawer, version.value === undefined] as const,
  () => {
    if (present.value && app.tag && !summary.loading && version.value === undefined) void readKeyVersion(props.keyNo);
  },
  { immediate: true },
);

function replace() {
  openTask('change-key', { initialSlot: props.keyNo, currentVersions: knownVersions() });
}
</script>

<template>
  <div :style="{ '--kc': keyColor(keyNo), '--ki': keyInk(keyNo) }">
    <!-- This key -->
    <section class="hero" @mouseenter="hoverKey(keyNo)" @mouseleave="hoverKey(null)">
      <div class="flex items-start gap-4">
        <div class="glyph-well" :class="{ open: isOpen }">
          <KeyGlyph :key-no="keyNo" :state="state" :height="78" :glow="isOpen" />
        </div>
        <div class="min-w-0 flex-1 pt-0.5">
          <p class="text-[15px] font-semibold tracking-tight" :style="{ color: keyInk(keyNo) }">
            <template v-if="keyNo === 0"><Explain term="master key">Master key</Explain></template>
            <template v-else>{{ keyLabel(keyNo) }}</template>
          </p>
          <p class="mt-0.5 flex items-center gap-1.5 text-[11.5px] text-subtle">
            <span class="swatch" aria-hidden="true" />
            Shown in {{ KEY_COLOR_NAMES[keyNo] }} everywhere on the chip
          </p>
          <div class="mt-2 flex flex-wrap items-center gap-1.5">
            <span class="pill" :class="`tone-${status.tone}`">
              <LoaderCircle v-if="state === 'checking'" :size="11" class="spin" />
              <template v-if="state === 'factory'"><Explain term="factory keys">{{ status.label }}</Explain></template>
              <template v-else>{{ status.label }}</template>
            </span>
            <span v-if="isOpen" class="pill tone-key"><LockOpen :size="11" :stroke-width="2.6" /> Unlocked now</span>
          </div>
        </div>
      </div>

      <p class="mt-3 text-[12.5px]">{{ status.text }}</p>
      <p class="mt-1 text-[12px] text-muted">
        <span class="font-semibold text-fg">How we know: </span>
        <template v-if="how">{{ how }}</template>
        <template v-else-if="present">Nothing has been tried with this key on this tag yet.</template>
        <template v-else>Place a tag on the reader.</template>
      </p>

      <dl class="facts mt-3">
        <dt><Explain title="Key version" text="A number from 0 to 255 kept next to each key. New tags have 0 everywhere; it usually goes up each time a key is replaced. It is not secret: anyone can read it, and it does not tell the key itself.">Key version</Explain></dt>
        <dd class="flex items-center gap-1.5">
          <span class="min-w-0 flex-1" :class="{ 'text-muted': !version || version.note || version.loading }">{{ versionText ?? '–' }}</span>
          <button
            v-if="present"
            type="button"
            class="btn btn-ghost btn-sm btn-icon -my-1"
            :disabled="version?.loading || summary.loading"
            aria-label="Read the key version again"
            title="Read again"
            @click="readKeyVersion(keyNo)"
          >
            <RotateCw :size="12" :class="{ spin: version?.loading }" />
          </button>
        </dd>
        <template v-if="keyNo === 0">
          <dt>Its job</dt>
          <dd>It is the only key that can replace keys (itself too) and change the chip settings. Lose it and nobody can change this tag again.</dd>
        </template>
      </dl>
    </section>

    <Section title="Unlock">
      <UnlockKey :key-no="keyNo" />
    </Section>

    <Section :title="`What ${keyShort(keyNo)} opens on this tag`">
      <KeyOpensList :key-no="keyNo" />
    </Section>

    <Section title="In Your keys">
      <KeyVaultCard :key-no="keyNo" :tag-version="version?.value ?? null" />
    </Section>

    <Section title="What you can do">
      <ol class="how">
        <li>Only the master key can replace keys. The steps ask for it (or use it when it is unlocked).</li>
        <li>The new key is saved in <Explain term="vault">Your keys</Explain> first, then written to the tag, then tried on it.</li>
        <li v-if="keyNo !== 0">The tag also wants the current {{ keyShort(keyNo) }}: the steps ask for it (factory key, Your keys, or pasted).</li>
        <li v-else>Replacing the master key locks it: unlock it again with the new key from Your keys.</li>
      </ol>
      <div class="mt-3 space-y-2">
        <ActionButton
          :label="keyNo === 0 ? 'Replace the master key' : `Replace ${keyShort(keyNo)}`"
          :description="`Put a new secret key in this slot. It is saved in Your keys before it is written.`"
          :icon="RefreshCcw"
          :needs="0"
          :asks-for-key="true"
          trace-id="keys:replace"
          @click="replace"
        />
        <ActionButton
          label="Protect with new keys"
          description="Replace all five keys with new random keys, saved in Your keys first."
          :icon="ShieldCheck"
          :needs="0"
          :asks-for-key="true"
          @click="openTask('protect-keys')"
        />
      </div>
      <p v-if="keyNo === 0 && state === 'factory'" class="mt-3 flex gap-1.5 text-[12px] text-warn">
        <KeyRound :size="13" class="mt-0.5 shrink-0" />
        <span>While the master key is the factory key, anyone with a reader could change this tag. Protect with new keys fixes that.</span>
      </p>
    </Section>
  </div>
</template>

<style scoped>
.hero {
  padding: 16px 20px;
  background:
    radial-gradient(120% 90% at 0% 0%, color-mix(in srgb, var(--kc) 12%, transparent), transparent 60%),
    transparent;
}
.glyph-well {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 70px;
  height: 92px;
  flex-shrink: 0;
  border-radius: 16px;
  border: 1px solid color-mix(in srgb, var(--kc) 28%, var(--c-border));
  background:
    radial-gradient(circle at 50% 35%, color-mix(in srgb, var(--kc) 18%, transparent), transparent 70%),
    var(--c-surface-2);
  transition: box-shadow 0.3s, border-color 0.3s;
}
.glyph-well.open {
  border-color: color-mix(in srgb, var(--kc) 60%, transparent);
  box-shadow: 0 0 24px -8px var(--kc);
}
.swatch {
  width: 9px;
  height: 9px;
  border-radius: 3px;
  background: var(--kc);
  box-shadow: 0 0 6px color-mix(in srgb, var(--kc) 60%, transparent);
}
.pill {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  height: 22px;
  padding: 0 9px;
  border-radius: 99px;
  font-size: 11.5px;
  font-weight: 650;
  border: 1px solid transparent;
}
.tone-ok {
  color: var(--c-ok);
  background: var(--c-ok-soft);
}
.tone-warn {
  color: var(--c-warn);
  background: var(--c-warn-soft);
}
.tone-neutral {
  color: var(--c-muted);
  background: var(--c-surface-3);
}
.tone-key {
  color: var(--ki);
  background: color-mix(in srgb, var(--kc) 14%, transparent);
  border-color: color-mix(in srgb, var(--kc) 40%, transparent);
}
.facts {
  display: grid;
  grid-template-columns: max-content 1fr;
  gap: 6px 14px;
  padding: 9px 11px;
  border-radius: 10px;
  font-size: 12.5px;
  background: color-mix(in srgb, var(--c-surface-2) 80%, transparent);
  border: 1px solid var(--c-border);
}
.facts dt {
  color: var(--c-muted);
}
.how {
  counter-reset: how;
  display: flex;
  flex-direction: column;
  gap: 4px;
  font-size: 12px;
  color: var(--c-muted);
}
.how li {
  counter-increment: how;
  position: relative;
  padding-left: 22px;
}
.how li::before {
  content: counter(how);
  position: absolute;
  left: 0;
  top: 1px;
  width: 16px;
  height: 16px;
  border-radius: 99px;
  font-size: 10px;
  font-weight: 700;
  line-height: 16px;
  text-align: center;
  color: var(--key-0-ink);
  background: color-mix(in srgb, var(--key-0) 16%, transparent);
}
@media (prefers-reduced-motion: reduce) {
  .glyph-well {
    transition: none;
  }
}
</style>
