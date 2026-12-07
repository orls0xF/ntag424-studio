<script setup lang="ts">
// One file of the chip's memory: its technical name ("File 02 · NDEF"), the
// content, the fill bar, and on its right edge a column of contact pads, one
// per access right (R, W, RW, C; for an SDM file also the keys that make the
// p= / c= codes). Pads are where the keys' copper traces land (BoardTraces.vue).
//
// Content states (FileView.contentState, see chipState.ts):
//   open    free, or opened with the unlocked key: text by default, hex on request
//   locked  an opaque hatched plate with a padlock and the key(s) that read it
//   never   nobody can ever read it
//   sealed  (FileView.sealed) rules and content can never change: "Locked forever"
//
// Props
//   fileNo:  1 | 2 | 3
//   compact?: boolean   fewer lines of content (default false)
// Slots
//   content  { view: FileView, mode: 'text' | 'hex' }  replaces the content preview when it is open
//   footer   { view: FileView }                         extra line under the fill bar
import { computed } from 'vue';
import { Binary, Lock, LockOpen, Type } from '@lucide/vue';
import { app } from '../state/app';
import Explain from '../components/Explain.vue';
import { chip, fileViews, select, summary, type FileNo } from './chipState';
import { RIGHTS, RIGHT_LABELS, accessColor, effectiveCond, keyColor, keyInk, keyShort, keysOf, opensAttr, type Right } from './keys';
import { FILE_TECH, TERMS } from './terms';
import PermissionBadge from './PermissionBadge.vue';
import LinkTiles from './LinkTiles.vue';
import SealIcon from './SealIcon.vue';

const props = withDefaults(defineProps<{ fileNo: FileNo; compact?: boolean }>(), { compact: false });

const PAD_LABEL: Record<Right, string> = { read: 'R', write: 'W', readWrite: 'RW', change: 'C' };

const view = computed(() => fileViews.value[props.fileNo]);
const tech = computed(() => FILE_TECH[props.fileNo]);
const selected = computed(() => chip.selected === `file:${props.fileNo}`);
const mode = computed(() => chip.view[props.fileNo]);
const readCond = computed(() => (view.value.readConds ? effectiveCond(view.value.readConds) : null));
const readColor = computed(() => (readCond.value === null ? 'var(--c-subtle)' : accessColor(readCond.value)));
/** The keys that can read it, each in its own colour. */
const readKeys = computed(() => (view.value.readConds ? keysOf(view.value.readConds) : []));
/** No data to show: no tag, or no reader. Dimmer placeholder than while reading. */
const idle = computed(() => !summary.loading && !app.swapping);
const fill = computed(() => {
  const { used, size } = view.value;
  if (used === null || !size) return null;
  return Math.min(100, Math.round((used / size) * 100));
});
/** SDM on this file: the keys that make the per-read codes (SDMMetaRead → p=, SDMFileRead → c=). */
const sdm = computed(() => (view.value.settings?.sdmEnabled ? view.value.settings.sdm : null));
const sdmPads = computed(() => {
  const s = sdm.value;
  if (!s) return [];
  const parts = view.value.content?.parts ?? [];
  const nameOf = (code: 'picc' | 'mac', fallback: string) => {
    const p = parts.find((x) => x.kind === 'code' && x.code === code);
    return p && p.kind === 'code' ? `${p.name}=` : fallback;
  };
  const out: { id: string; label: string; cond: number; title: string }[] = [];
  if (s.metaRead <= 4) out.push({ id: `file:${props.fileNo}:picc`, label: nameOf('picc', 'PICC'), cond: s.metaRead, title: 'SDM PICCData (encrypted UID + counter)' });
  if (s.fileRead <= 4) out.push({ id: `file:${props.fileNo}:mac`, label: nameOf('mac', 'MAC'), cond: s.fileRead, title: 'SDM MAC (CMAC)' });
  return out;
});
/** CC facts in short form: "NDEF File 02 · 256 B". */
function shortFact(f: { label: string; value: string }): { label: string; value: string } {
  const label = f.label === 'NDEF file' ? 'NDEF' : f.label;
  const value = f.value.replace(/File (\d)\b/, 'File 0$1').replace(/\s*\((\d+) bytes\)/, ' · $1 B');
  return { label, value };
}

function setMode(m: 'text' | 'hex') {
  chip.view[props.fileNo] = m;
}
</script>

<template>
  <article
    class="drawer cx-contain"
    :class="{ selected, sealed: view.sealed, absent: view.contentState === 'absent', tight: compact }"
    role="button"
    tabindex="0"
    :aria-pressed="selected"
    :aria-label="view.meta.title"
    @click="select(`file:${fileNo}`)"
    @keydown.enter.self.prevent="select(`file:${fileNo}`)"
    @keydown.space.self.prevent="select(`file:${fileNo}`)"
  >
    <div class="body">
      <!-- Header: technical name, badges, size -->
      <header class="flex min-w-0 items-center gap-2">
        <p class="name">
          <span>File 0{{ fileNo }}</span>
          <span class="text-subtle">·</span>
          <Explain v-if="tech.term" :title="TERMS[tech.term].title" :text="TERMS[tech.term].text">{{ tech.short }}</Explain>
          <template v-else>{{ tech.short }}</template>
        </p>
        <span v-if="sdm" class="tag" @click.stop><Explain :title="TERMS.sdm.title" :text="TERMS.sdm.text">SDM</Explain></span>
        <span v-if="view.sealed" class="tag never"><SealIcon :size="11" /> Locked forever</span>
      </header>

      <!-- Content -->
      <div class="content" :class="[`st-${view.contentState}`, { compact }]">
        <Transition name="frost" mode="out-in">
          <!-- Locked: an opaque plate (the content is not rendered) -->
          <div
            v-if="view.contentState === 'locked'"
            key="locked"
            class="frost cx-dimmable"
            :style="{ '--lc': readColor }"
            :data-opens="opensAttr(view.readConds)"
            :data-trace="`file:${fileNo}:content`"
          >
            <div class="frost-msg cx-locked">
              <span class="padlock">
                <Lock :size="14" :stroke-width="2.4" class="pl-closed" /><LockOpen :size="14" :stroke-width="2.4" class="pl-open" />
              </span>
              <span class="text-[12.5px] font-semibold">
                <template v-for="(k, i) in readKeys" :key="k"><span v-if="i" class="text-subtle"> / </span><span :style="{ color: keyInk(k) }">{{ keyShort(k) }}</span></template>
              </span>
              <span v-if="readKeys.length > 1" class="key-dots" aria-hidden="true"><i v-for="k in readKeys" :key="k" :style="{ background: keyColor(k) }" /></span>
            </div>
          </div>

          <!-- Never readable -->
          <div v-else-if="view.contentState === 'never'" key="never" class="empty-msg text-[color:var(--access-never-ink)]">
            <SealIcon :size="14" /> Never
          </div>

          <!-- Open -->
          <div v-else-if="view.contentState === 'open' && view.content" key="open" class="open">
            <slot name="content" :view="view" :mode="mode">
              <p v-if="mode === 'hex'" class="hex-view">{{ view.content.hex }}</p>
              <LinkTiles v-else-if="view.content.kind === 'link' && view.content.parts" :parts="view.content.parts" :template="view.content.template" :compact="compact" :legend="false" />
              <p v-else-if="view.content.kind === 'cc' && view.content.facts.length" class="facts" :class="{ 'one-line': compact }">
                <span v-for="f in view.content.facts.map(shortFact)" :key="f.label" class="fact"><span class="text-muted">{{ f.label }}</span> {{ f.value }}</span>
              </p>
              <p v-else class="text-view" :class="{ muted: view.content.kind === 'empty' || view.content.kind === 'data' }">{{ view.content.text }}</p>
            </slot>
          </div>

          <!-- Error -->
          <div v-else-if="view.contentState === 'error'" key="error" class="empty-msg text-warn">
            {{ view.snapshot.dataNote ?? view.snapshot.settingsNote ?? 'Unreadable' }}
          </div>

          <!-- Loading / no tag -->
          <div v-else key="loading" class="skeleton" :class="{ still: idle }" aria-hidden="true"><span /><span /></div>
        </Transition>
      </div>

      <!-- Fill bar, the key that opened the content, text / hex -->
      <footer class="mt-1.5 flex items-center gap-3">
        <div class="bar" role="img" :aria-label="fill === null ? 'Bytes used: not known' : `${view.used} of ${view.size} bytes used`">
          <div class="bar-fill" :style="{ transform: `scaleX(${(fill ?? 0) / 100})` }" />
        </div>
        <span class="shrink-0 font-mono text-[11px] tabular-nums text-subtle">
          <template v-if="view.used !== null">{{ view.used }}/{{ view.size }} B</template>
          <template v-else-if="view.size">?/{{ view.size }} B</template>
          <template v-else>&nbsp;</template>
        </span>
        <template v-if="view.contentState === 'open' && view.content">
          <span v-if="view.openedWith !== null" class="opened" :style="{ color: keyInk(view.openedWith) }" :title="`Read with ${keyShort(view.openedWith)}`">
            <LockOpen :size="12" :stroke-width="2.4" class="unlock-anim" /> {{ keyShort(view.openedWith) }}
          </span>
          <div class="mini-seg" role="group" aria-label="Show as" @click.stop>
            <button type="button" :aria-pressed="mode === 'text'" title="Text" @click="setMode('text')"><Type :size="11" /> Text</button>
            <button type="button" :aria-pressed="mode === 'hex'" title="Hex" @click="setMode('hex')"><Binary :size="11" /> Hex</button>
          </div>
        </template>
      </footer>
      <slot name="footer" :view="view" />
    </div>

    <!-- Contact pads: the access rights, on the edge facing the keys -->
    <div class="pins" @click.stop="select(`file:${fileNo}`)">
      <PermissionBadge
        v-for="r in RIGHTS"
        :key="r"
        :label="PAD_LABEL[r]"
        :title="RIGHT_LABELS[r].short"
        :cond="view.rights[r]"
        :trace="`file:${fileNo}:${r}`"
        :file-no="fileNo"
        :right="r"
      />
      <template v-if="sdmPads.length">
        <span class="pin-sep" aria-hidden="true" />
        <PermissionBadge v-for="p in sdmPads" :key="p.id" :label="p.label" :title="p.title" :cond="p.cond" :trace="p.id" />
      </template>
    </div>
  </article>
</template>

<style scoped>
.drawer {
  position: relative;
  display: flex;
  align-items: stretch;
  gap: 12px;
  padding: 8px 0 8px 12px;
  border-radius: 10px;
  border: 1px solid var(--region-border-hover);
  background: var(--drawer-bg);
  cursor: pointer;
  transition: border-color 0.15s;
  outline: none;
}
.drawer.tight {
  padding: 6px 0 6px 10px;
}
.drawer.tight .content {
  margin-top: 4px;
}
.body {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
}
.name {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  font-size: 13px;
  font-weight: 650;
  color: var(--c-fg);
  white-space: nowrap;
}
.tag {
  display: inline-flex;
  flex-shrink: 0;
  align-items: center;
  gap: 4px;
  height: 18px;
  padding: 0 6px;
  border-radius: 4px;
  font-size: 10.5px;
  font-weight: 700;
  letter-spacing: 0.03em;
  color: var(--c-muted);
  border: 1px solid var(--region-border-hover);
  white-space: nowrap;
}
.tag.never {
  color: var(--access-never-ink);
  border-color: color-mix(in srgb, var(--access-never) 45%, transparent);
}
/* The pads column, on the right edge: each pad's contact sits on the edge. */
.pins {
  display: flex;
  flex-direction: column;
  justify-content: center;
  gap: 3px;
  margin-right: -1px;
  flex-shrink: 0;
}
.pin-sep {
  height: 3px;
}
.drawer:hover {
  border-color: color-mix(in srgb, var(--c-fg) 30%, transparent);
}
.drawer:focus-visible {
  box-shadow: 0 0 0 2px var(--c-ring);
}
.drawer.selected {
  border-color: var(--region-selected);
  box-shadow: 0 0 0 1px var(--region-selected);
}
.drawer.sealed {
  border-style: dashed;
}
.content {
  position: relative;
  flex: 0 1 auto;
  margin-top: 6px;
  min-height: 40px;
  max-height: 120px;
  border-radius: 7px;
  background: var(--drawer-inset);
  border: 1px solid var(--region-border);
  overflow: hidden;
}
.content.compact {
  min-height: 34px;
}
.facts.one-line {
  flex-wrap: nowrap;
  overflow: hidden;
}
.open {
  padding: 6px 10px;
}
/* The p= / c= codes are named by the pads; no legend or note under the link here. */
.open :deep(.legend) {
  display: none;
}
.opened {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 11px;
  font-weight: 600;
}
.unlock-anim {
  animation: unlock-pop 0.6s ease-out;
}
.mini-seg {
  display: inline-flex;
  border-radius: 6px;
  border: 1px solid var(--region-border);
  padding: 1px;
}
.mini-seg button {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  height: 18px;
  padding: 0 6px;
  border-radius: 4px;
  font-size: 10.5px;
  color: var(--c-subtle);
  cursor: pointer;
}
.mini-seg button[aria-pressed='true'] {
  color: var(--c-fg);
  background: var(--region-border-hover);
}
.text-view {
  font: 500 13px/1.55 var(--font-mono);
  color: var(--c-fg);
  white-space: pre-wrap;
  word-break: break-word;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
}
.text-view.muted {
  font-family: var(--font-sans);
  color: var(--c-muted);
}
.compact .text-view {
  -webkit-line-clamp: 1;
}
.hex-view {
  font: 500 11.5px/1.6 var(--font-mono);
  color: var(--c-muted);
  word-break: break-all;
  display: -webkit-box;
  -webkit-line-clamp: 3;
  -webkit-box-orient: vertical;
  overflow: hidden;
}
.facts {
  display: flex;
  flex-wrap: wrap;
  gap: 2px 14px;
  font-size: 12px;
  line-height: 1.6;
}
.fact {
  color: var(--c-fg);
  font-weight: 500;
  white-space: nowrap;
}
.empty-msg {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 100%;
  min-height: 40px;
  padding: 0 12px;
  font-size: 12.5px;
}

/* Locked content: an opaque plate (see .cx-locked) */
.frost {
  position: relative;
  min-height: 40px;
  height: 100%;
}
.frost-msg {
  position: relative;
  display: flex;
  align-items: center;
  gap: 10px;
  min-height: 40px;
  padding: 6px 12px;
}
.padlock {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  flex-shrink: 0;
  border-radius: 7px;
  color: var(--lc);
  background: color-mix(in srgb, var(--lc) 14%, transparent);
  border: 1px solid color-mix(in srgb, var(--lc) 45%, transparent);
}

.key-dots {
  display: flex;
  gap: 3px;
}
.key-dots i {
  width: 7px;
  height: 7px;
  border-radius: 99px;
  box-shadow: 0 0 0 1.5px var(--drawer-bg);
}

/* Unlock: the padlock opens and lifts, then the plate fades out (opacity only) */
.pl-open {
  display: none;
}
.frost-leave-active .pl-open {
  display: block;
}
.frost-leave-active .pl-closed {
  display: none;
}
.frost-leave-active {
  transition: opacity 0.3s ease 0.2s;
}
.frost-leave-active .padlock {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  flex-shrink: 0;
  border-radius: 7px;
  color: var(--lc);
  background: color-mix(in srgb, var(--lc) 14%, transparent);
  border: 1px solid color-mix(in srgb, var(--lc) 45%, transparent);
}
.frost-leave-to {
  opacity: 0;
}
.frost-enter-active {
  transition: opacity 0.2s ease;
}
.frost-enter-from {
  opacity: 0;
}

.skeleton {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 14px 12px;
}
.skeleton span {
  height: 8px;
  border-radius: 4px;
  background: var(--region-border-hover);
}
.skeleton span:first-child { width: 70%; }
.skeleton span:last-child { width: 45%; }
.absent .skeleton,
.skeleton.still {
  opacity: 0.35;
}

.bar {
  position: relative;
  flex: 1;
  height: 5px;
  border-radius: 99px;
  background: var(--region-border);
  overflow: hidden;
}
.bar-fill {
  height: 100%;
  border-radius: 99px;
  background: color-mix(in srgb, var(--c-fg) 38%, transparent);
  transform-origin: left center;
  transition: transform 0.4s ease;
}

@keyframes padlock-open {
  0% { transform: scale(1.12); }
  45% { transform: translateY(-2px) rotate(-6deg) scale(1.1); }
  100% { transform: translateY(-10px) rotate(-14deg) scale(0.9); opacity: 0; }
}
@keyframes unlock-pop {
  0% { transform: scale(1.6) rotate(-12deg); }
  100% { transform: none; }
}
@media (prefers-reduced-motion: reduce) {
  .frost-leave-active,
  .frost-enter-active,
  .bar-fill {
    transition: none;
  }
  .frost-leave-active .padlock,
  .unlock-anim {
    animation: none;
  }
}
</style>
