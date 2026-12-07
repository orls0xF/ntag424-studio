<script setup lang="ts">
// Editor for a FileSettingsInput: comm mode, access rights and SDM options with
// offsets. Fields the datasheet does not allow for the chosen options are hidden.
import { computed, watch } from 'vue';
import type { FileSettingsInput } from '../lib/types';
import { ACCESS_CHOICES, FREE, NEVER, SDM_OFFSET_FIELDS, defaultSdm, sdmFieldPresence, validateSdm } from '../lib/fileSettings';
import AccessSelect from './AccessSelect.vue';

const props = defineProps<{ fileNo: number; fileSize: number }>();
const model = defineModel<FileSettingsInput>({ required: true });

const KEYS_ONLY = [0, 1, 2, 3, 4];
const META_CHOICES = ACCESS_CHOICES;
const FILEREAD_CHOICES = [...KEYS_ONLY, NEVER];

watch(
  () => model.value.sdmEnabled,
  (on) => {
    if (on && !model.value.sdm) model.value.sdm = defaultSdm();
  },
  { immediate: true },
);

const presence = computed(() => (model.value.sdm ? sdmFieldPresence(model.value.sdm) : null));
const offsetFields = computed(() => SDM_OFFSET_FIELDS.filter(([k]) => presence.value?.[k]));
const warnings = computed(() => (model.value.sdmEnabled && model.value.sdm ? validateSdm(model.value.sdm, props.fileSize) : []));

function setOffset(key: (typeof SDM_OFFSET_FIELDS)[number][0], v: string) {
  if (!model.value.sdm) return;
  const n = v.trim() === '' ? null : Number(v.trim().toLowerCase().startsWith('0x') ? parseInt(v.trim(), 16) : v);
  model.value.sdm[key] = n === null || Number.isNaN(n) ? null : n;
}
</script>

<template>
  <div class="space-y-4">
    <div class="grid grid-cols-2 gap-3 xl:grid-cols-5">
      <div>
        <label class="label" :for="`cm-${fileNo}`">Comm mode</label>
        <select :id="`cm-${fileNo}`" v-model="model.commMode" class="select">
          <option value="plain">Plain</option>
          <option value="mac">MAC</option>
          <option value="full">Full (encrypted)</option>
        </select>
      </div>
      <div>
        <label class="label" :for="`ar-${fileNo}`">Read</label>
        <AccessSelect :id="`ar-${fileNo}`" v-model="model.access.read" />
      </div>
      <div>
        <label class="label" :for="`aw-${fileNo}`">Write</label>
        <AccessSelect :id="`aw-${fileNo}`" v-model="model.access.write" />
      </div>
      <div>
        <label class="label" :for="`arw-${fileNo}`">Read & Write</label>
        <AccessSelect :id="`arw-${fileNo}`" v-model="model.access.readWrite" />
      </div>
      <div>
        <label class="label" :for="`ac-${fileNo}`">Change</label>
        <AccessSelect :id="`ac-${fileNo}`" v-model="model.access.change" />
      </div>
    </div>
    <p v-if="model.access.change === NEVER" class="banner banner-danger py-2 text-xs">
      Change = Never locks these settings forever. Applying requires typing the LOCK FOREVER phrase.
    </p>
    <p v-else-if="model.access.change === FREE" class="banner banner-danger py-2 text-xs">
      Change = Free lets anyone with a phone change these settings without a key, including disabling SDM or locking them forever.
      Applying requires typing the FREE CHANGE phrase.
    </p>

    <label v-if="fileNo === 2" class="flex cursor-pointer items-center gap-2">
      <input v-model="model.sdmEnabled" type="checkbox" class="checkbox" />
      <span class="font-medium">Secure Dynamic Messaging (SDM)</span>
      <span class="text-xs text-subtle">FileOption bit 6</span>
    </label>
    <p v-else class="help mt-0">Secure Dynamic Messaging is only available on file 02 (the NDEF file).</p>

    <div v-if="fileNo === 2 && model.sdmEnabled && model.sdm" class="space-y-4 rounded-lg border border-line p-3">
      <div class="flex flex-wrap gap-x-5 gap-y-2">
        <label class="flex items-center gap-2"><input v-model="model.sdm.uidMirror" type="checkbox" class="checkbox" /> UID mirror</label>
        <label class="flex items-center gap-2"><input v-model="model.sdm.readCtrMirror" type="checkbox" class="checkbox" /> Read counter mirror</label>
        <label class="flex items-center gap-2"><input v-model="model.sdm.readCtrLimitEnabled" type="checkbox" class="checkbox" /> Counter limit</label>
        <label class="flex items-center gap-2"><input v-model="model.sdm.encFileData" type="checkbox" class="checkbox" /> Encrypted file data</label>
        <label class="flex items-center gap-2"><input v-model="model.sdm.asciiEncoding" type="checkbox" class="checkbox" /> ASCII encoding</label>
      </div>
      <div class="grid grid-cols-3 gap-3">
        <div>
          <label class="label" :for="`mr-${fileNo}`">MetaRead</label>
          <AccessSelect :id="`mr-${fileNo}`" v-model="model.sdm.metaRead" :options="META_CHOICES" />
          <p class="help">Key: encrypted PICCData · Free: plain UID/counter · Never: none</p>
        </div>
        <div>
          <label class="label" :for="`fr-${fileNo}`">FileRead</label>
          <AccessSelect :id="`fr-${fileNo}`" v-model="model.sdm.fileRead" :options="FILEREAD_CHOICES" />
          <p class="help">Key used for SDMMAC and ENC data</p>
        </div>
        <div>
          <label class="label" :for="`cr-${fileNo}`">CtrRet</label>
          <AccessSelect :id="`cr-${fileNo}`" v-model="model.sdm.ctrRet" :options="[...KEYS_ONLY, FREE, NEVER]" />
          <p class="help">Access to GetFileCounters</p>
        </div>
      </div>
      <div v-if="offsetFields.length" class="grid grid-cols-2 gap-3 xl:grid-cols-4">
        <div v-for="[key, label] in offsetFields" :key="key">
          <label class="label" :for="`off-${fileNo}-${key}`">{{ label }}</label>
          <input
            :id="`off-${fileNo}-${key}`"
            class="input mono"
            :class="{ invalid: model.sdm[key] === null }"
            :value="model.sdm[key] ?? ''"
            inputmode="numeric"
            placeholder="decimal or 0x…"
            @input="setOffset(key, ($event.target as HTMLInputElement).value)"
          />
        </div>
      </div>
      <ul v-if="warnings.length" class="space-y-1">
        <li v-for="w in warnings" :key="w" class="text-xs text-warn">• {{ w }}</li>
      </ul>
    </div>
  </div>
</template>
