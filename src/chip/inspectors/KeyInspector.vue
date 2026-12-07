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
import { LoaderCircle, LockOpen, RefreshCcw, RotateCw, ShieldCheck } from '@lucide/vue';
import { app, openTask } from '../../state/app';
import Explain from '../../components/Explain.vue';
import { activeKey, hoverKey, keyStates, present, summary, type KeyNo } from '../chipState';
import { keyColor, keyInk, keyLabel, keyShort } from '../keys';
import ActionButton from '../ActionButton.vue';
import KeyGlyph from '../KeyGlyph.vue';
import UnlockKey from '../UnlockKey.vue';
import KeyOpensList from '../keysui/KeyOpensList.vue';
import KeyVaultCard from '../keysui/KeyVaultCard.vue';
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
      return { label: 'Factory', tone: 'warn' };
    case 'custom':
      return { label: 'Own key', tone: 'ok' };
    case 'checking':
      return { label: 'Checking…', tone: 'neutral' };
    default:
      return { label: 'Unknown', tone: 'neutral' };
  }
});

const versionText = computed(() => {
  const v = version.value;
  if (!present.value) return null;
  if (!v || (v.loading && v.value === null)) return 'Reading…';
  if (v.note) return v.note;
  return String(v.value);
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
          <div class="mt-2 flex flex-wrap items-center gap-1.5">
            <span class="pill" :class="`tone-${status.tone}`">
              <LoaderCircle v-if="state === 'checking'" :size="11" class="spin" />
              <template v-if="state === 'factory'"><Explain term="factory keys">{{ status.label }}</Explain></template>
              <template v-else>{{ status.label }}</template>
            </span>
            <span v-if="isOpen" class="pill tone-key"><LockOpen :size="11" :stroke-width="2.6" /> Unlocked</span>
          </div>
        </div>
      </div>

      <dl class="facts mt-3">
        <dt>Evidence</dt>
        <dd :class="{ 'text-muted': !how }">{{ how ?? (present ? 'Not tried yet' : '–') }}</dd>
        <dt>Key version</dt>
        <dd class="flex items-center gap-1.5">
          <span class="min-w-0 flex-1" :class="{ 'text-muted': !version || version.note || version.loading }">{{ versionText ?? '–' }}</span>
          <button
            v-if="present"
            type="button"
            class="btn btn-ghost btn-sm btn-icon -my-1"
            :disabled="version?.loading || summary.loading"
            aria-label="Read key version again"
            title="Read again"
            @click="readKeyVersion(keyNo)"
          >
            <RotateCw :size="12" :class="{ spin: version?.loading }" />
          </button>
        </dd>
      </dl>
    </section>

    <Section title="Unlock">
      <UnlockKey :key-no="keyNo" />
    </Section>

    <Section title="Opens">
      <KeyOpensList :key-no="keyNo" />
    </Section>

    <Section title="In Your keys">
      <KeyVaultCard :key-no="keyNo" :tag-version="version?.value ?? null" />
    </Section>

    <Section title="Actions">
      <div class="space-y-2">
        <ActionButton
          :label="`Replace ${keyShort(keyNo)}`"
:description="keyNo === 0 ? 'Saved to Your keys first. Relocks Key 0.' : 'Saved to Your keys first.'"
          :icon="RefreshCcw"
          :needs="0"
          :asks-for-key="true"
          trace-id="keys:replace"
          @click="replace"
        />
        <ActionButton
          label="Protect with new keys"
          description="All five keys, random"
          :icon="ShieldCheck"
          :needs="0"
          :asks-for-key="true"
          @click="openTask('protect-keys')"
        />
      </div>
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
