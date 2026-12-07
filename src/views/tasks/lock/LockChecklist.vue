<script setup lang="ts">
// Step 2 of "Lock forever": what should be in place before locking, with the
// live state of each item, why it matters, and the task that fixes it.
// State lives in useLockChecklist() (owned by the task), so it survives Back.
import { computed } from 'vue';
import { ArrowRight, DatabaseBackup, LoaderCircle, Play, ShieldQuestion } from '@lucide/vue';
import { app } from '../../../state/app';
import { linkBase } from '../../../lib/secureLink';
import { useTagSummary } from '../../../state/summary';
import { openTask } from '../tasks';
import Explain from '../../../components/Explain.vue';
import ChecklistItem from './ChecklistItem.vue';
import VaultUnlock from '../../../components/VaultUnlock.vue';
import type { LockChecklist } from './checklist';

const props = defineProps<{ list: LockChecklist }>();

const { summary } = useTagSummary();
const s = computed(() => props.list.state);
const st = computed(() => props.list.status.value);
const vaultUnlocked = computed(() => !!app.vault?.unlocked);

const keysValue = computed(
  () => ({ custom: 'Your own keys', factory: 'Still the factory keys', checking: 'Checking…', unknown: 'Not checked yet' })[summary.keys],
);
const linkValue = computed(() => {
  switch (summary.link.status) {
    case 'link':
      return summary.link.dynamic ? 'A secure link' : 'A simple link';
    case 'empty':
      return 'Nothing on the tag';
    case 'other':
      return 'Something other than a link';
    default:
      return summary.loading ? 'Reading…' : 'Could not read it';
  }
});
const testValue = computed(() => {
  if (!summary.link.dynamic) return summary.loading && summary.link.status === 'unknown' ? 'Reading…' : 'No secure link on this tag';
  return ({ idle: 'Not tested yet', running: 'Testing…', valid: 'It works', invalid: 'It does not match your keys', unsure: 'Could not confirm' })[s.value.test];
});
/** The link without the one-time code of a secure link (the part that never changes). */
const linkAddress = computed(() => linkBase(summary.link.url ?? '', summary.link.dynamic));
const backupValue = computed(() => ({ none: 'Not confirmed', made: 'Backup saved', confirmed: 'You have a backup' })[s.value.backup]);
</script>

<template>
  <div class="space-y-4">
    <p class="max-w-2xl text-muted">
      Locking freezes the tag as it is now, so it is worth checking a few things first. You can fix anything here and come back, or tick
      “continue anyway” on each item you want to leave as it is.
    </p>

    <VaultUnlock v-if="!vaultUnlocked" boxed title="Unlock Your keys" reason="The secure link test and the backup below need them. Your keys are never shown." />

    <ul class="divide-y divide-line overflow-hidden rounded-xl border border-line">
      <!-- Keys -->
      <ChecklistItem
        v-model:skip="s.skip.keys"
        title="Your keys are protected"
        :status="st.keys"
        :value="keysValue"
        :skip-label="st.keys === 'fail' ? 'Lock anyway, with the factory keys' : 'Continue without checking'"
      >
        <p v-if="summary.keys === 'factory'">
          The tag still has its <Explain term="factory keys">factory keys</Explain>, which are public. Anyone could make fake secure links for
          this tag or take over its keys. You can still change the keys after locking, but it is safer to do it first.
        </p>
        <p v-else>
          Find out whether the tag still has the keys it came with. If it already has its own keys, the check counts as one
          <Explain term="wrong try">wrong try</Explain>.
        </p>
        <p v-if="summary.keysNote" class="mt-1 text-danger">{{ summary.keysNote }}</p>
        <template v-if="st.keys !== 'ok'" #actions>
          <button v-if="summary.keys !== 'factory'" type="button" class="btn btn-sm" :disabled="st.keys === 'busy' || !summary.present" @click="list.checkKeys()">
            <LoaderCircle v-if="st.keys === 'busy'" :size="13" class="spin" /><ShieldQuestion v-else :size="13" /> Check keys
          </button>
          <button type="button" class="btn btn-ghost btn-sm text-accent" @click="openTask('protect-keys')">
            Protect with new keys <ArrowRight :size="13" />
          </button>
        </template>
        <template #done>Only someone with the <Explain term="master key">master key</Explain> can take control of the tag.</template>
      </ChecklistItem>

      <!-- Link -->
      <ChecklistItem v-model:skip="s.skip.link" title="The tag has the right link" :status="st.link" :value="linkValue" skip-label="Lock it anyway, as it is">
        <p>After locking, what is on the tag can never be replaced. If it is empty or wrong now, it stays that way forever.</p>
        <p v-if="summary.link.status === 'other' && summary.link.text" class="mt-1">Now it holds the text “{{ summary.link.text }}”.</p>
        <p v-else-if="summary.link.status === 'unknown' && summary.linkNote" class="mt-1">{{ summary.linkNote }}</p>
        <template v-if="st.link !== 'ok' && st.link !== 'busy'" #actions>
          <button type="button" class="btn btn-ghost btn-sm text-accent" @click="openTask('write-link')">Write a simple link <ArrowRight :size="13" /></button>
          <button type="button" class="btn btn-ghost btn-sm text-accent" @click="openTask('secure-link')">Set up a secure link <ArrowRight :size="13" /></button>
        </template>
        <template #done>
          <span class="font-mono text-[12px] break-all text-fg">{{ linkAddress }}</span>
          <span v-if="summary.link.dynamic"> plus a code that changes at every tap</span>
          <span class="mt-0.5 block">Make sure this is the address you want for good.</span>
        </template>
      </ChecklistItem>

      <!-- Secure link test -->
      <ChecklistItem
        v-model:skip="s.skip.test"
        title="The secure link works"
        :status="st.test"
        :value="testValue"
        :skip-label="!summary.link.dynamic ? 'Lock it with a simple link' : st.test === 'fail' ? 'Lock anyway, even though the test failed' : 'Lock without testing'"
      >
        <template v-if="!summary.link.dynamic">
          <p>
            Without a <Explain term="secure link">secure link</Explain>, the link is the same at every tap, so anyone can copy it. Locking
            keeps it that way forever.
          </p>
        </template>
        <template v-else>
          <p v-if="s.testNote" class="mb-1" :class="s.test === 'invalid' ? 'text-danger' : 'text-fg'">{{ s.testNote }}</p>
          <p>
            If the secure link is set up wrongly, locking makes the mistake permanent. The test reads the tag like a phone, then checks the code
            in the link on this computer. Like any tap, it moves the <Explain term="tap counter">tap counter</Explain> on by one.
          </p>
        </template>
        <template v-if="st.test !== 'ok'" #actions>
          <button
            v-if="summary.link.dynamic"
            type="button"
            class="btn btn-sm"
            :class="s.test === 'idle' ? 'btn-primary' : ''"
            :disabled="s.test === 'running' || !summary.present"
            @click="list.runTest()"
          >
            <LoaderCircle v-if="s.test === 'running'" :size="13" class="spin" /><Play v-else :size="13" />
            {{ s.test === 'idle' ? 'Test the secure link' : 'Test again' }}
          </button>
          <button v-if="!summary.link.dynamic || s.test === 'invalid'" type="button" class="btn btn-ghost btn-sm text-accent" @click="openTask('secure-link')">
            Set up a secure link <ArrowRight :size="13" />
          </button>
        </template>
        <template #done>
          {{ s.testNote }}
          <span v-if="s.testUrl" class="mt-0.5 block font-mono text-[12px] break-all text-subtle">{{ s.testUrl }}</span>
        </template>
      </ChecklistItem>

      <!-- Backup -->
      <ChecklistItem v-model:skip="s.skip.backup" title="Your keys are backed up" :status="st.backup" :value="backupValue" skip-label="Continue without a backup">
        <p>
          Locking does not touch the keys, but if you lose them you can no longer check the secure link or change the keys. Keep a copy of
          <Explain term="vault">Your keys file</Explain> somewhere safe, away from this computer.
        </p>
        <p v-if="s.backupError" class="mt-1 text-danger">{{ s.backupError }}</p>
        <p v-if="!vaultUnlocked" class="mt-1">Unlock your keys above to make a backup copy here.</p>
        <template v-if="st.backup !== 'ok'" #actions>
          <button v-if="vaultUnlocked" type="button" class="btn btn-sm" :disabled="s.backupBusy" @click="list.backupNow()">
            <LoaderCircle v-if="s.backupBusy" :size="13" class="spin" /><DatabaseBackup v-else :size="13" /> Back up now…
          </button>
          <button type="button" class="btn btn-sm" @click="s.backup = 'confirmed'">I already have a recent backup</button>
        </template>
        <template #done>
          {{ s.backup === 'made' ? 'A copy of Your keys file was saved where you chose.' : 'You said you have a recent copy of Your keys file.' }}
        </template>
      </ChecklistItem>
    </ul>
  </div>
</template>
