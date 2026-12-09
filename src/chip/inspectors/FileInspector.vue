<script setup lang="ts">
// File inspector, in two zones.
//   INFO     type, size, comm mode, "Locked forever"; the four access rights
//            (files/FileRules.vue); SDM of file 2 (PICC / MAC and the key that makes
//            each, the read counter); the content (files/FileContentView.vue)
//   ACTIONS  real buttons, enabled only when the key they need (or free access)
//            allows it; a disabled one shows a padlock in that key's colour:
//              content locked: Unlock Key N (the unlock dialog, one try per press)
//              file 2:  Write URI (wizard), Raw bytes (hex editor), Set up SDM (wizard),
//                       SDM off, Test SDM (files/SecureLinkPanel.vue), Check link
//              files 1 and 3: Content (editor, files/ContentEditor.vue)
//              all: Access rights (files/RulesEditor.vue, exact phrases for the risky ones),
//                   Lock forever (needs the C key unlocked on every file; wizard for
//                   file 2, rules editor preset to Never otherwise),
//                   Expert (raw settings and bytes), SDM layout (file 2)
//            An editor opens in place of the buttons. Writes run inside holdTag();
//            the chip is read again afterwards on its own.
// An open editor closes when the unlocked key changes (and the whole inspector
// is rebuilt for a new tag, see Inspector.vue), so nothing read or typed with
// one key or on one tag carries over.
//
// Props
//   fileNo: 1 | 2 | 3
import { computed, ref, watch } from 'vue';
import { FlaskConical, Link, SearchCheck, ShieldCheck, ShieldOff, Wrench } from '@lucide/vue';
import * as api from '../../lib/api';
import { CONFIRM } from '../../lib/api';
import { FREE, NEVER, settingsToInput } from '../../lib/fileSettings';
import { plainError } from '../../lib/plainErrors';
import { call, openAuth, openTask } from '../../state/app';
import { checkThisLink } from '../../views/tasks/read-write-check/handoff';
import { keyVersions, readKeyVersion } from '../keysui/keyFacts';
import { toast } from '../../state/toasts';
import { reopenRef } from '../../state/knownKeys';
import KeyMark from '../KeyMark.vue';
import ConfirmDialog from '../../components/ConfirmDialog.vue';
import Explain from '../../components/Explain.vue';
import { activeKey, canDo, fileViews, holdTag, keyStates, summary, unlock, type FileNo, type KeyNo } from '../chipState';
import { accessColor, accessInk, accessLabel, isKeyNo, keyColor, keyShort, keysOf } from '../keys';
import ActionButton from '../ActionButton.vue';
import SealIcon from '../SealIcon.vue';
import ContentEditor from '../files/ContentEditor.vue';
import FileContentView from '../files/FileContentView.vue';
import FileRules from '../files/FileRules.vue';
import RulesEditor from '../files/RulesEditor.vue';
import SecureLinkPanel from '../files/SecureLinkPanel.vue';
import PanelZones from '../panel/PanelZones.vue';

const props = defineProps<{ fileNo: FileNo }>();
const view = computed(() => fileViews.value[props.fileNo]);
const change = computed(() => view.value.rights.change);

const COMM = { plain: 'Plain', mac: 'MAC', full: 'Full (encrypted)' } as const;
const comm = computed(() => (view.value.settings ? COMM[view.value.settings.commMode] : null));

// ---- SDM (file 2)
const sdmOn = computed(() => props.fileNo === 2 && !!view.value.settings?.sdmEnabled);
const sdm = computed(() => (sdmOn.value ? view.value.settings!.sdm : null));
const secure = computed(() => sdmOn.value && summary.link.dynamic);
/** What the tag writes into the URI (PICC = encrypted UID + counter, or the plain mirrors; MAC) and the key that makes each. */
const roles = computed(() => {
  const s = sdm.value;
  if (!s) return [];
  const out: { name: string; key: number | null; cond: number }[] = [];
  if (isKeyNo(s.metaRead)) out.push({ name: 'PICC', key: s.metaRead, cond: s.metaRead });
  else if (s.metaRead === FREE) {
    const plain = [s.uidMirror && 'UID', s.readCtrMirror && 'Ctr'].filter(Boolean).join(' + ');
    if (plain) out.push({ name: plain, key: null, cond: FREE });
  }
  if (isKeyNo(s.fileRead)) out.push({ name: 'MAC', key: s.fileRead, cond: s.fileRead });
  return out;
});

/** Which editor is open in the ACTIONS zone (in place of the buttons). */
const editing = ref<null | 'content' | 'rules' | 'lock' | 'test'>(null);
function toggle(what: 'content' | 'rules' | 'lock' | 'test') {
  editing.value = editing.value === what ? null : what;
}
// Another key unlocked, or locked again: close the editor (its content was read, and is allowed, with the old key).
watch(activeKey, () => {
  editing.value = null;
});

/** Unlocks key `k` right away when its value is known in this window; else asks for it. */
async function unlockContent(k: KeyNo) {
  const ref = reopenRef(k) ?? (keyStates.value[k] === 'factory' ? ({ kind: 'default' } as const) : null);
  if (!ref) return openAuth(k);
  const r = await unlock(k, ref);
  if (!r.ok) toast('error', `${keyShort(k)} not unlocked`, r.message);
}

/** Content locked behind keys that are not unlocked: offer to unlock them. */
const unlockKeys = computed(() => (view.value.contentState === 'locked' && view.value.readConds ? keysOf(view.value.readConds) : []));

// ---- SDM off (file 2): the same URI, without the codes the tag writes into it.
const offOpen = ref(false);
const offBusy = ref(false);
const offError = ref<string | null>(null);
/** Letting anyone change the settings needs its phrase (the right stays as it is, but the tag command sends it again). */
const offPhrase = computed(() => (view.value.settings?.access.change === FREE ? CONFIRM.freeChange : null));
async function turnOff(phrase: string | null) {
  const fs = view.value.settings;
  if (!fs || !canDo(change.value)) return;
  offBusy.value = true;
  offError.value = null;
  try {
    const input = { ...settingsToInput(fs), sdmEnabled: false, sdm: null };
    await holdTag(() => call(() => api.fileChangeSettings(2, input, api.ackFor(phrase))));
    offOpen.value = false;
    toast('ok', 'SDM off');
  } catch (e) {
    offError.value = plainError(e);
    offOpen.value = false;
  } finally {
    offBusy.value = false;
  }
}

/** Check link: the link last read from the tag, when it is an SDM link; else an empty form. */
async function checkLink() {
  const url = summary.link.dynamic ? summary.link.url : null;
  if (!url) return openTask('check-link');
  // Key versions (read-only) tell whether the SDM keys are still the factory ones, to offer those first.
  const sdm = view.value.settings?.sdm;
  const ks = sdm ? [sdm.metaRead, sdm.fileRead].filter(isKeyNo) : [];
  await Promise.all(ks.filter((k) => keyVersions[k] === undefined).map((k) => readKeyVersion(k)));
  checkThisLink(url);
}
</script>

<template>
  <PanelZones>
    <template #info>
      <dl class="info-dl">
        <dt>Type</dt>
        <dd>
          <Explain v-if="fileNo === 1" term="CC">CC</Explain>
          <Explain v-else-if="fileNo === 2" term="NDEF">NDEF</Explain>
          <template v-else>Proprietary</template>
          <span v-if="view.sealed" class="vbadge vbadge-danger ml-1"><SealIcon :size="11" /> Locked forever</span>
        </dd>
        <dt>Size</dt>
        <dd class="tabular-nums">
          <template v-if="view.used !== null">{{ view.used }} / {{ view.size }} B</template>
          <template v-else-if="view.size">{{ view.size }} B</template>
          <template v-else>–</template>
        </dd>
        <dt>Comm</dt>
        <dd>{{ comm ?? '–' }}</dd>
      </dl>

      <p class="info-title">Access</p>
      <FileRules :file-no="fileNo" />

      <template v-if="fileNo === 2 && view.settings">
        <p class="info-title"><Explain term="SDM">SDM</Explain></p>
        <dl class="info-dl">
          <dt>State</dt>
          <dd>{{ sdmOn ? 'on' : 'off' }}</dd>
          <template v-for="r in roles" :key="r.name">
            <dt>{{ r.name }}</dt>
            <dd>
              <span
                class="vbadge cx-dimmable"
                :style="{ '--bc': accessColor(r.cond), '--bi': accessInk(r.cond), '--hit-color': accessColor(r.cond) }"
                :data-opens="r.key !== null ? String(r.key) : undefined"
                >{{ r.key !== null ? keyShort(r.key) : 'Anyone' }}</span
              >
            </dd>
          </template>
          <template v-if="sdm">
            <dt>Read ctr</dt>
            <dd class="tabular-nums">
              {{ summary.counter ?? '–' }}
              <span class="vbadge" :style="{ '--bc': accessColor(sdm.ctrRet), '--bi': accessInk(sdm.ctrRet) }" title="GetFileCounters"><SealIcon v-if="sdm.ctrRet === NEVER" :size="11" />{{ accessLabel(sdm.ctrRet) }}</span>
            </dd>
          </template>
        </dl>
      </template>

      <div class="mt-4">
        <FileContentView :file-no="fileNo" />
      </div>
    </template>

    <template #actions>
      <ContentEditor v-if="editing === 'content'" :file-no="fileNo" :initial-mode="fileNo === 2 ? 'hex' : undefined" @done="editing = null" @cancel="editing = null" />
      <RulesEditor v-else-if="editing === 'rules'" :file-no="fileNo" @done="editing = null" @cancel="editing = null" />
      <template v-else-if="editing === 'lock'">
        <RulesEditor :file-no="fileNo" preset="lock-forever" @done="editing = null" @cancel="editing = null" />
        <button v-if="fileNo === 2" type="button" class="btn btn-sm mt-2" @click="openTask('lock-forever')"><SealIcon :size="12" /> Guided lock</button>
      </template>
      <SecureLinkPanel v-else-if="editing === 'test'" @close="editing = null" />
      <div v-else class="act-grid">
        <button
          v-for="k in unlockKeys"
          :key="k"
          type="button"
          class="unlock wide"
          :style="{ '--kc': keyColor(k) }"
          @click="unlockContent(k)"
        >
          <KeyMark :key-no="k" :length="30" /> Unlock {{ keyShort(k) }}
        </button>

        <template v-if="fileNo === 2">
          <template v-if="!view.sealed">
          <ActionButton label="Write URI" :icon="Link" :needs="view.writeConds" :asks-for-key="true" trace-id="file:2:action-write" @click="openTask('write-link')" />
          <ActionButton label="Raw bytes" edit :needs="view.writeConds" trace-id="file:2:action-raw" @click="toggle('content')" />
          </template>
          <ActionButton v-if="!view.sealed" label="Set up SDM" :icon="ShieldCheck" :needs="change" :asks-for-key="true" trace-id="file:2:action-secure" @click="openTask('secure-link')" />
          <ActionButton
            v-if="sdmOn && !view.sealed"
            label="SDM off"
            :icon="ShieldOff"
            :needs="change"
            trace-id="file:2:action-sdm-off"
            @click="offOpen = true"
          />
          <ActionButton v-if="secure" label="Test SDM" :icon="FlaskConical" @click="toggle('test')" />
          <ActionButton label="Check link" :icon="SearchCheck" :needs-tag="false" @click="checkLink" />
        </template>
        <ActionButton v-else-if="!view.sealed" label="Content" edit :needs="view.writeConds" :trace-id="`file:${fileNo}:action-edit`" @click="toggle('content')" />

        <ActionButton v-if="!view.sealed" label="Access rights" edit :needs="change" :trace-id="`file:${fileNo}:action-rules`" @click="toggle('rules')" />
        <ActionButton
          v-if="!view.sealed"
          label="Lock forever"
          :icon="SealIcon"
          :needs="change"
          danger
          :trace-id="`file:${fileNo}:action-lock`"
          @click="toggle('lock')"
        />
        <ActionButton label="Expert" :icon="Wrench" :needs-tag="false" @click="openTask('file-expert', { fileNo })" />
        <ActionButton v-if="fileNo === 2" label="SDM layout" :icon="Wrench" :needs-tag="false" @click="openTask('sun-builder')" />
        <p v-if="offError" class="wide text-[12px] text-danger" role="status">{{ offError }}</p>
      </div>

      <ConfirmDialog
        :open="offOpen"
        title="SDM off"
        confirm-label="Turn off"
        :phrase="offPhrase"
        :busy="offBusy"
        @close="offOpen = false"
        @confirm="turnOff"
      >
        <p>URI kept, with zeros in place of PICC / MAC.</p>
      </ConfirmDialog>
    </template>
  </PanelZones>
</template>

<style scoped>
.unlock {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 7px;
  height: 32px;
  border-radius: 8px;
  border: 1px solid color-mix(in srgb, var(--kc) 70%, black 10%);
  font-size: 12.5px;
  font-weight: 650;
  color: #11151b;
  background: var(--kc);
  cursor: pointer;
  transition: opacity 0.12s;
}
.unlock:hover {
  opacity: 0.88;
}
</style>
