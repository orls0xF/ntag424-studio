<script setup lang="ts">
// Home: the tag on the reader in plain words, and the six guided tasks.
// Reading here never changes the tag; the keys and genuine checks run only on
// request (see src/state/summary.ts).
import { computed } from 'vue';
import { ArrowRight, CircleAlert, CircleCheck, LoaderCircle, Nfc, Plug, RefreshCw, Usb } from '@lucide/vue';
import { app, connectReader, refreshReader } from '../state/app';
import { useTagSummary } from '../state/summary';
import { TASKS, openTask, taskById, taskHint, type TaskId } from './tasks/tasks';
import EmptyState from '../components/EmptyState.vue';
import Explain from '../components/Explain.vue';
import PageHeader from '../components/PageHeader.vue';
import SummaryRow from '../components/SummaryRow.vue';

const { summary, refresh, checkKeys, checkGenuine } = useTagSummary();

const hasReaders = computed(() => !!app.reader?.readers.length);

/** A secure link only proves something when the tag has its own keys. */
const linkUnproven = computed(() => summary.link.status === 'link' && summary.link.dynamic && summary.keys !== 'custom');
const linkTone = computed(() => {
  if (summary.link.status === 'unknown') return summary.loading ? 'busy' : 'neutral';
  if (linkUnproven.value) return summary.keys === 'checking' ? 'busy' : 'warn';
  return summary.link.status === 'link' ? 'ok' : 'neutral';
});

/** One line that answers "is my tag safe?", and the task to do next. */
const verdict = computed<{ ok: boolean; text: string; next: TaskId | null } | null>(() => {
  if (!summary.identified) return null;
  const wp = summary.writeProtection;
  if (wp === 'locked') return { ok: true, text: 'Locked forever: nobody can change what is on this tag.', next: null };
  if (summary.keys === 'factory') {
    return { ok: false, text: 'Not protected yet: anyone could take control of this tag or rewrite it.', next: 'protect-keys' };
  }
  if (summary.keys === 'custom' && wp === 'open') {
    return { ok: false, text: 'Your keys are safe, but anyone can still rewrite the link.', next: 'secure-link' };
  }
  if (summary.keys === 'custom' && wp === 'key') return { ok: true, text: 'Protected: only someone with your master key can change this tag.', next: null };
  if (summary.keys === 'unknown' && wp === 'open') return { ok: false, text: 'Anyone can rewrite this tag. Check its keys below to see what to do next.', next: null };
  return null;
});
const protectionTone = computed(() => {
  switch (summary.writeProtection) {
    case 'open':
      return 'warn';
    case 'key':
    case 'locked':
      return 'ok';
    default:
      return summary.loading ? 'busy' : 'neutral';
  }
});
const keysTone = computed(() => ({ unknown: 'neutral', checking: 'busy', factory: 'warn', custom: 'ok' } as const)[summary.keys]);
const genuineTone = computed(() => (summary.checkingGenuine ? 'busy' : ({ unknown: 'neutral', yes: 'ok', no: 'danger' } as const)[summary.genuine]));

const hints = computed(() => Object.fromEntries(TASKS.map((t) => [t.id, taskHint(t.id, summary)])));
const HINT_CHIP = { warn: 'chip-warn', info: 'chip-neutral', ok: 'chip-ok' } as const;
</script>

<template>
  <div class="mx-auto max-w-5xl">
    <PageHeader title="Home" subtitle="See the state of your tag and choose what to do. Reading the tag never changes it." />

    <!-- Your tag -->
    <EmptyState
      v-if="!summary.readerConnected"
      :icon="Usb"
      title="Connect a reader"
      :text="hasReaders ? 'A reader is plugged in. Connect to it to start.' : 'Plug an NFC reader into this computer, then press Refresh.'"
    >
      <button v-if="hasReaders" class="btn btn-primary" @click="connectReader(null)"><Plug :size="14" /> Connect</button>
      <button class="btn" @click="refreshReader"><RefreshCw :size="14" /> Refresh</button>
    </EmptyState>

    <EmptyState
      v-else-if="!summary.present"
      :icon="Nfc"
      title="Place a tag on the reader"
      text="The app reads it on its own as soon as it is there. Reading never changes the tag."
    />

    <section v-else class="card" aria-labelledby="home-tag-title">
      <div class="card-header">
        <h2 id="home-tag-title" class="card-title text-[15px]"><Nfc :size="16" /> Your tag</h2>
        <button class="btn btn-sm" :disabled="summary.loading" @click="refresh">
          <LoaderCircle v-if="summary.loading" :size="13" class="spin" />
          <RefreshCw v-else :size="13" />
          Read again
        </button>
      </div>

      <div v-if="verdict" class="flex flex-wrap items-center gap-x-4 gap-y-2 border-b border-line px-4 py-3" :class="verdict.ok ? 'bg-ok-soft' : 'bg-warn-soft'">
        <component :is="verdict.ok ? CircleCheck : CircleAlert" :size="18" class="shrink-0" :class="verdict.ok ? 'text-ok' : 'text-warn'" />
        <p class="min-w-0 flex-1 font-medium">{{ verdict.text }}</p>
        <button v-if="verdict.next" type="button" class="btn btn-sm btn-primary" @click="openTask(verdict.next)">
          Next step: {{ taskById(verdict.next).title }} <ArrowRight :size="13" />
        </button>
      </div>

      <div class="divide-y divide-line">
        <!-- Tag -->
        <SummaryRow label="Tag" :tone="summary.identified ? 'ok' : 'busy'" :value="summary.productName ?? 'Reading the tag…'">
          <template v-if="summary.identified">
            <template v-if="summary.uid">
              <Explain term="UID">Serial number</Explain> <span class="mono text-fg">{{ summary.uid }}</span>
            </template>
            <template v-else-if="summary.uidRandom">
              Its <Explain term="random UID">serial number changes at every tap</Explain>.
            </template>
          </template>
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
          <p v-if="summary.keys === 'factory'">Anyone could take control of this tag.</p>
          <p v-else-if="summary.keys === 'custom'">Protected: only someone with the <Explain term="master key">master key</Explain> can change it.</p>
          <p v-else>Find out if the tag still has the keys it came with.</p>
          <p v-if="summary.keysNote" class="mt-1 text-danger">{{ summary.keysNote }}</p>
          <p v-if="summary.keys === 'unknown' || summary.keys === 'checking'" class="mt-1 text-xs text-subtle">
            The check tries the factory key once. If the tag has its own keys, each check counts as one <Explain term="wrong try">wrong try</Explain>.
          </p>
          <template #action>
            <button class="btn btn-sm" :disabled="summary.keys === 'checking'" @click="checkKeys">
              {{ summary.keys === 'factory' || summary.keys === 'custom' ? 'Check again' : 'Check keys' }}
            </button>
          </template>
        </SummaryRow>

        <!-- Link -->
        <SummaryRow label="Link" :tone="linkTone">
          <template #value>
            <span v-if="summary.link.status === 'link'" class="font-mono text-[12.5px] break-all">{{ summary.link.url }}</span>
            <template v-else-if="summary.link.status === 'empty'">No link</template>
            <template v-else-if="summary.link.status === 'other'">Something other than a link</template>
            <template v-else-if="summary.loading">Reading…</template>
            <template v-else>Could not read</template>
          </template>
          <template v-if="summary.link.status === 'link'">
            <p v-if="summary.link.dynamic">
              It changes at every tap: this is a <Explain term="secure link">secure link</Explain>. You see the version from the last read.
            </p>
            <p v-else>The same link at every tap. Anyone can copy it.</p>
            <p v-if="linkUnproven && summary.keys === 'factory'" class="mt-1 text-warn">The tag still has its factory keys, so anyone could make fake links that pass the check.</p>
            <p v-else-if="linkUnproven" class="mt-1">It is only safe if the tag has its own keys: check the keys above.</p>
          </template>
          <p v-else-if="summary.link.status === 'empty'">The tag is empty: a phone will not open anything.</p>
          <p v-else-if="summary.link.status === 'other'">{{ summary.link.text ? `Text: “${summary.link.text}”` : 'The tag holds data a phone will not open as a link.' }}</p>
          <p v-else-if="summary.linkNote">{{ summary.linkNote }}</p>
        </SummaryRow>

        <!-- Rewrite protection -->
        <SummaryRow label="Rewrite protection" :tone="protectionTone">
          <template #value>
            <template v-if="summary.writeProtection === 'open'">Anyone can rewrite it</template>
            <template v-else-if="summary.writeProtection === 'key'">Needs a key</template>
            <template v-else-if="summary.writeProtection === 'locked'"><Explain term="lock forever">Locked forever</Explain></template>
            <template v-else-if="summary.loading">Reading…</template>
            <template v-else>Unknown</template>
          </template>
          <p v-if="summary.writeProtection === 'open'">
            Any phone with an NFC app could replace what is on the tag. “Set up a secure link” makes rewriting need your master key.
          </p>
          <p v-else-if="summary.writeProtection === 'key'">Only someone with the right key can change what is on the tag.</p>
          <p v-else-if="summary.writeProtection === 'locked'">Nobody can change what is on the tag, ever again.</p>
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
      </div>
    </section>

    <!-- Tasks -->
    <section class="mt-8" aria-labelledby="home-tasks-title">
      <h2 id="home-tasks-title" class="mb-3 text-[15px] font-semibold">What do you want to do?</h2>
      <div class="grid grid-cols-2 gap-3 xl:grid-cols-3">
        <button
          v-for="t in TASKS"
          :key="t.id"
          type="button"
          class="group flex cursor-pointer flex-col items-start gap-3 rounded-xl border border-line bg-surface p-4 text-left transition-colors hover:border-accent/60 hover:bg-surface-2"
          @click="openTask(t.id)"
        >
          <div class="flex w-full items-start justify-between gap-2">
            <span class="flex size-10 items-center justify-center rounded-xl bg-accent-soft text-accent">
              <component :is="t.icon" :size="20" />
            </span>
            <span v-if="hints[t.id]" class="chip" :class="HINT_CHIP[hints[t.id]!.tone]">{{ hints[t.id]!.text }}</span>
          </div>
          <div>
            <p class="text-[14px] font-semibold group-hover:text-accent">{{ t.title }}</p>
            <p class="mt-0.5 text-muted">{{ t.description }}</p>
          </div>
        </button>
      </div>
    </section>
  </div>
</template>
