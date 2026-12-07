<script setup lang="ts">
// File inspector: everything about one file of the chip, in plain words.
//   About          what the file is for, how full it is, how it travels over the air,
//                  and a "Locked forever" plate when nothing about it can change
//   What is inside   the content (text / hex with offsets), or a locked plate with the
//                  Unlock control preset to the key that grants reading (files/FileContentView.vue)
//   Secure link    file 2 with the secure link on: the p= / c= codes and the key that
//                  makes each, the tap counter, "Test it now" (files/SecureLinkPanel.vue)
//   What you can do  actions, each with a padlock in the colour of the key it needs and
//                  enabled only when that key (or free access) allows it:
//                    file 2: Write a simple link (wizard; "Edit raw bytes" on request),
//                            Set up a secure link (wizard), Turn the secure link off,
//                            Lock forever (wizard), Check a link
//                    files 1 and 3: Edit content (files/ContentEditor.vue),
//                            Lock forever (rules editor preset to Never)
//                    all: Change rules (files/RulesEditor.vue, exact phrases for the risky ones)
//                  Writes run inside holdTag(); the chip is read again afterwards on its own.
//   Who may do what  who can read and rewrite it, then the four rules as compact rows (files/FileRules.vue)
// An open editor closes when the unlocked key changes (and the whole inspector
// is rebuilt for a new tag, see Inspector.vue), so nothing read or typed with
// one key or on one tag carries over.
//
// Props
//   fileNo: 1 | 2 | 3
import { computed, ref, watch } from 'vue';
import { Binary, FilePen, Link, Lock, SearchCheck, Settings2, ShieldCheck, ShieldOff, Wrench } from '@lucide/vue';
import * as api from '../../lib/api';
import { CONFIRM } from '../../lib/api';
import { FREE, settingsToInput } from '../../lib/fileSettings';
import { plainError } from '../../lib/plainErrors';
import { call, openTask } from '../../state/app';
import { toast } from '../../state/toasts';
import ConfirmDialog from '../../components/ConfirmDialog.vue';
import Explain from '../../components/Explain.vue';
import { activeKey, canDo, fileViews, holdTag, summary, type FileNo } from '../chipState';
import { accessColor, effectiveCond, keysOf, keyShort } from '../keys';
import ActionButton from '../ActionButton.vue';
import SealIcon from '../SealIcon.vue';
import ContentEditor from '../files/ContentEditor.vue';
import FileContentView from '../files/FileContentView.vue';
import FileRules from '../files/FileRules.vue';
import RulesEditor from '../files/RulesEditor.vue';
import SecureLinkPanel from '../files/SecureLinkPanel.vue';
import Section from './Section.vue';

const props = defineProps<{ fileNo: FileNo }>();
const view = computed(() => fileViews.value[props.fileNo]);
const change = computed(() => view.value.rights.change);

const ABOUT: Record<FileNo, string> = {
  1: 'A small card that tells a phone this tag carries a link, and in which file to find it. Phones read it first, without a key, so it must stay readable by anyone.',
  2: 'The link a phone opens when it taps the tag, stored in the standard format phones understand. With the secure link on, the tag rewrites parts of it at every tap.',
  3: 'Free space for your own data, such as a batch number or a note. Phones do not read it; you decide which keys can.',
};

const AIR = {
  plain: { label: 'Plain', text: 'The content travels between tag and reader as it is.' },
  mac: { label: 'Signed', text: 'When a key is used, the content travels with a check code, so any change on the way is caught.' },
  full: { label: 'Encrypted', text: 'When a key is used, the content travels encrypted, so nobody listening can read it.' },
} as const;
const air = computed(() => (view.value.settings ? AIR[view.value.settings.commMode] : null));

const fill = computed(() => {
  const { used, size } = view.value;
  if (used === null || !size) return null;
  return Math.min(100, Math.round((used / size) * 100));
});

const secure = computed(() => props.fileNo === 2 && !!view.value.settings?.sdmEnabled && summary.link.dynamic);

/** Which inline editor is open under its action. */
const editing = ref<null | 'content' | 'rules' | 'lock'>(null);
function toggle(what: 'content' | 'rules' | 'lock') {
  editing.value = editing.value === what ? null : what;
}
// Another key unlocked, or locked again: close the editor (its content was read, and is allowed, with the old key).
watch(activeKey, () => {
  editing.value = null;
});

const canWrite = computed(() => canDo(view.value.writeConds));
const writeKeys = computed(() => (view.value.writeConds ? keysOf(view.value.writeConds) : []));
const writeColor = computed(() => (view.value.writeConds ? accessColor(effectiveCond(view.value.writeConds)) : 'var(--c-subtle)'));
/** Nobody can ever rewrite it: no raw editor to offer. */
const writeNever = computed(() => !!view.value.writeConds && keysOf(view.value.writeConds).length === 0 && !view.value.writeConds.includes(FREE));
const rawWhy = computed(() => {
  if (canWrite.value) return 'Edit the bytes of the link file by hand';
  if (writeKeys.value.length) return `Unlock ${writeKeys.value.map(keyShort).join(' or ')} to do this`;
  return 'Nobody can rewrite this file';
});

// ---- Turn the secure link off (file 2): the same link, without the codes the tag writes into it.
const sdmOn = computed(() => props.fileNo === 2 && !!view.value.settings?.sdmEnabled);
const offOpen = ref(false);
const offBusy = ref(false);
const offError = ref<string | null>(null);
/** Letting anyone change the rules needs its phrase (the rule stays as it is, but the tag command sends it again). */
const offPhrase = computed(() => (view.value.settings?.access.change === FREE ? CONFIRM.freeChange : null));
async function turnOff(phrase: string | null) {
  const fs = view.value.settings;
  if (!fs || !canDo(change.value)) return;
  offBusy.value = true;
  offError.value = null;
  try {
    const input = { ...settingsToInput(fs), sdmEnabled: false, sdm: null };
    await holdTag(() => call(() => api.fileChangeSettings(2, input, phrase)));
    offOpen.value = false;
    toast('ok', 'The secure link is off', 'The link stays the same at every tap. You can now write a simple link of any length.');
  } catch (e) {
    offError.value = plainError(e);
    offOpen.value = false;
  } finally {
    offBusy.value = false;
  }
}
</script>

<template>
  <div>
    <!-- About -->
    <div class="about" :class="{ sealed: view.sealed }">
      <template v-if="view.sealed">
        <span class="rivet tl" /><span class="rivet tr" /><span class="rivet bl" /><span class="rivet br" />
        <p class="seal"><SealIcon :size="14" /> Locked forever</p>
        <p class="mb-2 text-[12px] text-muted">Its rules can never change and its content can never be rewritten, not even with the master key.</p>
      </template>
      <p class="text-[12.5px] leading-relaxed text-muted">{{ ABOUT[fileNo] }}</p>
      <div class="mt-3 flex items-center gap-3">
        <div class="bar" role="img" :aria-label="fill === null ? 'Space used: not known' : `${view.used} of ${view.size} bytes used`">
          <div class="bar-fill" :style="{ transform: `scaleX(${(fill ?? 0) / 100})` }" />
        </div>
        <span class="shrink-0 text-[11.5px] tabular-nums text-subtle">
          <template v-if="view.used !== null">{{ view.used }} of {{ view.size }} bytes used</template>
          <template v-else-if="view.size">{{ view.size }} bytes</template>
        </span>
      </div>
      <p v-if="air" class="mt-2 text-[11.5px] text-subtle">
        Over the air: <b class="font-semibold text-muted">{{ air.label }}</b>
        <Explain title="Over the air" :text="`${air.text} Without a key (when anyone may read or write), it always travels as it is.`" />
      </p>
    </div>

    <Section title="What is inside">
      <FileContentView :file-no="fileNo" />
    </Section>

    <Section v-if="secure" title="Secure link">
      <SecureLinkPanel />
    </Section>

    <Section title="What you can do">
      <div class="space-y-2">
        <template v-if="fileNo === 2">
          <div>
            <ActionButton
              label="Write a simple link"
              description="A web address a phone opens with a tap."
              :icon="Link"
              :needs="view.writeConds"
              :asks-for-key="true"
              trace-id="file:2:action-write"
              @click="openTask('write-link')"
            />
            <button
              v-if="!writeNever"
              type="button"
              class="raw-link"
              :disabled="!canWrite"
              :title="rawWhy"
              :style="{ '--lc': writeColor }"
              @click="toggle('content')"
            >
              <Binary :size="12" /> {{ editing === 'content' ? 'Close the raw editor' : 'Or edit raw bytes' }}
            </button>
            <ContentEditor v-if="editing === 'content'" :file-no="2" initial-mode="hex" @done="editing = null" @cancel="editing = null" />
          </div>
          <ActionButton
            label="Set up a secure link"
            description="A link that changes at every tap, so copies can be spotted."
            :icon="ShieldCheck"
            :needs="change"
            :asks-for-key="true"
            trace-id="file:2:action-secure"
            @click="openTask('secure-link')"
          />
          <ActionButton
            v-if="sdmOn"
            label="Turn the secure link off"
            description="The link stays, but stops changing at every tap. Needed before a longer simple link."
            :icon="ShieldOff"
            :needs="change"
            :disabled-reason="view.sealed ? 'Already locked forever' : null"
            trace-id="file:2:action-sdm-off"
            @click="offOpen = true"
          />
          <p v-if="offError" class="text-[12px] text-danger" role="status">{{ offError }}</p>
        </template>
        <template v-else>
          <ActionButton
            label="Edit content"
            :description="fileNo === 1 ? 'Change the card info bytes. Only for experts.' : 'Type new text or bytes for this file.'"
            :icon="FilePen"
            :needs="view.writeConds"
            :trace-id="`file:${fileNo}:action-edit`"
            @click="toggle('content')"
          />
          <ContentEditor v-if="editing === 'content'" :file-no="fileNo" @done="editing = null" @cancel="editing = null" />
        </template>

        <ActionButton
          label="Change rules"
          description="Who may read, rewrite, and change the rules of this file."
          :icon="Settings2"
          :needs="change"
          :trace-id="`file:${fileNo}:action-rules`"
          @click="toggle('rules')"
        />
        <RulesEditor v-if="editing === 'rules'" :file-no="fileNo" @done="editing = null" @cancel="editing = null" />

        <ActionButton
          label="Lock forever"
          :description="fileNo === 2 ? 'Nobody can ever change the link or its rules again.' : 'Nobody can ever rewrite this file or change its rules again.'"
          :icon="Lock"
          :needs="change"
          :asks-for-key="fileNo === 2"
          :disabled-reason="view.sealed ? 'Already locked forever' : null"
          danger
          :trace-id="`file:${fileNo}:action-lock`"
          @click="fileNo === 2 ? openTask('lock-forever') : toggle('lock')"
        />
        <RulesEditor v-if="editing === 'lock' && fileNo !== 2" :file-no="fileNo" preset="lock-forever" @done="editing = null" @cancel="editing = null" />

        <ActionButton
          v-if="fileNo === 2"
          label="Check a link"
          description="Is a link from a tap real and new? Works without the tag."
          :icon="SearchCheck"
          :needs-tag="false"
          @click="openTask('check-link')"
        />
      </div>
      <div class="flex flex-col items-start">
        <button type="button" class="expert" @click="openTask('file-expert', { fileNo })">
          <Wrench :size="13" /> Expert tools: raw settings, bytes and the secure-link layout
        </button>
        <button v-if="fileNo === 2" type="button" class="expert mt-1!" @click="openTask('sun-builder')">
          <Wrench :size="13" /> Expert tools: build your own secure-link layout
        </button>
      </div>
    </Section>

    <Section title="Who may do what">
      <FileRules :file-no="fileNo" />
    </Section>

    <ConfirmDialog
      :open="offOpen"
      title="Turn the secure link off"
      confirm-label="Turn it off"
      :phrase="offPhrase"
      :busy="offBusy"
      @close="offOpen = false"
      @confirm="turnOff"
    >
      <p>The tag stops writing new codes into the link at every tap. The link stays on the tag, but its last codes no longer change, so copies can no longer be spotted.</p>
      <p class="mt-2 text-muted">The rules of the file stay as they are. You can set up a secure link again later.</p>
    </ConfirmDialog>
  </div>
</template>

<style scoped>
.about {
  position: relative;
  padding: 16px 20px 14px;
}
.about.sealed {
  margin: 12px 14px 4px;
  padding: 14px 18px;
  border-radius: 12px;
  border: 1px solid color-mix(in srgb, var(--metal-3) 80%, black 10%);
  background:
    repeating-linear-gradient(90deg, rgb(255 255 255 / 0.025) 0 1px, transparent 1px 3px),
    linear-gradient(180deg, var(--metal-3), var(--metal-1) 30%, var(--metal-2));
}
.rivet {
  position: absolute;
  width: 9px;
  height: 9px;
  border-radius: 99px;
  background: var(--rivet);
  box-shadow: 0 1px 1px rgb(0 0 0 / 0.5);
}
.rivet.tl { top: 6px; left: 6px; }
.rivet.tr { top: 6px; right: 6px; }
.rivet.bl { bottom: 6px; left: 6px; }
.rivet.br { bottom: 6px; right: 6px; }
.seal {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  margin-bottom: 6px;
  padding: 2px 9px;
  border-radius: 99px;
  font-size: 11px;
  font-weight: 700;
  letter-spacing: 0.05em;
  text-transform: uppercase;
  color: var(--access-never-ink);
  background: color-mix(in srgb, var(--access-never) 12%, transparent);
  border: 1px solid color-mix(in srgb, var(--access-never) 40%, transparent);
}
.bar {
  position: relative;
  flex: 1;
  height: 6px;
  border-radius: 99px;
  background: var(--c-border);
  overflow: hidden;
}
.bar-fill {
  height: 100%;
  border-radius: 99px;
  background: color-mix(in srgb, var(--c-fg) 38%, transparent);
  transform-origin: left center;
  transition: transform 0.4s ease;
}
.raw-link {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  margin: 5px 2px 0;
  font-size: 11.5px;
  font-weight: 600;
  color: var(--c-muted);
  cursor: pointer;
}
.raw-link:hover:not(:disabled) {
  color: var(--c-fg);
  text-decoration: underline;
}
.raw-link:disabled {
  cursor: not-allowed;
  opacity: 0.55;
}
.raw-link :deep(svg) {
  color: var(--lc);
}
.expert {
  display: inline-flex;
  align-items: center;
  text-align: left;
  gap: 6px;
  margin-top: 12px;
  font-size: 11.5px;
  color: var(--c-subtle);
  cursor: pointer;
}
.expert:hover {
  color: var(--c-fg);
  text-decoration: underline;
}
@media (prefers-reduced-motion: reduce) {
  .bar-fill {
    transition: none;
  }
}
</style>
