<script setup lang="ts">
// The secure link of file 2, explained: the codes the tag writes into the link
// at every tap (p= hidden tag ID and count, c= signature) and the key that
// makes each one, the tap counter, and "Test it now": the link is read like a
// phone reads it (the tap counter moves on by one) and checked on this
// computer with the same logic as the "Check a link" task (checkLink).
//
// Props: none (file 2 only)
import { computed, ref, watch } from 'vue';
import { ArrowRight, CircleCheck, CircleHelp, CircleX, FlaskConical, History, LoaderCircle, SearchCheck } from '@lucide/vue';
import { FREE, NEVER } from '../../lib/fileSettings';
import { plainError } from '../../lib/plainErrors';
import { app, tagUid } from '../../state/app';
import VaultUnlock from '../../components/VaultUnlock.vue';
import Explain from '../../components/Explain.vue';
import { checkLink, type CheckOutcome } from '../../views/tasks/read-write-check/checkLink';
import { checkThisLink } from '../../views/tasks/read-write-check/handoff';
import { savedSlots, type KeyChoice } from '../../views/tasks/read-write-check/keyChoice';
import { CODE_NAMES } from '../content';
import { activeKey, fileViews, holdTag, keyStates, lockAgain, present, reread, select, summary } from '../chipState';
import { accessColor, accessInk, isKeyNo, keyColor, keyInk, keyShort, type KeyNo } from '../keys';

const view = computed(() => fileViews.value[2]);
const sdm = computed(() => (view.value.settings?.sdmEnabled ? view.value.settings.sdm : null));

interface Code {
  kind: 'picc' | 'mac' | 'uid' | 'ctr';
  param: string;
  key: KeyNo | null;
}
const codes = computed<Code[]>(() => {
  const s = sdm.value;
  if (!s) return [];
  const parts = view.value.content?.parts ?? [];
  const nameOf = (kind: Code['kind'], fallback: string) => {
    const p = parts.find((x) => x.kind === 'code' && x.code === kind);
    return p && p.kind === 'code' ? p.name : fallback;
  };
  const out: Code[] = [];
  if (isKeyNo(s.metaRead)) out.push({ kind: 'picc', param: nameOf('picc', 'p'), key: s.metaRead });
  else if (s.metaRead === FREE) {
    if (s.uidMirror) out.push({ kind: 'uid', param: nameOf('uid', 'uid'), key: null });
    if (s.readCtrMirror) out.push({ kind: 'ctr', param: nameOf('ctr', 'ctr'), key: null });
  }
  if (isKeyNo(s.fileRead)) out.push({ kind: 'mac', param: nameOf('mac', 'c'), key: s.fileRead });
  return out;
});

const counterCond = computed(() => sdm.value?.ctrRet ?? NEVER);

// ---- Test it now
const sigKey = computed<KeyNo | null>(() => (sdm.value && isKeyNo(sdm.value.fileRead) ? sdm.value.fileRead : null));
const metaKey = computed<KeyNo | null>(() => (sdm.value && isKeyNo(sdm.value.metaRead) ? sdm.value.metaRead : null));
const entry = computed(() => (tagUid.value ? (app.vaultEntries.find((e) => e.uid === tagUid.value) ?? null) : null));
const savedHere = computed(() => {
  const e = entry.value;
  if (!e || sigKey.value === null) return false;
  const slots = savedSlots(e);
  return slots.includes(sigKey.value) && (metaKey.value === null || slots.includes(metaKey.value));
});

const busy = ref(false);
const error = ref<string | null>(null);
const outcome = ref<CheckOutcome | null>(null);
const tested = ref<string | null>(null);

type Source = 'factory' | 'vault';
function defaultSource(): Source {
  if (app.vault?.unlocked && savedHere.value) return 'vault';
  const ks = [sigKey.value, metaKey.value].filter((k): k is KeyNo => k !== null);
  return ks.some((k) => keyStates.value[k] === 'custom') ? 'vault' : 'factory';
}
const source = ref<Source>(defaultSource());
watch([savedHere, () => app.vault?.unlocked], () => {
  if (!busy.value && !outcome.value) source.value = defaultSource();
});

const choice = computed<KeyChoice | null>(() => {
  if (source.value === 'factory') return { source: 'factory' };
  if (!app.vault?.unlocked) return null;
  return { source: 'vault', uid: entry.value?.uid ?? null };
});

const phonesCanRead = computed(() => {
  const a = view.value.settings?.access;
  return !!a && (a.read === FREE || a.readWrite === FREE);
});
const blocked = computed<string | null>(() => {
  if (!present.value) return 'Place the tag on the reader.';
  if (!phonesCanRead.value) return 'Phones cannot read this link without a key, so there is no tap to test.';
  if (sigKey.value === null) return 'This secure link has no signature (c=), so there is nothing to check.';
  if (!choice.value) return 'Unlock your keys file first.';
  return null;
});

async function testNow() {
  if (blocked.value || busy.value || !choice.value) return;
  busy.value = true;
  error.value = null;
  outcome.value = null;
  const keys = choice.value;
  try {
    // The tag writes fresh codes only for a read without a key, like a phone's.
    await holdTag(async () => {
      if (activeKey.value !== null) await lockAgain();
      await reread();
    });
    const url = summary.link.url;
    if (!url || summary.files[2].template) {
      error.value = summary.linkNote ?? 'The link could not be read. Keep the tag on the reader and try again.';
      return;
    }
    tested.value = url;
    const fs = summary.files[2].settings;
    outcome.value = await checkLink({
      url,
      tagSdm: fs?.sdmEnabled ? fs.sdm : null,
      tagUid: tagUid.value,
      choice: keys,
      entries: app.vaultEntries,
    });
  } catch (e) {
    error.value = plainError(e);
  } finally {
    busy.value = false;
  }
}

const VERDICT = {
  genuine: { title: 'Genuine and new tap', icon: CircleCheck, tone: 'ok' },
  reused: { title: 'Copied or reused link', icon: History, tone: 'warn' },
  invalid: { title: 'Not valid', icon: CircleX, tone: 'danger' },
  cant: { title: 'Can’t check', icon: CircleHelp, tone: 'muted' },
} as const;
const verdict = computed(() => (outcome.value ? VERDICT[outcome.value.kind] : null));
</script>

<template>
  <div v-if="sdm" class="space-y-3">
    <p class="text-[12.5px] text-muted">
      At every tap the tag rewrites parts of the link with fresh codes, so a website can tell a real tap from a copy.
      <Explain term="secure link" />
    </p>

    <!-- The codes and the key that makes each -->
    <ul class="space-y-1.5">
      <li
        v-for="c in codes"
        :key="c.kind"
        class="code cx-dimmable"
        :style="{ '--cc': c.key !== null ? keyColor(c.key) : 'var(--access-free)', '--hit-color': c.key !== null ? keyColor(c.key) : undefined }"
        :data-opens="c.key !== null ? String(c.key) : undefined"
      >
        <span class="param">{{ c.param }}=</span>
        <div class="min-w-0 flex-1">
          <p class="text-[12.5px] font-semibold">{{ CODE_NAMES[c.kind].title }}</p>
          <p class="text-[11.5px] leading-snug text-muted">{{ CODE_NAMES[c.kind].text }}</p>
        </div>
        <span v-if="c.key !== null" class="maker" :style="{ color: keyInk(c.key) }">Made with {{ keyShort(c.key) }}</span>
        <span v-else class="maker" style="color: var(--access-free-ink)">No key</span>
      </li>
    </ul>

    <!-- Tap counter -->
    <div class="counter">
      <span class="min-w-0 flex-1 text-left">
        <span class="block text-[12.5px] font-semibold"><Explain term="tap counter">Tap counter</Explain></span>
        <span class="block text-[11.5px] text-muted">
          <template v-if="summary.counter !== null">Read {{ summary.counter }} time{{ summary.counter === 1 ? '' : 's' }} so far.</template>
          <template v-else-if="counterCond === NEVER">The tag keeps it to itself; it is inside the p= code.</template>
          <template v-else-if="counterCond === FREE">Not read yet.</template>
          <template v-else>Reading it needs <span :style="{ color: accessInk(counterCond) }">{{ keyShort(counterCond) }}</span>.</template>
        </span>
      </span>
      <span v-if="summary.counter !== null" class="count" :style="{ '--cc': accessColor(counterCond) }">{{ summary.counter }}</span>
      <button type="button" class="btn btn-ghost btn-sm btn-icon" aria-label="Show the tap counter" title="Show the tap counter" @click="select('counter')">
        <ArrowRight :size="14" />
      </button>
    </div>

    <!-- Test it now -->
    <div class="test">
      <div class="flex items-center gap-2">
        <FlaskConical :size="15" class="text-muted" />
        <p class="flex-1 text-[13px] font-semibold">Test it now</p>
        <div class="seg" role="group" aria-label="Keys to check with">
          <button type="button" :aria-pressed="source === 'factory'" @click="source = 'factory'">Factory keys</button>
          <button type="button" :aria-pressed="source === 'vault'" @click="source = 'vault'">Your keys</button>
        </div>
      </div>
      <p class="mt-1.5 text-[11.5px] leading-snug text-muted">
        Reads the link like a phone does (the tap counter moves on by one), then checks its codes on this computer.
        <template v-if="activeKey !== null"> This locks {{ keyShort(activeKey) }} first: the tag writes the codes only for a read without a key.</template>
      </p>
      <VaultUnlock v-if="source === 'vault' && !app.vault?.unlocked" class="mt-2" reason="Unlock your keys file to check with the keys saved for this tag." boxed />
      <button type="button" class="btn btn-primary mt-2.5 w-full" :disabled="!!blocked || busy" @click="testNow">
        <LoaderCircle v-if="busy" :size="14" class="spin" /><SearchCheck v-else :size="14" /> Tap and check
      </button>
      <p v-if="blocked && !(source === 'vault' && !app.vault?.unlocked)" class="mt-1.5 text-[11.5px] text-subtle">{{ blocked }}</p>
      <p v-if="error" class="mt-2 text-[12px] text-danger" role="status">{{ error }}</p>

      <div v-if="outcome && verdict" class="verdict" :class="`v-${verdict.tone}`" role="status">
        <component :is="verdict.icon" :size="22" class="shrink-0" />
        <div class="min-w-0">
          <p class="text-[13.5px] font-semibold">{{ verdict.title }}</p>
          <p class="mt-0.5 text-[12px] text-fg/85">
            <template v-if="outcome.kind === 'genuine'">
              This link really comes from this tag<template v-if="outcome.counter !== null">, at tap number {{ outcome.counter }}</template>. The keys you chose made its codes.
            </template>
            <template v-else-if="outcome.kind === 'reused'">The link is real, but tap number {{ outcome.counter }} was already checked here.</template>
            <template v-else>{{ outcome.reason }}</template>
          </p>
          <button v-if="tested" type="button" class="more" @click="checkThisLink(tested)">More ways to check this link →</button>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.code {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 8px 10px;
  border-radius: 11px;
  border: 1px solid color-mix(in srgb, var(--cc) 32%, transparent);
  background: color-mix(in srgb, var(--cc) 8%, transparent);
}
.param {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 34px;
  height: 28px;
  padding: 0 6px;
  border-radius: 8px;
  font: 700 12.5px/1 var(--font-mono);
  color: #11151b;
  background: var(--cc);
  box-shadow: 0 0 14px -5px var(--cc);
}
.maker {
  flex-shrink: 0;
  font-size: 11px;
  font-weight: 700;
  white-space: nowrap;
}
.counter {
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  padding: 8px 10px;
  border-radius: 11px;
  border: 1px solid var(--c-border);
  background: var(--c-surface-2);
}
.count {
  min-width: 34px;
  padding: 2px 8px;
  border-radius: 7px;
  font: 700 14px/1.4 var(--font-mono);
  text-align: center;
  color: var(--c-fg);
  background: color-mix(in srgb, var(--cc) 14%, var(--c-surface));
  border: 1px solid color-mix(in srgb, var(--cc) 40%, transparent);
}
.test {
  padding: 12px;
  border-radius: 12px;
  border: 1px solid var(--c-border);
  background: linear-gradient(180deg, var(--c-surface-2), transparent);
}
.verdict {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  margin-top: 10px;
  padding: 10px 12px;
  border-radius: 11px;
  border: 1px solid var(--c-border);
  animation: rise 0.3s ease-out;
}
.v-ok {
  color: var(--c-ok);
  border-color: color-mix(in srgb, var(--c-ok) 40%, transparent);
  background: var(--c-ok-soft);
}
.v-warn {
  color: var(--c-warn);
  border-color: color-mix(in srgb, var(--c-warn) 40%, transparent);
  background: var(--c-warn-soft);
}
.v-danger {
  color: var(--c-danger);
  border-color: color-mix(in srgb, var(--c-danger) 40%, transparent);
  background: var(--c-danger-soft);
}
.v-muted {
  color: var(--c-muted);
  background: var(--c-surface-2);
}
.more {
  margin-top: 4px;
  font-size: 11.5px;
  font-weight: 600;
  color: var(--c-accent);
  cursor: pointer;
}
.more:hover {
  text-decoration: underline;
}
@keyframes rise {
  from {
    opacity: 0;
    transform: translateY(4px);
  }
}
@media (prefers-reduced-motion: reduce) {
  .verdict {
    animation: none;
  }
}
</style>
