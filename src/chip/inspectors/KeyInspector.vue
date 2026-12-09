<script setup lang="ts">
// Key inspector, in two zones.
//   INFO     state (factory / own / unknown, "unlocked"), last authentication,
//            key version, its value (masked; known when this window already had
//            it: factory, typed to unlock, set with Replace; or from Your keys),
//            what it grants on this tag (../keysui/KeyOpensList.vue, same data as
//            the traces), and its saved copy in Your keys (status, version, date)
//   ACTIONS  unlock (../UnlockKey.vue: one try per press, one key at a time) or
//            lock again; Replace Key N (inline, ../keysui/ReplaceKeyEditor.vue),
//            Replace all keys, Reveal / Copy the value, Save to Your keys (the
//            separate backup), Read version
// Helpers live in ../keysui/.
//
// Props
//   keyNo: 0..4
import { computed, ref, watch } from 'vue';
import { Copy, Eye, EyeOff, RefreshCcw, RotateCw, Save, TriangleAlert } from '@lucide/vue';
import * as api from '../../lib/api';
import { copyText } from '../../lib/clipboard';
import { app, openTask, refreshVault, run, tagUid } from '../../state/app';
import { FACTORY_KEY_HEX, knownKey, noteForKey, type KnownSource } from '../../state/knownKeys';
import { toast } from '../../state/toasts';
import { settings } from '../../state/settings';
import ReplaceKeyEditor from '../keysui/ReplaceKeyEditor.vue';
import Explain from '../../components/Explain.vue';
import { activeKey, keyStates, present, summary, type KeyNo } from '../chipState';
import { keyColor, keyInk, keyShort } from '../keys';
import ActionButton from '../ActionButton.vue';
import UnlockKey from '../UnlockKey.vue';
import KeyOpensList from '../keysui/KeyOpensList.vue';
import { evidenceText, keyVersions, readKeyVersion, savedKey } from '../keysui/keyFacts';
import { useReveal } from '../keysui/useReveal';
import { KEY_STATE } from '../panel/names';
import PanelZones from '../panel/PanelZones.vue';

const props = defineProps<{ keyNo: KeyNo }>();

const state = computed(() => keyStates.value[props.keyNo]);
const isOpen = computed(() => activeKey.value === props.keyNo);
const version = computed(() => keyVersions[props.keyNo]);
const how = computed(() => evidenceText(props.keyNo, state.value));
const tone = computed(() => (state.value === 'custom' ? 'vbadge-ok' : ''));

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

// ---- The value: known in this window, else the saved copy (revealed on request)
const SOURCE: Record<KnownSource, string> = { factory: 'factory', typed: 'typed', replaced: 'set here' };
const known = computed(() => knownKey(props.keyNo) ?? (state.value === 'factory' ? { hex: FACTORY_KEY_HEX, source: 'factory' as const } : null));
const showKnown = ref(settings.showKeyValues);
watch([() => props.keyNo, () => settings.showKeyValues], () => (showKnown.value = settings.showKeyValues));
// "Show key values": the saved copy is revealed without pressing Reveal.
watch(
  () => [settings.showKeyValues, props.keyNo, rec.value?.id, tagUid.value, vaultOpen.value, app.cardGeneration] as const,
  ([on]) => {
    if (on && !known.value && shown.value === null && tagUid.value && rec.value && vaultOpen.value) void toggle(tagUid.value, rec.value);
  },
  { immediate: true },
);
const valueShown = computed(() => (known.value ? (showKnown.value ? known.value.hex : null) : shown.value));
const valueWhy = computed(() => (known.value ? null : savedWhy.value));
function toggleValue() {
  if (known.value) showKnown.value = !showKnown.value;
  else if (tagUid.value && rec.value) void toggle(tagUid.value, rec.value);
}
async function copyValue() {
  if (!known.value) {
    if (tagUid.value && rec.value) await copy(tagUid.value, rec.value);
    return;
  }
  if (await copyText(known.value.hex)) toast('ok', `${keyShort(props.keyNo)} copied`, 'Clear the clipboard when done.');
  else toast('error', 'Copy failed', 'Clipboard unavailable.');
}

// ---- Save to Your keys: the separate backup of a known value
const saveWhy = computed(() => {
  if (!known.value) return 'Value unknown';
  if (!tagUid.value) return 'UID hidden (Random ID)';
  if (!vaultOpen.value) return 'Your keys locked';
  return null;
});
const saving = ref(false);
async function saveValue() {
  if (saveWhy.value || !known.value || !tagUid.value) return;
  saving.value = true;
  try {
    const ok = await run(() => api.vaultPutKey(tagUid.value!, props.keyNo, known.value!.hex, version.value?.value ?? 0, 'active', noteForKey(known.value!.hex, null)), { context: 'Save to Your keys', noSessionSync: true });
    if (ok !== undefined) {
      await refreshVault();
      toast('ok', `${keyShort(props.keyNo)} saved to Your keys`);
    }
  } finally {
    saving.value = false;
  }
}

// ---- Replace (inline editor)
const replacing = ref(false);
watch(() => props.keyNo, () => (replacing.value = false));
</script>

<template>
  <PanelZones :style="{ '--kc': keyColor(keyNo), '--ki': keyInk(keyNo) }">
    <template #info>
      <dl class="info-dl">
        <dt>State</dt>
        <dd>
          <span class="vbadge" :class="tone"><TriangleAlert v-if="state === 'factory'" :size="11" class="text-warn" />{{ KEY_STATE[state] ?? state }}</span>
          <span v-if="isOpen" class="vbadge on">unlocked</span>
        </dd>
        <dt>Last auth</dt>
        <dd :class="{ 'text-muted': !how }">{{ how ?? '–' }}</dd>
        <dt>Version</dt>
        <dd class="tabular-nums" :class="{ 'text-muted': !version || version.note || version.loading }">{{ versionText }}</dd>
        <dt>Value</dt>
        <dd class="min-w-0">
          <template v-if="known || (rec && !savedWhy)">
            <span class="hex min-w-0" :class="valueShown ? 'break-all text-fg' : 'truncate text-subtle'">{{ valueShown ?? '•'.repeat(32) }}</span>
            <span class="text-[11px] text-subtle">{{ known ? SOURCE[known.source] : 'Your keys' }}<template v-if="!known && shown && left"> · {{ left }} s</template></span>
          </template>
          <span v-else class="text-muted">unknown</span>
        </dd>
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
          <template v-if="rec.note">
            <dt>Note</dt>
            <dd>{{ rec.note }}</dd>
          </template>
        </template>
      </dl>
    </template>

    <template #actions>
      <ReplaceKeyEditor v-if="replacing" :key-no="keyNo" @done="replacing = false" @cancel="replacing = false" />
      <template v-else>
      <UnlockKey :key-no="keyNo" />
      <div class="act-grid mt-2.5">
        <ActionButton class="wide" :label="`Replace ${keyShort(keyNo)}`" :icon="RefreshCcw" :needs="0" trace-id="keys:replace" @click="replacing = true" />
        <ActionButton class="wide" label="Replace all keys" :icon="RefreshCcw" :needs="0" :asks-for-key="true" @click="openTask('protect-keys')" />
        <ActionButton
          :label="valueShown ? 'Hide' : 'Reveal'"
          :icon="valueShown ? EyeOff : Eye"
          :busy="revealing"
          :needs-tag="false"
          :disabled-reason="valueWhy"
          @click="toggleValue"
        />
        <ActionButton label="Copy" :icon="Copy" :needs-tag="false" :disabled-reason="valueWhy" @click="copyValue" />
        <ActionButton label="Save to Your keys" :icon="Save" :busy="saving" :needs-tag="false" :disabled-reason="saveWhy" @click="saveValue" />
        <ActionButton label="Version" :icon="RotateCw" :busy="!!version?.loading" :disabled-reason="summary.loading ? 'Reading…' : null" @click="readKeyVersion(keyNo)" />
      </div>
      </template>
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
