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
import ChecklistItem from './ChecklistItem.vue';
import VaultUnlock from '../../../components/VaultUnlock.vue';
import type { LockChecklist } from './checklist';

const props = defineProps<{ list: LockChecklist }>();

const { summary } = useTagSummary();
const s = computed(() => props.list.state);
const st = computed(() => props.list.status.value);
const vaultUnlocked = computed(() => !!app.vault?.unlocked);

const keysValue = computed(
  () => ({ custom: 'own', factory: 'factory', checking: 'checking…', unknown: 'unknown' })[summary.keys],
);
const linkValue = computed(() => {
  switch (summary.link.status) {
    case 'link':
      return summary.link.dynamic ? 'SDM URI' : 'static URI';
    case 'empty':
      return 'empty';
    case 'other':
      return 'not a URI';
    default:
      return summary.loading ? 'reading…' : 'unreadable';
  }
});
const testValue = computed(() => {
  if (!summary.link.dynamic) return summary.loading && summary.link.status === 'unknown' ? 'reading…' : 'no SDM';
  return ({ idle: 'not tested', running: 'testing…', valid: 'valid', invalid: 'key mismatch', unsure: 'unconfirmed' })[s.value.test];
});
/** The link without the one-time code of a secure link (the part that never changes). */
const linkAddress = computed(() => linkBase(summary.link.url ?? '', summary.link.dynamic));
const backupValue = computed(() => ({ none: 'not confirmed', made: 'saved', confirmed: 'confirmed' })[s.value.backup]);
</script>

<template>
  <div class="space-y-4">

    <VaultUnlock v-if="!vaultUnlocked" />

    <ul class="divide-y divide-line">
      <!-- Keys -->
      <ChecklistItem
        v-model:skip="s.skip.keys"
        title="Keys"
        :status="st.keys"
        :value="keysValue"
        :skip-label="st.keys === 'fail' ? 'Lock with factory keys' : 'Skip check'"
      >
        <p v-if="summary.keys === 'factory'">p= / c= can be forged</p>
        <p v-else>Check = one factory try</p>
        <p v-if="summary.keysNote" class="mt-1 text-danger">{{ summary.keysNote }}</p>
        <template v-if="st.keys !== 'ok'" #actions>
          <button v-if="summary.keys !== 'factory'" type="button" class="btn btn-sm" :disabled="st.keys === 'busy' || !summary.present" @click="list.checkKeys()">
            <LoaderCircle v-if="st.keys === 'busy'" :size="13" class="spin" /><ShieldQuestion v-else :size="13" /> Check
          </button>
          <button type="button" class="btn btn-sm" @click="openTask('protect-keys')">
            Replace all keys <ArrowRight :size="13" />
          </button>
        </template>

      </ChecklistItem>

      <!-- Link -->
      <ChecklistItem v-model:skip="s.skip.link" title="NDEF" :status="st.link" :value="linkValue" skip-label="Lock as it is">
        <p v-if="summary.link.status === 'other' && summary.link.text">Text: “{{ summary.link.text }}”</p>
        <p v-else-if="summary.link.status === 'unknown' && summary.linkNote">{{ summary.linkNote }}</p>
        <template v-if="st.link !== 'ok' && st.link !== 'busy'" #actions>
          <button type="button" class="btn btn-sm" @click="openTask('write-link')">Write URI <ArrowRight :size="13" /></button>
          <button type="button" class="btn btn-sm" @click="openTask('secure-link')">Set up SDM <ArrowRight :size="13" /></button>
        </template>
        <template #done>
          <span class="font-mono text-[12px] break-all text-fg">{{ linkAddress }}</span>
          <span v-if="summary.link.dynamic"> + p= c=</span>
        </template>
      </ChecklistItem>

      <!-- Secure link test -->
      <ChecklistItem
        v-model:skip="s.skip.test"
        title="SDM test"
        :status="st.test"
        :value="testValue"
        :skip-label="!summary.link.dynamic ? 'Lock a static URI' : st.test === 'fail' ? 'Lock despite failed test' : 'Skip test'"
      >
        <template v-if="summary.link.dynamic">
          <p v-if="s.testNote" class="mb-1" :class="s.test === 'invalid' ? 'text-danger' : 'text-fg'">{{ s.testNote }}</p>
          <p>Read without a key, verify here · read ctr +1</p>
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
            {{ s.test === 'idle' ? 'Test' : 'Test again' }}
          </button>
          <button v-if="!summary.link.dynamic || s.test === 'invalid'" type="button" class="btn btn-sm" @click="openTask('secure-link')">
            Set up SDM <ArrowRight :size="13" />
          </button>
        </template>
        <template #done>
          {{ s.testNote }}
          <span v-if="s.testUrl" class="mt-0.5 block font-mono text-[12px] break-all text-subtle">{{ s.testUrl }}</span>
        </template>
      </ChecklistItem>

      <!-- Backup -->
      <ChecklistItem v-model:skip="s.skip.backup" title="Backup" :status="st.backup" :value="backupValue" skip-label="Skip backup">
        <p v-if="s.backupError" class="mt-1 text-danger">{{ s.backupError }}</p>
        <p v-if="!vaultUnlocked" class="mt-1">Your keys locked</p>
        <template v-if="st.backup !== 'ok'" #actions>
          <button v-if="vaultUnlocked" type="button" class="btn btn-sm" :disabled="s.backupBusy" @click="list.backupNow()">
            <LoaderCircle v-if="s.backupBusy" :size="13" class="spin" /><DatabaseBackup v-else :size="13" /> Back up…
          </button>
          <button type="button" class="btn btn-sm" @click="s.backup = 'confirmed'">Recent backup exists</button>
        </template>
        <template #done>
          {{ s.backup === 'made' ? 'saved' : 'confirmed' }}
        </template>
      </ChecklistItem>
    </ul>
  </div>
</template>
