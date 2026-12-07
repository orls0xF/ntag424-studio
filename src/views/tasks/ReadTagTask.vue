<script setup lang="ts">
// Guided task "Read the tag": what is on the tag, in plain words. Read-only:
// it shows the shared tag summary (src/state/summary.ts), runs the keys and
// genuine checks only on request, and keeps the raw values behind
// "Show technical details".
import { computed, onMounted, ref, watch } from 'vue';
import { FileText, LoaderCircle, Nfc, Plug, RefreshCw, SearchCheck, Usb } from '@lucide/vue';
import * as api from '../../lib/api';
import { sdmRanges } from '../../lib/fileSettings';
import { byteHex } from '../../lib/hex';
import { plainError } from '../../lib/plainErrors';
import { app, call, connectReader, refreshReader } from '../../state/app';
import { useTagSummary } from '../../state/summary';
import CopyButton from '../../components/CopyButton.vue';
import EmptyState from '../../components/EmptyState.vue';
import Explain from '../../components/Explain.vue';
import FileSettingsGrid from '../../components/FileSettingsGrid.vue';
import HexViewer from '../../components/HexViewer.vue';
import SummaryRow from '../../components/SummaryRow.vue';
import TaskPage from '../../components/TaskPage.vue';
import BigLink from './read-write-check/BigLink.vue';
import Disclosure from './read-write-check/Disclosure.vue';
import { keyName, protectionAccess, rewriteAccess } from './read-write-check/access';
import { checkThisLink } from './read-write-check/handoff';
import { openTask, taskById } from './tasks';

const task = taskById('read');
const { summary, refresh, checkKeys, checkGenuine } = useTagSummary();

const hasReaders = computed(() => !!app.reader?.readers.length);
const version = computed(() => (summary.identified ? (app.tag?.version ?? null) : null));

// The summary reads the tag on its own when it appears; read it here only if nothing was read yet.
onMounted(() => {
  if (summary.identified && !summary.loading && !summary.ndef && !summary.fileSettings) void refresh();
});

// ---- rewrite protection
const rewrite = computed(() => rewriteAccess(summary.fileSettings));
const protection = computed(() => protectionAccess(summary.fileSettings));
const rewriteTone = computed(() => {
  switch (rewrite.value.kind) {
    case 'anyone':
      return 'warn';
    case 'key':
    case 'off':
      return 'ok';
    default:
      return summary.loading ? 'busy' : 'neutral';
  }
});

const keysTone = computed(() => ({ unknown: 'neutral', checking: 'busy', factory: 'warn', custom: 'ok' } as const)[summary.keys]);
const genuineTone = computed(() => (summary.checkingGenuine ? 'busy' : ({ unknown: 'neutral', yes: 'ok', no: 'danger' } as const)[summary.genuine]));

// ---- technical details
const detailsOpen = ref(false);
const counter = ref<number | null>(null);
const counterNote = ref<string | null>(null);
const counterLoading = ref(false);

/** Reads the tap counter (read-only; it does not move the counter on). */
async function loadCounter() {
  counter.value = null;
  counterNote.value = null;
  if (!summary.fileSettings?.sdmEnabled || !summary.present) return;
  counterLoading.value = true;
  try {
    counter.value = await call(() => api.fileGetCounters(2));
  } catch (e) {
    counterNote.value = plainError(e);
  } finally {
    counterLoading.value = false;
  }
}
watch([detailsOpen, () => summary.ndef], ([open]) => {
  if (open) void loadCounter();
});

const ranges = computed(() => sdmRanges(summary.fileSettings?.sdm ?? null));
const versionText = (major: number, minor: number) => `${byteHex(major)}h.${byteHex(minor)}h`;
</script>

<template>
  <TaskPage :title="task.title" subtitle="Read-only">
    <template v-if="summary.present" #actions>
      <button class="btn" :disabled="summary.loading" @click="refresh">
        <LoaderCircle v-if="summary.loading" :size="14" class="spin" />
        <RefreshCw v-else :size="14" />
        Read again
      </button>
    </template>

    <EmptyState
      v-if="!summary.readerConnected"
      :icon="Usb"
      title="Connect a reader"
      :text="hasReaders ? 'Reader found, not connected.' : 'No reader found.'"
    >
      <button v-if="hasReaders" class="btn btn-primary" @click="connectReader(null)"><Plug :size="14" /> Connect</button>
      <button class="btn" @click="refreshReader"><RefreshCw :size="14" /> Refresh</button>
    </EmptyState>

    <EmptyState v-else-if="!summary.present" :icon="Nfc" title="Place a tag on the reader" />

    <div v-else class="space-y-4">
      <!-- What a phone opens -->
      <section class="card" aria-labelledby="read-link-title">
        <div class="card-header">
          <h2 id="read-link-title" class="card-title text-[15px]"><Nfc :size="16" /> Link</h2>
          <span v-if="summary.link.status === 'link'" class="chip" :class="summary.link.dynamic ? 'chip-ok' : 'chip-neutral'">
            {{ summary.link.dynamic ? 'Secure (SUN)' : 'Static' }}
          </span>
        </div>
        <div class="card-body space-y-3">
          <template v-if="summary.link.status === 'link' && summary.link.url">
            <BigLink :url="summary.link.url" />
            <p v-if="summary.link.dynamic" class="text-muted">From the last read. Each read adds 1 to the <Explain term="tap counter">tap counter</Explain>.</p>
            <div v-if="summary.link.dynamic">
              <button class="btn btn-sm" @click="checkThisLink(summary.link.url)"><SearchCheck :size="13" /> Check this link</button>
            </div>
          </template>
          <template v-else-if="summary.link.status === 'empty'">
            <p class="text-[15px] font-semibold">Empty</p>
            <button class="btn btn-sm" @click="openTask('write-link')">Write a simple link</button>
          </template>
          <template v-else-if="summary.link.status === 'other'">
            <p class="text-[15px] font-semibold">Not a link</p>
            <p class="text-muted">{{ summary.link.text ? `Text: “${summary.link.text}”` : 'Unknown NDEF data' }}</p>
          </template>
          <p v-else-if="summary.loading" class="flex items-center gap-2 text-muted"><LoaderCircle :size="14" class="spin" /> Reading…</p>
          <p v-else class="text-muted">{{ summary.linkNote ?? 'Link unreadable. Read again.' }}</p>
        </div>
      </section>

      <!-- About this tag -->
      <section class="card" aria-labelledby="read-tag-title">
        <div class="card-header">
          <h2 id="read-tag-title" class="card-title text-[15px]"><FileText :size="16" /> Tag</h2>
        </div>
        <div class="divide-y divide-line">
          <!-- Who can rewrite it -->
          <SummaryRow label="Link write" :tone="rewriteTone">
            <template #value>
              <template v-if="rewrite.kind === 'anyone'">Anyone</template>
              <template v-else-if="rewrite.kind === 'key'">{{ keyName(rewrite.keyNo) }}</template>
              <template v-else-if="rewrite.kind === 'off' && rewrite.forever">Never (locked forever)</template>
              <template v-else-if="rewrite.kind === 'off'">Never (rules changeable)</template>
              <template v-else-if="summary.loading">Reading…</template>
              <template v-else>Unknown</template>
            </template>
            <p v-if="protection === 'anyone'">Rules: changeable by anyone</p>
            <p v-else-if="typeof protection === 'number' && rewrite.kind !== 'off'">Rules: {{ keyName(protection) }}</p>
          </SummaryRow>

          <!-- Keys -->
          <SummaryRow label="Keys" :tone="keysTone">
            <template #value>
              <template v-if="summary.keys === 'factory'"><Explain term="factory keys">Factory</Explain></template>
              <template v-else-if="summary.keys === 'custom'">Own keys</template>
              <template v-else-if="summary.keys === 'checking'">Checking…</template>
              <template v-else>Unknown</template>
            </template>
            <p v-if="summary.keysNote" class="text-danger">{{ summary.keysNote }}</p>
            <p v-if="summary.keys === 'unknown' || summary.keys === 'checking'" class="text-xs text-subtle">Tries the factory key once.</p>
            <template #action>
              <button class="btn btn-sm" :disabled="summary.keys === 'checking'" @click="checkKeys">
                {{ summary.keys === 'factory' || summary.keys === 'custom' ? 'Check again' : 'Check keys' }}
              </button>
            </template>
          </SummaryRow>

          <!-- Genuine chip -->
          <SummaryRow label="Originality" :tone="genuineTone">
            <template #value>
              <template v-if="summary.checkingGenuine">Checking…</template>
              <template v-else-if="summary.genuine === 'yes'">Genuine NXP</template>
              <template v-else-if="summary.genuine === 'no'">Signature invalid</template>
              <template v-else>Not checked</template>
            </template>
            <p v-if="summary.genuine !== 'yes' && summary.genuineNote">{{ summary.genuineNote }}</p>
            <template #action>
              <button class="btn btn-sm" :disabled="summary.checkingGenuine" @click="checkGenuine">
                {{ summary.genuine === 'unknown' ? 'Check NXP signature' : 'Check again' }}
              </button>
            </template>
          </SummaryRow>

          <!-- Serial number -->
          <SummaryRow label="UID" :tone="summary.identified ? 'ok' : 'busy'">
            <template #value>
              <span v-if="summary.uid" class="inline-flex items-center gap-1">
                <span class="mono">{{ summary.uid }}</span>
                <CopyButton :value="summary.uid" label="Copy UID" />
              </span>
              <template v-else-if="summary.uidRandom">Hidden</template>
              <template v-else>Reading…</template>
            </template>
            <p v-if="summary.uidRandom && !summary.uid"><Explain term="random UID">Random ID</Explain></p>
          </SummaryRow>

          <!-- Chip -->
          <SummaryRow label="Chip" :tone="summary.identified ? 'ok' : 'busy'" :value="summary.productName ?? 'Reading…'">
            <p v-if="version">Week {{ version.productionWeek }}, {{ version.productionYear }}</p>
          </SummaryRow>
        </div>
      </section>

      <!-- Technical details -->
      <Disclosure v-model:open="detailsOpen">
        <div class="space-y-4">
          <section class="card">
            <div class="card-header"><h3 class="card-title">Link file (file 02) settings</h3></div>
            <div class="card-body">
              <FileSettingsGrid v-if="summary.fileSettings" :settings="summary.fileSettings" />
              <p v-else class="text-muted">Not read.</p>
              <p v-if="summary.fileSettings?.sdmEnabled" class="mt-3 text-muted">
                SDM read counter:
                <LoaderCircle v-if="counterLoading" :size="12" class="spin inline" />
                <span v-else-if="counter !== null" class="mono font-semibold text-fg">{{ counter }}</span>
                <span v-else>{{ counterNote ?? '—' }}</span>
              </p>
            </div>
          </section>

          <section class="card">
            <div class="card-header">
              <h3 class="card-title">NDEF file content (NLEN + message)</h3>
              <CopyButton v-if="summary.ndef" :value="summary.ndef.fileHex" label="Copy hex" />
            </div>
            <div class="card-body space-y-3">
              <template v-if="summary.ndef">
                <HexViewer :hex="summary.ndef.fileHex" :ranges="ranges" max-height="16rem" />
                <table v-if="summary.ndef.records.length" class="tbl">
                  <thead>
                    <tr><th>TNF</th><th>Type</th><th>Payload</th></tr>
                  </thead>
                  <tbody>
                    <tr v-for="(r, i) in summary.ndef.records" :key="i">
                      <td class="mono">{{ r.tnf }}</td>
                      <td class="mono">{{ r.typeHex }}</td>
                      <td class="hex break-all">{{ r.payloadHex }}</td>
                    </tr>
                  </tbody>
                </table>
              </template>
              <p v-else class="text-muted">Not read.</p>
            </div>
          </section>

          <section v-if="app.tag && version" class="card">
            <div class="card-header"><h3 class="card-title">Tag identity</h3></div>
            <div class="card-body">
              <dl class="dl">
                <dt>Anticollision UID</dt>
                <dd class="mono">{{ app.tag.anticollisionUid }}</dd>
                <dt>ATS</dt>
                <dd class="mono">{{ app.tag.ats ?? '—' }}</dd>
                <dt>Hardware version</dt>
                <dd class="mono">{{ versionText(version.hwMajor, version.hwMinor) }}</dd>
                <dt>Software version</dt>
                <dd class="mono">{{ versionText(version.swMajor, version.swMinor) }}</dd>
                <dt>Batch</dt>
                <dd class="mono">{{ version.batchNo }}</dd>
                <dt>GetVersion</dt>
                <dd class="hex break-all">{{ version.raw }}</dd>
              </dl>
            </div>
          </section>
        </div>
      </Disclosure>
    </div>
  </TaskPage>
</template>
