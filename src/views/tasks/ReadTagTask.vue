<script setup lang="ts">
// "Tag summary": what is on the tag, as names and values. Read-only: it shows
// the shared tag summary (src/state/summary.ts) and runs the key and
// originality checks only on request (buttons in the footer). "Raw" shows the
// File 02 settings, the NDEF bytes and the GetVersion fields.
import { computed, onMounted, ref, watch } from 'vue';
import { BadgeCheck, Link, LoaderCircle, Nfc, Plug, RefreshCw, SearchCheck, TriangleAlert, Usb } from '@lucide/vue';
import { accessColor, accessInk } from '../../chip/keys';
import * as api from '../../lib/api';
import { FREE, sdmRanges } from '../../lib/fileSettings';
import { byteHex, spacedHex } from '../../lib/hex';
import { splitLink } from '../../chip/content';
import { plainError } from '../../lib/plainErrors';
import { app, call, connectReader, refreshReader } from '../../state/app';
import { useTagSummary } from '../../state/summary';
import SealIcon from '../../chip/SealIcon.vue';
import KeyMark from '../../chip/KeyMark.vue';
import EmptyState from '../../components/EmptyState.vue';
import Explain from '../../components/Explain.vue';
import FileSettingsGrid from '../../components/FileSettingsGrid.vue';
import HexViewer from '../../components/HexViewer.vue';
import TaskPage from '../../components/TaskPage.vue';
import BigLink from './read-write-check/BigLink.vue';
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
const keysBadge = computed(() => ({ unknown: '', checking: '', factory: '', custom: 'vbadge-ok' } as const)[summary.keys]);
/** Badge colours of an access condition (key colour, Anyone green, Never red). */
const condStyle = (c: number) => ({ '--bc': accessColor(c), '--bi': accessInk(c) });
const keysText = computed(() => ({ unknown: 'unknown', checking: 'checking…', factory: 'factory', custom: 'own' } as const)[summary.keys]);
/** With Random ID the signature covers the real UID: it can be checked only with a key unlocked. */
const sigNeedsKey = computed(() => summary.uidRandom && !app.session);
const genuineBadge = computed(() => ({ unknown: '', yes: 'vbadge-ok', no: 'vbadge-danger' } as const)[summary.genuine]);
const genuineText = computed(() => (summary.checkingGenuine ? 'checking…' : ({ unknown: 'not checked', yes: 'valid · NXP', no: 'invalid' } as const)[summary.genuine]));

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
  <TaskPage :title="task.title">
    <EmptyState
      v-if="!summary.readerConnected"
      :icon="Usb"
      title="No reader"
      :text="hasReaders ? 'Found, not connected' : undefined"
    >
      <button v-if="hasReaders" class="btn btn-primary" @click="connectReader(null)"><Plug :size="14" /> Connect</button>
      <button class="btn" @click="refreshReader"><RefreshCw :size="14" /> Refresh</button>
    </EmptyState>

    <EmptyState v-else-if="!summary.present" :icon="Nfc" title="No tag" />

    <div v-else>
      <div class="space-y-5 pb-4">
        <!-- NDEF -->
        <section>
          <p class="info-title">File 02 · <Explain term="NDEF">NDEF</Explain></p>
          <template v-if="summary.link.status === 'link' && summary.link.url">
            <BigLink :url="summary.link.url" :parts="summary.link.dynamic ? splitLink(summary.link.url, summary.fileSettings) : null" />
            <p class="mt-1 flex items-center gap-2 text-[12px] text-muted">
              <span class="vbadge">{{ summary.link.dynamic ? 'SDM' : 'static' }}</span>
              <template v-if="summary.link.dynamic">last read · read ctr +1 per read</template>
            </p>
          </template>
          <p v-else-if="summary.link.status === 'empty'" class="text-[15px] font-semibold">Empty</p>
          <p v-else-if="summary.link.status === 'other'">
            <span class="font-semibold">Not a URI</span>
            <span class="text-muted"> · {{ summary.link.text ? `Text: “${summary.link.text}”` : 'unknown record' }}</span>
          </p>
          <p v-else-if="summary.loading" class="flex items-center gap-2 text-muted"><LoaderCircle :size="14" class="spin" /> Reading…</p>
          <p v-else class="text-muted">{{ summary.linkNote ?? 'Unreadable' }}</p>
        </section>

        <!-- Tag -->
        <section>
          <p class="info-title">Tag</p>
          <dl class="info-dl">
            <dt>W (NDEF)</dt>
            <dd>
              <span v-if="rewrite.kind === 'anyone'" class="vbadge" :style="condStyle(FREE)"><TriangleAlert :size="11" class="text-warn" /> Anyone</span>
              <span v-else-if="rewrite.kind === 'key'" class="vbadge" :style="condStyle(rewrite.keyNo)">{{ keyName(rewrite.keyNo) }}</span>
              <template v-else-if="rewrite.kind === 'off'"
                ><span class="vbadge vbadge-danger"><SealIcon :size="11" /> Never</span><span v-if="rewrite.forever" class="text-muted">locked forever</span></template
              >
              <template v-else-if="summary.loading">…</template>
              <template v-else>unknown</template>
            </dd>
            <template v-if="protection === 'anyone' || (typeof protection === 'number' && rewrite.kind !== 'off')">
              <dt>C (NDEF)</dt>
              <dd>
                <span v-if="protection === 'anyone'" class="vbadge" :style="condStyle(FREE)"><TriangleAlert :size="11" class="text-warn" /> Anyone</span>
                <span v-else-if="typeof protection === 'number'" class="vbadge" :style="condStyle(protection)">{{ keyName(protection) }}</span>
              </dd>
            </template>
            <dt>Key 0</dt>
            <dd>
              <span class="vbadge" :class="keysBadge"><TriangleAlert v-if="summary.keys === 'factory'" :size="11" class="text-warn" />{{ keysText }}</span>
              <span v-if="summary.keysNote" class="text-danger">{{ summary.keysNote }}</span>
            </dd>
            <dt><Explain term="originality">Originality</Explain></dt>
            <dd>
              <span class="vbadge" :class="genuineBadge">{{ genuineText }}</span>
              <span v-if="summary.genuine !== 'yes' && summary.genuineNote" class="text-muted">{{ summary.genuineNote }}</span>
            </dd>
            <dt>UID</dt>
            <dd>
              <span v-if="summary.uid" class="mono">{{ spacedHex(summary.uid) }}</span>
              <template v-else-if="summary.uidRandom">hidden</template>
              <template v-else>…</template>
              <span v-if="summary.uidRandom" class="vbadge vbadge-warn"><Explain term="random UID">Random ID</Explain></span>
            </dd>
            <dt>Product</dt>
            <dd>{{ summary.productName ?? '…' }}<template v-if="version"> · week {{ version.productionWeek }}, {{ version.productionYear }}</template></dd>
          </dl>
        </section>

        <!-- Raw -->
        <template v-if="detailsOpen">
          <section>
            <p class="info-title">File 02 settings</p>
            <FileSettingsGrid v-if="summary.fileSettings" :settings="summary.fileSettings" />
            <p v-else class="text-muted">Not read</p>
            <p v-if="summary.fileSettings?.sdmEnabled" class="mt-2 text-muted">
              SDM read ctr:
              <LoaderCircle v-if="counterLoading" :size="12" class="spin inline" />
              <span v-else-if="counter !== null" class="mono font-semibold text-fg">{{ counter }}</span>
              <span v-else>{{ counterNote ?? '—' }}</span>
            </p>
          </section>

          <section>
            <p class="info-title">NDEF file (NLEN + message)</p>
            <template v-if="summary.ndef">
              <HexViewer :hex="summary.ndef.fileHex" :ranges="ranges" max-height="16rem" />
              <table v-if="summary.ndef.records.length" class="tbl mt-2">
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
            <p v-else class="text-muted">Not read</p>
          </section>

          <section v-if="app.tag && version">
            <p class="info-title">GetVersion</p>
            <dl class="info-dl">
              <dt>Anticollision UID</dt>
              <dd class="mono">{{ app.tag.anticollisionUid }}</dd>
              <dt>ATS</dt>
              <dd class="mono">{{ app.tag.ats ?? '—' }}</dd>
              <dt>HW</dt>
              <dd class="mono">{{ versionText(version.hwMajor, version.hwMinor) }}</dd>
              <dt>SW</dt>
              <dd class="mono">{{ versionText(version.swMajor, version.swMinor) }}</dd>
              <dt>Batch</dt>
              <dd class="mono">{{ version.batchNo }}</dd>
              <dt>Raw</dt>
              <dd class="hex break-all">{{ version.raw }}</dd>
            </dl>
          </section>
        </template>
      </div>

      <!-- Actions -->
      <footer class="sticky -bottom-6 z-[1] -mx-6 -mb-6 flex flex-wrap items-center gap-2 rounded-b-2xl border-t border-line-strong bg-surface-2 px-6 py-3">
        <button class="btn" :disabled="summary.loading" @click="refresh">
          <LoaderCircle v-if="summary.loading" :size="14" class="spin" /><RefreshCw v-else :size="14" /> Read again
        </button>
        <button v-if="summary.keys === 'unknown' || summary.keys === 'checking'" class="btn" :disabled="summary.keys === 'checking'" title="One factory try for Key 0" @click="checkKeys"><KeyMark :key-no="0" :length="28" /> Check Key 0</button>
        <button class="btn" :disabled="summary.checkingGenuine || sigNeedsKey" :title="sigNeedsKey ? 'Random ID: needs an unlocked key' : undefined" @click="checkGenuine"><BadgeCheck :size="14" /> Check signature</button>
        <button v-if="summary.link.dynamic && summary.link.url" class="btn" @click="checkThisLink(summary.link.url)"><SearchCheck :size="14" /> Check link</button>
        <button v-if="summary.link.status === 'empty'" class="btn" @click="openTask('write-link')"><Link :size="14" /> Write URI</button>
        <div class="flex-1" />
        <div class="seg" role="group" aria-label="Show">
          <button type="button" :aria-pressed="!detailsOpen" @click="detailsOpen = false">Summary</button>
          <button type="button" :aria-pressed="detailsOpen" @click="detailsOpen = true">Raw</button>
        </div>
      </footer>
    </div>
  </TaskPage>
</template>
