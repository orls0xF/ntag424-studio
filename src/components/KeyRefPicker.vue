<script setup lang="ts">
// Picks a key reference: factory default (16 × 00), typed hex, or a key stored
// in the vault for a UID (the current one, or any record: a pending key left by
// a failed key change, a retired key). Optionally allows "none" (e.g. reuse the
// current session). Typed key bytes stay in this component's local state.
import { computed, ref, watch } from 'vue';
import { Eye, EyeOff } from '@lucide/vue';
import type { KeyRef } from '../lib/types';
import { normalizeHex } from '../lib/hex';
import { app, openVault, tagUid } from '../state/app';

const props = withDefaults(
  defineProps<{
    keyNo: number;
    label?: string;
    /** Label of the "none" option; when set, the option is shown and maps to `null`. */
    noneLabel?: string | null;
    idPrefix?: string;
  }>(),
  { label: 'Key', noneLabel: null, idPrefix: 'key' },
);

const model = defineModel<KeyRef | null>({ default: null });
const valid = defineModel<boolean>('valid', { default: true });

type Kind = 'none' | 'default' | 'hex' | 'vault';
const kind = ref<Kind>(props.noneLabel ? 'none' : 'default');
const hex = ref('');
const showHex = ref(false);
const uid = ref<string>(tagUid.value ?? app.vaultEntries[0]?.uid ?? '');
/** Vault record id; '' = the current record (active, else newest pending). */
const recordId = ref('');

if (model.value) {
  kind.value = model.value.kind;
  if (model.value.kind === 'hex') hex.value = model.value.hex;
  if (model.value.kind === 'vault') {
    uid.value = model.value.uid;
    recordId.value = model.value.id ?? '';
  }
}

const vaultUnlocked = computed(() => !!app.vault?.unlocked);
const uidOptions = computed(() => app.vaultEntries.map((e) => ({ uid: e.uid, label: e.label })));
const hexNorm = computed(() => normalizeHex(hex.value));
const hexError = computed(() => {
  if (kind.value !== 'hex' || !hex.value) return null;
  if (!/^[0-9A-F]*$/.test(hexNorm.value)) return 'Only 0-9 and A-F are allowed.';
  if (hexNorm.value.length !== 32) return `${hexNorm.value.length}/32 hex digits.`;
  return null;
});
const slotRecords = computed(() => {
  const e = app.vaultEntries.find((x) => x.uid === uid.value);
  return (e?.keys ?? []).filter((k) => k.keyNo === props.keyNo).slice().reverse();
});
const vaultHasKey = computed(() => slotRecords.value.some((k) => k.status === 'active' || k.status === 'pending'));
const vaultHint = computed(() => {
  if (!uid.value) return '';
  if (recordId.value) {
    const r = slotRecords.value.find((k) => k.id === recordId.value);
    return r ? `This ${r.status === 'pending' ? 'waiting' : r.status === 'retired' ? 'old' : 'saved'} copy of Key ${props.keyNo}.` : 'This copy is no longer in Your keys.';
  }
  return vaultHasKey.value ? `The Key ${props.keyNo} in use for this tag (else the newest waiting one).` : `Your keys has no Key ${props.keyNo} for this tag.`;
});
const newerPending = computed(() => {
  if (recordId.value) return false;
  const newest = slotRecords.value[0];
  return !!newest && newest.status === 'pending' && slotRecords.value.some((k) => k.status === 'active');
});
function fmtDate(iso: string) {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? iso : d.toLocaleString('en-GB', { dateStyle: 'short', timeStyle: 'short' });
}

watch(
  () => tagUid.value,
  (u) => {
    if (u && !uid.value) uid.value = u;
  },
);
watch([uid, () => props.keyNo], () => {
  if (recordId.value && !slotRecords.value.some((k) => k.id === recordId.value)) recordId.value = '';
});

watch(
  [kind, hexNorm, uid, recordId, () => props.keyNo, vaultUnlocked],
  () => {
    switch (kind.value) {
      case 'none':
        model.value = null;
        valid.value = true;
        break;
      case 'default':
        model.value = { kind: 'default' };
        valid.value = true;
        break;
      case 'hex':
        model.value = /^[0-9A-F]{32}$/.test(hexNorm.value) ? { kind: 'hex', hex: hexNorm.value } : null;
        valid.value = model.value !== null;
        break;
      case 'vault':
        model.value =
          vaultUnlocked.value && /^[0-9A-F]{14}$/.test(uid.value)
            ? { kind: 'vault', uid: uid.value, keyNo: props.keyNo, id: recordId.value || null }
            : null;
        valid.value = model.value !== null;
        break;
    }
  },
  { immediate: true },
);

const kinds = computed(() => {
  const k: { id: Kind; label: string }[] = [];
  if (props.noneLabel) k.push({ id: 'none', label: props.noneLabel });
  k.push({ id: 'default', label: 'Factory key' }, { id: 'hex', label: 'Paste' }, { id: 'vault', label: 'Your keys' });
  return k;
});
</script>

<template>
  <div>
    <div class="mb-1 flex items-center justify-between gap-2">
      <span :id="`${idPrefix}-label`" class="label mb-0">{{ label }}</span>
      <div class="seg" role="group" :aria-label="`${label} source`">
        <button v-for="k in kinds" :key="k.id" type="button" :aria-pressed="kind === k.id" @click="kind = k.id">{{ k.label }}</button>
      </div>
    </div>
    <p v-if="kind === 'none'" class="help mt-0">Uses the key that is already unlocked; nothing is sent from here.</p>
    <p v-else-if="kind === 'default'" class="help mt-0">The key every new tag ships with (all zeros).</p>
    <div v-else-if="kind === 'hex'">
      <div class="relative">
        <input
          :id="`${idPrefix}-hex`"
          v-model="hex"
          :aria-labelledby="`${idPrefix}-label`"
          :type="showHex ? 'text' : 'password'"
          class="input mono pr-9"
          :class="{ invalid: !!hexError }"
          placeholder="32 characters, 0-9 and A-F"
          autocomplete="off"
          spellcheck="false"
        />
        <button type="button" class="btn btn-ghost btn-sm btn-icon absolute top-0.5 right-0.5" :aria-label="showHex ? 'Hide key' : 'Show key'" @click="showHex = !showHex">
          <EyeOff v-if="showHex" :size="14" />
          <Eye v-else :size="14" />
        </button>
      </div>
      <p v-if="hexError" class="field-error">{{ hexError }}</p>
    </div>
    <div v-else>
      <template v-if="vaultUnlocked">
        <div class="grid grid-cols-[3fr_2fr] gap-2">
          <select :id="`${idPrefix}-uid`" v-model="uid" class="select mono" :aria-label="`${label}: tag in Your keys`">
            <option v-if="!uidOptions.length" value="" disabled>No tags in Your keys yet</option>
            <option v-for="o in uidOptions" :key="o.uid" :value="o.uid">{{ o.uid }}{{ o.label ? ` · ${o.label}` : '' }}</option>
          </select>
          <select :id="`${idPrefix}-record`" v-model="recordId" class="select" :aria-label="`${label}: saved copy`">
            <option value="">Key in use</option>
            <option v-for="r in slotRecords" :key="r.id" :value="r.id">{{ r.status === 'pending' ? 'waiting' : r.status === 'retired' ? 'old' : 'in use' }} · version {{ r.version }} · {{ fmtDate(r.createdAt) }}</option>
          </select>
        </div>
        <p class="help" :class="{ 'text-warn!': !!uid && !recordId && !vaultHasKey }">{{ vaultHint }}</p>
        <p v-if="newerPending" class="help text-warn!">
          A newer waiting key exists for this slot (a key change may not have finished). If the key in use fails, pick the waiting one.
        </p>
      </template>
      <p v-else class="help mt-0">
        Your keys is locked.
        <button type="button" class="text-accent underline-offset-2 hover:underline" @click="openVault()">Open Your keys</button>
        to use saved keys.
      </p>
    </div>
  </div>
</template>
