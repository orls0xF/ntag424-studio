<script setup lang="ts">
// Key inspector, in two zones.
//   INFO     state (factory / own / unknown, "unlocked"), last authentication,
//            key version, what it grants on this tag (../keysui/KeyOpensList.vue,
//            same data as the traces), and its saved copy in Your keys (status,
//            version, date, masked value; revealed for 20 s on request)
//   ACTIONS  unlock (../UnlockKey.vue: one try per press, one key at a time) or
//            lock again; Replace Key N (change-key wizard, save-first), Protect
//            (all keys), Reveal / Copy the saved key, Your keys, Read version
// Helpers live in ../keysui/.
//
// Props
//   keyNo: 0..4
import { computed, watch } from 'vue';
import { Copy, Eye, EyeOff, RefreshCcw, RotateCw, ShieldCheck, Vault } from '@lucide/vue';
import { app, openTask, openVault, tagUid } from '../../state/app';
import Explain from '../../components/Explain.vue';
import { activeKey, keyStates, present, summary, type KeyNo } from '../chipState';
import { keyColor, keyInk, keyShort } from '../keys';
import ActionButton from '../ActionButton.vue';
import UnlockKey from '../UnlockKey.vue';
import KeyOpensList from '../keysui/KeyOpensList.vue';
import { evidenceText, keyVersions, knownVersions, readKeyVersion, savedKey } from '../keysui/keyFacts';
import { useReveal } from '../keysui/useReveal';
import { KEY_STATE } from '../panel/names';
import PanelZones from '../panel/PanelZones.vue';

const props = defineProps<{ keyNo: KeyNo }>();

const state = computed(() => keyStates.value[props.keyNo]);
const isOpen = computed(() => activeKey.value === props.keyNo);
const version = computed(() => keyVersions[props.keyNo]);
const how = computed(() => evidenceText(props.keyNo, state.value));
const tone = computed(() => ({ factory: 'vbadge-warn', custom: 'vbadge-ok' })[state.value as 'factory' | 'custom'] ?? '');

const versionText = computed(() => {
  const v = version.value;
  if (!present.value) return '–';
  if (!v || (v.loading && v.value === null)) return '…';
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

// ---- Saved copy in Your keys
const { shown, left, busy: revealing, toggle, copy } = useReveal();
const vaultOpen = computed(() => !!app.vault?.unlocked);
const saved = computed(() => savedKey(props.keyNo));
const rec = computed(() => saved.value.current);
const mismatch = computed(() => rec.value !== null && version.value?.value != null && rec.value.version !== version.value.value);
const savedWhy = computed(() => {
  if (!present.value) return 'No tag';
  if (!tagUid.value) return 'UID hidden (Random ID)';
  if (!vaultOpen.value) return 'Your keys locked';
  if (!rec.value) return 'Not saved';
  return null;
});
function day(iso: string): string {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? iso : d.toLocaleDateString([], { day: 'numeric', month: 'short', year: 'numeric' });
}

function replace() {
  openTask('change-key', { initialSlot: props.keyNo, currentVersions: knownVersions() });
}
</script>

<template>
  <PanelZones :style="{ '--kc': keyColor(keyNo), '--ki': keyInk(keyNo) }">
    <template #info>
      <dl class="info-dl">
        <dt>State</dt>
        <dd>
          <span class="vbadge" :class="tone">{{ KEY_STATE[state] ?? state }}</span>
          <span v-if="isOpen" class="vbadge on">unlocked</span>
        </dd>
        <dt>Last auth</dt>
        <dd :class="{ 'text-muted': !how }">{{ how ?? '–' }}</dd>
        <dt>Version</dt>
        <dd class="tabular-nums" :class="{ 'text-muted': !version || version.note || version.loading }">{{ versionText }}</dd>
      </dl>

      <p class="info-title">Grants</p>
      <KeyOpensList :key-no="keyNo" />

      <p class="info-title">Your keys</p>
      <dl class="info-dl">
        <dt>Saved</dt>
        <dd>
          <template v-if="!tagUid && present"><Explain term="random UID">Random ID</Explain>: UID hidden</template>
          <template v-else-if="savedWhy">{{ savedWhy === 'Not saved' ? 'no' : savedWhy }}</template>
          <template v-else-if="rec">
            <span class="vbadge" :class="rec.status === 'active' ? 'vbadge-ok' : 'vbadge-warn'">{{ rec.status === 'active' ? 'in use' : 'pending' }}</span>
            <span class="text-muted">v{{ rec.version }} · {{ day(rec.createdAt) }}</span>
            <span v-if="saved.newerPending" class="vbadge vbadge-warn" :title="`Newer pending key, ${day(saved.newerPending.createdAt)}`">newer pending</span>
            <span v-if="mismatch" class="vbadge vbadge-warn" :title="`Tag v${version?.value}, saved v${rec.version}`">version mismatch</span>
          </template>
        </dd>
        <template v-if="rec && !savedWhy">
          <dt>Value</dt>
          <dd class="min-w-0">
            <span class="hex min-w-0" :class="shown ? 'break-all text-fg' : 'truncate text-subtle'">{{ shown ?? '•'.repeat(32) }}</span>
            <span v-if="shown" class="text-[11px] text-subtle tabular-nums" aria-live="polite">{{ left }} s</span>
          </dd>
          <template v-if="rec.note">
            <dt>Note</dt>
            <dd>{{ rec.note }}</dd>
          </template>
        </template>
      </dl>
    </template>

    <template #actions>
      <UnlockKey :key-no="keyNo" />
      <div class="act-grid mt-2.5">
        <ActionButton :label="`Replace ${keyShort(keyNo)}`" :icon="RefreshCcw" :needs="0" :asks-for-key="true" trace-id="keys:replace" @click="replace" />
        <ActionButton label="Protect all" :icon="ShieldCheck" :needs="0" :asks-for-key="true" @click="openTask('protect-keys')" />
        <ActionButton
          :label="shown ? 'Hide' : 'Reveal'"
          :icon="shown ? EyeOff : Eye"
          :busy="revealing"
          :needs-tag="false"
          :disabled-reason="savedWhy"
          @click="tagUid && rec && toggle(tagUid, rec)"
        />
        <ActionButton label="Copy" :icon="Copy" :needs-tag="false" :disabled-reason="savedWhy" @click="tagUid && rec && copy(tagUid, rec)" />
        <ActionButton label="Your keys" :icon="Vault" :needs-tag="false" @click="openVault()" />
        <ActionButton label="Version" :icon="RotateCw" :busy="!!version?.loading" :disabled-reason="summary.loading ? 'Reading…' : null" @click="readKeyVersion(keyNo)" />
      </div>
    </template>
  </PanelZones>
</template>

<style scoped>
.vbadge.on {
  --bc: var(--kc);
  color: #11151b;
  background: var(--kc);
}
</style>
