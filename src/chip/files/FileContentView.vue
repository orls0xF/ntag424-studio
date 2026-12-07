<script setup lang="ts">
// What is inside a file, for the file inspector.
//   open     the content as text (card info in plain words, the link with its
//            per-tap codes as tiles, text, or a note for raw data) or as hex
//            with offsets (the whole file on request); shared text / hex choice
//            with the drawer on the chip (chip.view)
//   locked   frosted glass with a big padlock ("Read needs Key 2 or Key 3") and
//            the Unlock control, preset to the key that grants reading; when it
//            is unlocked the padlock opens, the frost clears and the content appears
//   never    nobody can read it
//   loading / error / absent
//
// Props
//   fileNo: 1 | 2 | 3
import { computed, ref, watch } from 'vue';
import { Binary, Globe, Lock, LockOpen, RefreshCw, Type } from '@lucide/vue';
import { NEVER, sdmRanges, type HexRange } from '../../lib/fileSettings';
import { normalizeHex } from '../../lib/hex';
import CopyButton from '../../components/CopyButton.vue';
import HexViewer from '../../components/HexViewer.vue';
import { activeKey, chip, fileViews, keyStates, present, reread, summary, type FileNo, type KeyNo } from '../chipState';
import { accessColor, effectiveCond, keyColor, keyInk, keyShort, keysOf, opensAttr } from '../keys';
import LinkTiles from '../LinkTiles.vue';
import SealIcon from '../SealIcon.vue';
import UnlockKey from '../UnlockKey.vue';

const props = defineProps<{ fileNo: FileNo }>();
const view = computed(() => fileViews.value[props.fileNo]);
const content = computed(() => view.value.content);
const mode = computed(() => chip.view[props.fileNo]);
function setMode(m: 'text' | 'hex') {
  chip.view[props.fileNo] = m;
}

// ---- locked: which key to unlock
const readKeys = computed<KeyNo[]>(() => (view.value.readConds ? keysOf(view.value.readConds) : []));
/** The key offered first: one not known to be someone else's, else the first. */
function bestKey(): KeyNo | null {
  const ks = readKeys.value;
  if (!ks.length) return null;
  return ks.find((k) => keyStates.value[k] !== 'unknown') ?? ks[0];
}
const unlockKey = ref<KeyNo | null>(bestKey());
watch(readKeys, () => {
  if (unlockKey.value === null || !readKeys.value.includes(unlockKey.value)) unlockKey.value = bestKey();
});
const readColor = computed(() => (view.value.readConds ? accessColor(effectiveCond(view.value.readConds)) : 'var(--c-subtle)'));

// ---- hex
const showAll = ref(false);
const hexData = computed(() => {
  const data = view.value.snapshot.data;
  if (!data) return '';
  const h = normalizeHex(data);
  if (showAll.value) return h;
  const used = content.value?.used ?? h.length / 2;
  const rows = Math.max(16, Math.ceil(used / 16) * 16);
  return h.slice(0, rows * 2);
});
const totalBytes = computed(() => (view.value.snapshot.data ? normalizeHex(view.value.snapshot.data).length / 2 : 0));
const ranges = computed<HexRange[]>(() => {
  const fs = view.value.settings;
  if (props.fileNo !== 2 || !fs?.sdmEnabled || !summary.link.dynamic) return [];
  return sdmRanges(fs.sdm).map((r) => ({ ...r, name: r.name === 'PICCData' ? 'p= hidden tag ID and count' : r.name === 'SDMMAC' ? 'c= signature' : r.name }));
});

const rereading = ref(false);
async function readAgain() {
  rereading.value = true;
  try {
    await reread();
  } finally {
    rereading.value = false;
  }
}
</script>

<template>
  <div>
    <Transition name="ifrost" mode="out-in">
      <!-- Locked: frosted glass, then the Unlock control -->
      <div v-if="view.contentState === 'locked'" key="locked">
        <div
          class="frost cx-dimmable"
          :style="{ '--lc': readColor, '--hit-color': readColor }"
          :data-opens="opensAttr(view.readConds)"
        >
          <div class="fake" aria-hidden="true"><span /><span /><span /><span /></div>
          <div class="frost-msg">
            <span class="padlock">
              <Lock :size="24" :stroke-width="2.1" class="pl-closed" /><LockOpen :size="24" :stroke-width="2.1" class="pl-open" />
              <span v-if="readKeys.length > 1" class="key-dots" aria-hidden="true"><i v-for="k in readKeys" :key="k" :style="{ background: keyColor(k) }" /></span>
            </span>
            <span class="min-w-0">
              <span class="block text-[14px] font-semibold">
                Read needs
                <template v-for="(k, i) in readKeys" :key="k"><template v-if="i"> or </template><span :style="{ color: keyInk(k) }">{{ keyShort(k) }}</span></template>
              </span>
              <span v-if="activeKey === 0" class="block text-[12px] text-muted">
                The master key can change who may read this file, but it cannot read it itself. Unlock {{ readKeys.map(keyShort).join(' or ') }} to read.
              </span>
              <span v-else class="block text-[12px] text-muted">The rules are public; the content is not. Unlock {{ readKeys.length > 1 ? 'one of these keys' : 'this key' }} to see it.</span>
            </span>
          </div>
        </div>
        <div v-if="unlockKey !== null" class="unlock-box">
          <div v-if="readKeys.length > 1" class="mb-2.5 flex items-center gap-2">
            <span class="text-[12px] text-muted">Unlock</span>
            <div class="seg" role="group" aria-label="Key to unlock">
              <button
                v-for="k in readKeys"
                :key="k"
                type="button"
                :aria-pressed="unlockKey === k"
                :style="unlockKey === k ? { color: keyInk(k) } : undefined"
                @click="unlockKey = k"
              >
                <span class="dot" :style="{ background: keyColor(k) }" /> {{ keyShort(k) }}
              </button>
            </div>
          </div>
          <UnlockKey :key-no="unlockKey" />
        </div>
      </div>

      <!-- Nobody can read it -->
      <div v-else-if="view.contentState === 'never'" key="never" class="msg never">
        <SealIcon :size="18" />
        <span>{{ view.sealed || view.rights.change === NEVER ? 'Nobody can ever read this file.' : 'No key can read this file under these rules.' }}</span>
      </div>

      <!-- Open -->
      <div v-else-if="view.contentState === 'open' && content" key="open" class="open">
        <div class="bar">
          <span v-if="view.openedWith !== null" class="opened" :style="{ color: keyInk(view.openedWith) }">
            <LockOpen :size="13" :stroke-width="2.4" class="pop" /> Opened with {{ keyShort(view.openedWith) }}
          </span>
          <span v-else class="opened" style="color: var(--access-free-ink)"><Globe :size="12" :stroke-width="2.4" /> Anyone can read it</span>
          <span class="flex-1" />
          <div class="seg seg-sm" role="group" aria-label="Show as">
            <button type="button" :aria-pressed="mode === 'text'" @click="setMode('text')"><Type :size="12" /> Text</button>
            <button type="button" :aria-pressed="mode === 'hex'" @click="setMode('hex')"><Binary :size="12" /> Hex</button>
          </div>
        </div>

        <!-- Hex with offsets -->
        <template v-if="mode === 'hex'">
          <HexViewer :hex="hexData" :ranges="ranges" max-height="15rem" />
          <div class="mt-1.5 flex items-center justify-between text-[11.5px] text-subtle">
            <span>{{ content.used }} of {{ view.size ?? totalBytes }} bytes in use. Offsets on the left are in hex.</span>
            <button v-if="totalBytes > hexData.length / 2 || showAll" type="button" class="link" @click="showAll = !showAll">
              {{ showAll ? 'Only the bytes in use' : `Whole file (${totalBytes} bytes)` }}
            </button>
          </div>
        </template>

        <!-- Text -->
        <template v-else>
          <div v-if="content.kind === 'cc'" class="box">
            <p class="mb-2 text-[13px] font-medium">{{ content.text }}</p>
            <dl class="dl text-[12.5px]">
              <template v-for="f in content.facts" :key="f.label"><dt>{{ f.label }}</dt><dd>{{ f.value }}</dd></template>
            </dl>
          </div>
          <div v-else-if="content.kind === 'link'" class="box">
            <LinkTiles v-if="content.parts && content.parts.some((p) => p.kind === 'code')" :parts="content.parts" :template="content.template" />
            <p v-else class="link-text">{{ content.text }}</p>
            <div class="mt-2 flex items-center gap-2">
              <span class="text-[11.5px] text-subtle">{{ summary.link.dynamic ? 'What a phone opens at this tap.' : 'What a phone opens.' }}</span>
              <span class="flex-1" />
              <CopyButton :value="content.text" label="Copy the link" />
            </div>
          </div>
          <div v-else-if="content.kind === 'text'" class="box">
            <p class="text-body">{{ content.text }}</p>
          </div>
          <p v-else class="msg muted">
            {{ content.text }}<template v-if="content.kind === 'data'"> Switch to Hex to see them.</template>
          </p>
        </template>
      </div>

      <!-- Error -->
      <div v-else-if="view.contentState === 'error'" key="error" class="msg warn">
        <span class="flex-1">{{ view.snapshot.dataNote ?? view.snapshot.settingsNote ?? 'The content could not be read.' }}</span>
        <button type="button" class="btn btn-sm" :disabled="rereading || !present" @click="readAgain"><RefreshCw :size="13" :class="{ spin: rereading }" /> Read again</button>
      </div>

      <!-- No tag -->
      <p v-else-if="view.contentState === 'absent'" key="absent" class="msg muted">Place a tag on the reader to see what is inside.</p>

      <!-- Loading -->
      <div v-else key="loading" class="skeleton" aria-label="Reading…"><span /><span /><span /></div>
    </Transition>
    <p v-if="view.contentState === 'open' && content?.template && activeKey !== null" class="mt-2 text-[11.5px] text-subtle">
      The codes show as zeros while {{ keyShort(activeKey) }} is unlocked: the tag fills them in only for a read without a key, like a phone's.
    </p>
  </div>
</template>

<style scoped>
.frost {
  position: relative;
  min-height: 92px;
  border-radius: 12px;
  overflow: hidden;
  border: 1px solid color-mix(in srgb, var(--lc) 35%, var(--region-border, var(--c-border)));
  background: var(--drawer-inset, var(--c-surface-2));
}
.fake {
  position: absolute;
  inset: 14px 16px;
  display: flex;
  flex-direction: column;
  gap: 9px;
  filter: blur(6px);
  opacity: 0.85;
}
.fake span {
  height: 9px;
  border-radius: 5px;
  background: linear-gradient(90deg, color-mix(in srgb, var(--lc) 60%, transparent), color-mix(in srgb, var(--c-fg) 25%, transparent));
}
.fake span:nth-child(1) { width: 86%; }
.fake span:nth-child(2) { width: 62%; }
.fake span:nth-child(3) { width: 74%; }
.fake span:nth-child(4) { width: 40%; }
.frost-msg {
  position: relative;
  display: flex;
  align-items: center;
  gap: 14px;
  min-height: 92px;
  padding: 12px 16px;
  background: var(--frost);
  backdrop-filter: blur(7px) saturate(1.2);
  -webkit-backdrop-filter: blur(7px) saturate(1.2);
  box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.06);
}
.padlock {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 52px;
  height: 52px;
  flex-shrink: 0;
  border-radius: 15px;
  color: var(--lc);
  background: color-mix(in srgb, var(--lc) 15%, transparent);
  border: 1px solid color-mix(in srgb, var(--lc) 50%, transparent);
  box-shadow: 0 0 24px -6px color-mix(in srgb, var(--lc) 70%, transparent);
}
.pl-open {
  display: none;
}
.padlock {
  position: relative;
}
.key-dots {
  position: absolute;
  bottom: -5px;
  left: 50%;
  display: flex;
  gap: 3px;
  transform: translateX(-50%);
}
.key-dots i {
  width: 8px;
  height: 8px;
  border-radius: 99px;
  box-shadow: 0 0 0 1.5px var(--c-surface);
}
.unlock-box {
  margin-top: 10px;
  padding: 12px;
  border-radius: 12px;
  border: 1px solid var(--c-border);
  background: var(--c-surface-2);
}
.dot {
  display: inline-block;
  width: 7px;
  height: 7px;
  margin-right: 3px;
  border-radius: 99px;
}
.seg-sm > button {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 11.5px;
}
.bar {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-bottom: 8px;
}
.opened {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: 12px;
  font-weight: 650;
}
.pop {
  animation: unlock-pop 0.6s ease-out;
}
.box {
  padding: 10px 12px;
  border-radius: 11px;
  border: 1px solid var(--c-border);
  background: var(--drawer-inset, var(--c-surface-2));
}
.link-text {
  font: 500 13px/1.6 var(--font-mono);
  word-break: break-all;
  color: var(--c-fg);
}
.text-body {
  font: 500 13px/1.6 var(--font-mono);
  white-space: pre-wrap;
  word-break: break-word;
  max-height: 14rem;
  overflow: auto;
}
.msg {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 12px 14px;
  border-radius: 11px;
  border: 1px solid var(--c-border);
  background: var(--c-surface-2);
  font-size: 12.5px;
}
.msg.never {
  color: var(--access-never-ink);
  border-color: color-mix(in srgb, var(--access-never) 35%, transparent);
  background: color-mix(in srgb, var(--access-never) 8%, transparent);
}
.msg.warn {
  color: var(--c-warn);
}
.msg.muted {
  color: var(--c-muted);
}
.link {
  font-weight: 600;
  color: var(--c-accent);
  cursor: pointer;
}
.link:hover {
  text-decoration: underline;
}
.skeleton {
  display: flex;
  flex-direction: column;
  gap: 9px;
  padding: 16px 14px;
  border-radius: 11px;
  border: 1px solid var(--c-border);
}
.skeleton span {
  height: 9px;
  border-radius: 5px;
  background: linear-gradient(90deg, var(--c-border), var(--c-border-strong), var(--c-border));
  background-size: 200% 100%;
  animation: shimmer 1.4s linear infinite;
}
.skeleton span:nth-child(1) { width: 72%; }
.skeleton span:nth-child(2) { width: 54%; }
.skeleton span:nth-child(3) { width: 38%; }

/* Unlock: the padlock opens and lifts, then the frost clears */
.ifrost-leave-active .pl-open {
  display: block;
}
.ifrost-leave-active .pl-closed {
  display: none;
}
.ifrost-leave-active {
  transition: opacity 0.45s ease 0.25s, filter 0.45s ease 0.25s;
}
.ifrost-leave-active .padlock {
  animation: padlock-open 0.65s ease-in 0.1s forwards;
}
.ifrost-leave-active .unlock-box {
  transition: opacity 0.2s ease;
  opacity: 0;
}
.ifrost-leave-to {
  opacity: 0;
  filter: blur(6px);
}
.ifrost-enter-active {
  transition: opacity 0.35s ease, filter 0.35s ease;
}
.ifrost-enter-from {
  opacity: 0;
  filter: blur(4px);
}
@keyframes padlock-open {
  0% { transform: scale(1.12); }
  45% { transform: translateY(-3px) rotate(-6deg) scale(1.12); }
  100% { transform: translateY(-12px) rotate(-14deg) scale(0.9); opacity: 0; }
}
@keyframes unlock-pop {
  0% { transform: scale(1.6) rotate(-12deg); }
  100% { transform: none; }
}
@keyframes shimmer {
  to { background-position: -200% 0; }
}
@media (prefers-reduced-motion: reduce) {
  .ifrost-leave-active,
  .ifrost-enter-active,
  .ifrost-leave-active .unlock-box {
    transition: none;
  }
  .ifrost-leave-active .padlock,
  .pop,
  .skeleton span {
    animation: none;
  }
}
</style>
