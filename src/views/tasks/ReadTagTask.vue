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
  <TaskPage :title="task.title" subtitle="Everything on the tag, in plain words. Reading never changes what is on it.">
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
      :text="hasReaders ? 'A reader is plugged in. Connect to it to start.' : 'Plug an NFC reader into this computer, then press Refresh.'"
    >
      <button v-if="hasReaders" class="btn btn-primary" @click="connectReader(null)"><Plug :size="14" /> Connect</button>
      <button class="btn" @click="refreshReader"><RefreshCw :size="14" /> Refresh</button>
    </EmptyState>

    <EmptyState v-else-if="!summary.present" :icon="Nfc" title="Place a tag on the reader" text="The app reads it as soon as it is there." />

    <div v-else class="space-y-4">
      <!-- What a phone opens -->
      <section class="card" aria-labelledby="read-link-title">
        <div class="card-header">
          <h2 id="read-link-title" class="card-title text-[15px]"><Nfc :size="16" /> What a phone opens</h2>
          <span v-if="summary.link.status === 'link'" class="chip" :class="summary.link.dynamic ? 'chip-ok' : 'chip-neutral'">
            {{ summary.link.dynamic ? 'Changes at every tap' : 'The same at every tap' }}
          </span>
        </div>
        <div class="card-body space-y-3">
          <template v-if="summary.link.status === 'link' && summary.link.url">
            <BigLink :url="summary.link.url" />
            <p v-if="summary.link.dynamic" class="text-muted">
              This is a <Explain term="secure link">secure link</Explain>: the tag adds a new code each time it is read, so a copied link can be spotted.
              You see the version from the last read; every read, here or by a phone, moves the <Explain term="tap counter">tap counter</Explain> on by one.
            </p>
            <p v-else class="text-muted">Anyone who taps the tag, or copies the link, gets exactly this link.</p>
            <div v-if="summary.link.dynamic">
              <button class="btn btn-sm" @click="checkThisLink(summary.link.url)"><SearchCheck :size="13" /> Check this link</button>
            </div>
          </template>
          <template v-else-if="summary.link.status === 'empty'">
            <p class="text-[15px] font-semibold">Nothing yet</p>
            <p class="text-muted">The tag is empty, so a phone will not open anything when it taps it.</p>
            <button class="btn btn-sm" @click="openTask('write-link')">Write a simple link</button>
          </template>
          <template v-else-if="summary.link.status === 'other'">
            <p class="text-[15px] font-semibold">Not a link</p>
            <p class="text-muted">{{ summary.link.text ? `The tag holds this text: “${summary.link.text}”.` : 'The tag holds data that a phone will not open as a link.' }}</p>
          </template>
          <p v-else-if="summary.loading" class="flex items-center gap-2 text-muted"><LoaderCircle :size="14" class="spin" /> Reading the tag…</p>
          <p v-else class="text-muted">{{ summary.linkNote ?? 'The link could not be read. Keep the tag still on the reader and press Read again.' }}</p>
        </div>
      </section>

      <!-- About this tag -->
      <section class="card" aria-labelledby="read-tag-title">
        <div class="card-header">
          <h2 id="read-tag-title" class="card-title text-[15px]"><FileText :size="16" /> About this tag</h2>
        </div>
        <div class="divide-y divide-line">
          <!-- Who can rewrite it -->
          <SummaryRow label="Who can rewrite it" :tone="rewriteTone">
            <template #value>
              <template v-if="rewrite.kind === 'anyone'">Anyone can rewrite it</template>
              <template v-else-if="rewrite.kind === 'key'">Only someone with {{ keyName(rewrite.keyNo) }}</template>
              <template v-else-if="rewrite.kind === 'off' && rewrite.forever"><Explain term="lock forever">Nobody, ever: locked forever</Explain></template>
              <template v-else-if="rewrite.kind === 'off'">Nobody, for now</template>
              <template v-else-if="summary.loading">Reading…</template>
              <template v-else>Unknown</template>
            </template>
            <p v-if="rewrite.kind === 'anyone'">Any phone with an NFC app could replace what is on the tag.</p>
            <p v-else-if="rewrite.kind === 'key'">
              The tag accepts a new link only from someone who knows
              <Explain v-if="rewrite.keyNo === 0" term="master key">the master key</Explain>
              <template v-else>its key {{ rewrite.keyNo }}</template>.
            </p>
            <p v-else-if="rewrite.kind === 'off' && rewrite.forever">What is on the tag can never be changed again.</p>
            <p v-else-if="rewrite.kind === 'off'">Rewriting is switched off. Someone with the master key could switch it back on.</p>
            <p v-if="protection === 'anyone'" class="mt-1">Anyone can also change this protection.</p>
            <p v-else-if="typeof protection === 'number' && rewrite.kind !== 'off'" class="mt-1">
              Only {{ keyName(protection) }} can change this protection.
            </p>
          </SummaryRow>

          <!-- Keys -->
          <SummaryRow label="Keys" :tone="keysTone">
            <template #label><Explain term="keys">Keys</Explain></template>
            <template #value>
              <template v-if="summary.keys === 'factory'"><Explain term="factory keys">Factory keys</Explain></template>
              <template v-else-if="summary.keys === 'custom'">Your own keys</template>
              <template v-else-if="summary.keys === 'checking'">Checking…</template>
              <template v-else>Not checked yet</template>
            </template>
            <p v-if="summary.keys === 'factory'">The tag still has the keys it came with: anyone could take control of it.</p>
            <p v-else-if="summary.keys === 'custom'">Protected: only someone with the <Explain term="master key">master key</Explain> can change it.</p>
            <p v-else>Find out if the tag still has the keys it came with.</p>
            <p v-if="summary.keysNote" class="mt-1 text-danger">{{ summary.keysNote }}</p>
            <p v-if="summary.keys === 'unknown' || summary.keys === 'checking'" class="mt-1 text-xs text-subtle">
              The check tries the factory key once. If the tag has its own keys, each check counts as one failed attempt.
            </p>
            <template #action>
              <button class="btn btn-sm" :disabled="summary.keys === 'checking'" @click="checkKeys">
                {{ summary.keys === 'factory' || summary.keys === 'custom' ? 'Check again' : 'Check keys' }}
              </button>
            </template>
          </SummaryRow>

          <!-- Genuine chip -->
          <SummaryRow label="Genuine chip" :tone="genuineTone">
            <template #label><Explain term="genuine NXP chip">Genuine chip</Explain></template>
            <template #value>
              <template v-if="summary.checkingGenuine">Checking…</template>
              <template v-else-if="summary.genuine === 'yes'">Genuine NXP chip</template>
              <template v-else-if="summary.genuine === 'no'">The signature does not match</template>
              <template v-else>Not checked yet</template>
            </template>
            <p v-if="summary.genuine === 'yes'">The maker’s signature on the chip is valid.</p>
            <p v-else-if="summary.genuine === 'no'">This chip may be a copy. Do not trust it.</p>
            <p v-else-if="summary.genuineNote">{{ summary.genuineNote }}</p>
            <p v-else>Check the maker’s signature to make sure the chip is not a copy. Nothing on the tag changes.</p>
            <template #action>
              <button class="btn btn-sm" :disabled="summary.checkingGenuine" @click="checkGenuine">
                {{ summary.genuine === 'unknown' ? 'Check it is genuine' : 'Check again' }}
              </button>
            </template>
          </SummaryRow>

          <!-- Serial number -->
          <SummaryRow label="Serial number" :tone="summary.identified ? 'ok' : 'busy'">
            <template #label><Explain term="UID">Serial number</Explain></template>
            <template #value>
              <span v-if="summary.uid" class="inline-flex items-center gap-1">
                <span class="mono">{{ summary.uid }}</span>
                <CopyButton :value="summary.uid" label="Copy the serial number" />
              </span>
              <template v-else-if="summary.uidRandom">Hidden</template>
              <template v-else>Reading…</template>
            </template>
            <p v-if="summary.uidRandom && !summary.uid">
              This tag shows a <Explain term="random UID">different serial number at every tap</Explain>, to protect privacy.
            </p>
            <p v-else-if="summary.uid">Written at the factory; no other chip has the same one.</p>
          </SummaryRow>

          <!-- Chip -->
          <SummaryRow label="Chip" :tone="summary.identified ? 'ok' : 'busy'" :value="summary.productName ?? 'Reading…'">
            <p v-if="version">Made by NXP in week {{ version.productionWeek }} of {{ version.productionYear }}.</p>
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
