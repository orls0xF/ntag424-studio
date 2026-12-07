<script setup lang="ts">
// One file of the chip's memory, drawn as a drawer: number plate, name and
// purpose, the four permission badges (always visible: reading the rules needs
// no key), the content, and a fill bar (bytes used / size).
//
// Content states (FileView.contentState, see chipState.ts):
//   open    free, or opened with the unlocked key: text by default, hex on request
//   locked  frosted glass with a big padlock: "Read needs Key 2 or Key 3"; when the
//           key is unlocked the padlock opens and the frost clears
//   never   nobody can ever read it
//   sealed  (FileView.sealed) rules and content can never change: brushed metal,
//           rivets and a "Locked forever" plate; the content stays visible when readable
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
import { activeKey, chip, fileViews, select, summary, type FileNo } from './chipState';
import { RIGHTS, accessColor, effectiveCond, keyColor, keyInk, keyShort, keysOf, opensAttr } from './keys';
import PermissionBadge from './PermissionBadge.vue';
import LinkTiles from './LinkTiles.vue';
import SealIcon from './SealIcon.vue';

const props = withDefaults(defineProps<{ fileNo: FileNo; compact?: boolean }>(), { compact: false });

const view = computed(() => fileViews.value[props.fileNo]);
const selected = computed(() => chip.selected === `file:${props.fileNo}`);
const mode = computed(() => chip.view[props.fileNo]);
const readCond = computed(() => (view.value.readConds ? effectiveCond(view.value.readConds) : null));
const readColor = computed(() => (readCond.value === null ? 'var(--c-subtle)' : accessColor(readCond.value)));
/** The keys that can read it, each in its own colour ("Key 2 or Key 3"). */
const readKeys = computed(() => (view.value.readConds ? keysOf(view.value.readConds) : []));
/** No data to show: no tag, or no reader. Static placeholder (the shimmer is only for reading). */
const idle = computed(() => !summary.loading && !app.swapping);
const fill = computed(() => {
  const { used, size } = view.value;
  if (used === null || !size) return null;
  return Math.min(100, Math.round((used / size) * 100));
});

function setMode(m: 'text' | 'hex') {
  chip.view[props.fileNo] = m;
}
</script>

<template>
  <article
    class="drawer"
    :class="{ selected, sealed: view.sealed, absent: view.contentState === 'absent', tight: compact }"
    role="button"
    tabindex="0"
    :aria-pressed="selected"
    :aria-label="`${view.meta.title}. ${view.meta.purpose}.`"
    @click="select(`file:${fileNo}`)"
    @keydown.enter.self.prevent="select(`file:${fileNo}`)"
    @keydown.space.self.prevent="select(`file:${fileNo}`)"
  >
    <template v-if="view.sealed">
      <span class="rivet tl" /><span class="rivet tr" /><span class="rivet bl" /><span class="rivet br" />
    </template>

    <!-- Header: plate, name, purpose, permission badges -->
    <header class="flex flex-wrap items-center gap-x-3 gap-y-2">
      <span class="plate cx-etched">0{{ fileNo }}</span>
      <div class="min-w-0" style="flex: 1 1 250px">
        <p class="flex items-center gap-2 text-[13.5px] font-semibold text-fg">
          {{ view.meta.name }}
          <span v-if="view.sealed" class="seal-plate"><SealIcon :size="12" /> Locked forever</span>
        </p>
        <p class="text-[12px] text-muted" :class="compact ? 'truncate' : 'line-clamp-2'" :title="view.meta.purpose">{{ view.meta.purpose }}</p>
      </div>
      <div class="flex flex-wrap gap-1.5" @click.stop="select(`file:${fileNo}`)">
        <PermissionBadge v-for="r in RIGHTS" :key="r" :right="r" :cond="view.rights[r]" :file-no="fileNo" size="sm" />
      </div>
    </header>

    <!-- Content -->
    <div class="content" :class="[`st-${view.contentState}`, { compact }]">
      <Transition name="frost" mode="out-in">
        <!-- Locked: frosted glass -->
        <div
          v-if="view.contentState === 'locked'"
          key="locked"
          class="frost cx-dimmable"
          :style="{ '--lc': readColor, '--hit-color': readColor }"
          :data-opens="opensAttr(view.readConds)"
          :data-trace="`file:${fileNo}:content`"
        >
          <div class="fake" aria-hidden="true"><span /><span /><span /></div>
          <div class="frost-msg">
            <span class="padlock">
              <Lock :size="19" :stroke-width="2.2" class="pl-closed" /><LockOpen :size="19" :stroke-width="2.2" class="pl-open" />
              <span v-if="readKeys.length > 1" class="key-dots" aria-hidden="true"><i v-for="k in readKeys" :key="k" :style="{ background: keyColor(k) }" /></span>
            </span>
            <span>
              <span class="block text-[13px] font-semibold">
                Read needs
                <template v-for="(k, i) in readKeys" :key="k"><template v-if="i"> or </template><span :style="{ color: keyInk(k) }">{{ keyShort(k) }}</span></template>
              </span>
              <span v-if="activeKey === 0" class="block text-[11.5px] text-muted">The master key changes the rules, but cannot read this. Unlock {{ readKeys.map(keyShort).join(' or ') }}.</span>
              <span v-else class="block text-[11.5px] text-muted">The rules above are public; the content is not.</span>
            </span>
          </div>
        </div>

        <!-- Never readable -->
        <div v-else-if="view.contentState === 'never'" key="never" class="empty-msg text-[color:var(--access-never-ink)]">
          <SealIcon :size="16" /> Nobody can ever read this file.
        </div>

        <!-- Open -->
        <div v-else-if="view.contentState === 'open' && view.content" key="open" class="open">
          <slot name="content" :view="view" :mode="mode">
            <p v-if="mode === 'hex'" class="hex-view">{{ view.content.hex }}</p>
            <LinkTiles v-else-if="view.content.kind === 'link' && view.content.parts" :parts="view.content.parts" :template="view.content.template" :compact="compact" />
            <p v-else-if="view.content.kind === 'cc' && view.content.facts.length" class="facts" :class="{ 'one-line': compact }">
              <span v-for="f in view.content.facts" :key="f.label" class="fact"><span class="text-muted">{{ f.label }}</span> {{ f.value }}</span>
            </p>
            <p v-else class="text-view" :class="{ muted: view.content.kind === 'empty' || view.content.kind === 'data' }">{{ view.content.text }}</p>
          </slot>
        </div>

        <!-- Error -->
        <div v-else-if="view.contentState === 'error'" key="error" class="empty-msg text-warn">
          {{ view.snapshot.dataNote ?? view.snapshot.settingsNote ?? 'Could not be read.' }}
        </div>

        <!-- Loading / no tag -->
        <div v-else key="loading" class="skeleton" :class="{ still: idle }" aria-hidden="true"><span /><span /></div>
      </Transition>
    </div>

    <!-- Fill bar, how the content was opened, text / hex -->
    <footer class="mt-1.5 flex items-center gap-3">
      <div class="bar" role="img" :aria-label="fill === null ? 'Space used: not known' : `${view.used} of ${view.size} bytes used`">
        <div class="bar-fill" :style="{ width: (fill ?? 0) + '%' }" />
      </div>
      <span class="shrink-0 text-[11px] tabular-nums text-subtle">
        <template v-if="view.used !== null">{{ view.used }} / {{ view.size }} bytes</template>
        <template v-else-if="view.size">? / {{ view.size }} bytes</template>
        <template v-else>&nbsp;</template>
      </span>
      <template v-if="view.contentState === 'open' && view.content">
        <span v-if="view.openedWith !== null" class="opened" :style="{ color: keyInk(view.openedWith) }">
          <LockOpen :size="12" :stroke-width="2.4" class="unlock-anim" /> Opened with {{ keyShort(view.openedWith) }}
        </span>
        <div class="mini-seg" role="group" aria-label="Show as" @click.stop>
          <button type="button" :aria-pressed="mode === 'text'" title="Show as text" @click="setMode('text')"><Type :size="11" /> Text</button>
          <button type="button" :aria-pressed="mode === 'hex'" title="Show the bytes" @click="setMode('hex')"><Binary :size="11" /> Hex</button>
        </div>
      </template>
    </footer>
    <slot name="footer" :view="view" />
  </article>
</template>

<style scoped>
.drawer {
  position: relative;
  display: flex;
  flex-direction: column;
  padding: 9px 14px 8px 12px;
  border-radius: 12px;
  border: 1px solid var(--region-border);
  background: linear-gradient(180deg, color-mix(in srgb, var(--drawer-bg) 92%, white 8%), var(--drawer-bg));
  box-shadow: 0 1px 0 rgb(255 255 255 / 0.03) inset, 0 6px 16px -10px rgb(0 0 0 / 0.5);
  cursor: pointer;
  transition: border-color 0.15s, box-shadow 0.2s, transform 0.2s;
  outline: none;
}
.drawer.tight {
  padding: 7px 12px 6px 10px;
}
.drawer.tight .content {
  margin-top: 5px;
}
.drawer.tight .plate {
  width: 28px;
  height: 28px;
}
.drawer::after {
  /* drawer handle */
  content: '';
  position: absolute;
  right: -1px;
  top: 50%;
  width: 4px;
  height: 34px;
  transform: translateY(-50%);
  border-radius: 3px 0 0 3px;
  background: var(--region-border-hover);
}
.drawer.sealed::after {
  display: none;
}
.drawer:hover {
  border-color: var(--region-border-hover);
}
.drawer:focus-visible {
  box-shadow: 0 0 0 2px var(--c-ring);
}
.drawer.selected {
  border-color: color-mix(in srgb, var(--region-selected) 70%, transparent);
  box-shadow: 0 0 0 1px color-mix(in srgb, var(--region-selected) 45%, transparent), 0 0 26px -8px color-mix(in srgb, var(--region-selected) 70%, transparent);
}
.drawer.sealed {
  background:
    repeating-linear-gradient(90deg, rgb(255 255 255 / 0.025) 0 1px, transparent 1px 3px),
    linear-gradient(180deg, var(--metal-3), var(--metal-1) 30%, var(--metal-2));
  border-color: color-mix(in srgb, var(--metal-3) 80%, black 10%);
  box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.08), inset 0 -1px 0 rgb(0 0 0 / 0.5);
}
.rivet {
  position: absolute;
  width: 9px;
  height: 9px;
  border-radius: 99px;
  background: var(--rivet);
  box-shadow: 0 1px 1px rgb(0 0 0 / 0.5);
}
.rivet.tl { top: 5px; left: 5px; }
.rivet.tr { top: 5px; right: 5px; }
.rivet.bl { bottom: 5px; left: 5px; }
.rivet.br { bottom: 5px; right: 5px; }
.plate {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 32px;
  height: 32px;
  flex-shrink: 0;
  border-radius: 9px;
  font: 700 13px/1 var(--font-mono);
  background: linear-gradient(180deg, color-mix(in srgb, var(--etch) 10%, transparent), transparent);
  border: 1px solid var(--region-border);
}
.seal-plate {
  display: inline-flex;
  flex-shrink: 0;
  white-space: nowrap;
  align-items: center;
  gap: 4px;
  padding: 1px 7px;
  border-radius: 99px;
  font-size: 10.5px;
  font-weight: 700;
  letter-spacing: 0.04em;
  text-transform: uppercase;
  color: var(--access-never-ink);
  background: color-mix(in srgb, var(--access-never) 12%, transparent);
  border: 1px solid color-mix(in srgb, var(--access-never) 40%, transparent);
}
.content {
  position: relative;
  flex: 0 1 auto;
  margin-top: 7px;
  min-height: 48px;
  max-height: 120px;
  border-radius: 9px;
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
.open-bar {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-bottom: 2px;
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
  min-height: 56px;
  padding: 0 12px;
  font-size: 12.5px;
}

/* Frosted glass over hidden content */
.frost {
  position: relative;
  min-height: 48px;
  height: 100%;
}
.fake {
  position: absolute;
  inset: 10px 12px;
  display: flex;
  flex-direction: column;
  gap: 7px;
  filter: blur(5px);
  opacity: 0.8;
}
.fake span {
  height: 8px;
  border-radius: 4px;
  background: linear-gradient(90deg, color-mix(in srgb, var(--lc) 55%, transparent), color-mix(in srgb, var(--c-fg) 25%, transparent));
}
.fake span:nth-child(1) { width: 82%; }
.fake span:nth-child(2) { width: 64%; }
.fake span:nth-child(3) { width: 74%; }
.frost-msg {
  position: relative;
  display: flex;
  align-items: center;
  gap: 12px;
  min-height: 48px;
  padding: 6px 12px;
  background: var(--frost);
  backdrop-filter: blur(6px) saturate(1.2);
  -webkit-backdrop-filter: blur(6px) saturate(1.2);
  box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.06);
}
.padlock {
  position: relative;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 36px;
  height: 36px;
  flex-shrink: 0;
  border-radius: 11px;
  color: var(--lc);
  background: color-mix(in srgb, var(--lc) 14%, transparent);
  border: 1px solid color-mix(in srgb, var(--lc) 45%, transparent);
  box-shadow: 0 0 18px -4px color-mix(in srgb, var(--lc) 60%, transparent);
}

.key-dots {
  position: absolute;
  bottom: -4px;
  left: 50%;
  display: flex;
  gap: 3px;
  transform: translateX(-50%);
}
.key-dots i {
  width: 7px;
  height: 7px;
  border-radius: 99px;
  box-shadow: 0 0 0 1.5px var(--drawer-bg);
}

/* Unlock: the padlock opens and lifts, then the frost clears */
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
  transition: opacity 0.45s ease 0.2s, filter 0.45s ease 0.2s;
}
.frost-leave-active .padlock {
  animation: padlock-open 0.6s ease-in 0.1s forwards;
}
.frost-leave-to {
  opacity: 0;
  filter: blur(6px);
}
.frost-enter-active {
  transition: opacity 0.35s ease, filter 0.35s ease;
}
.frost-enter-from {
  opacity: 0;
  filter: blur(4px);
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
  background: linear-gradient(90deg, var(--region-border), var(--region-border-hover), var(--region-border));
  background-size: 200% 100%;
  animation: shimmer 1.4s linear infinite;
}
.skeleton span:first-child { width: 70%; }
.skeleton span:last-child { width: 45%; }
.absent .skeleton span,
.skeleton.still span {
  animation: none;
}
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
  transition: width 0.6s ease;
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
@keyframes shimmer {
  to { background-position: -200% 0; }
}
@media (prefers-reduced-motion: reduce) {
  .frost-leave-active,
  .frost-enter-active,
  .bar-fill {
    transition: none;
  }
  .frost-leave-active .padlock,
  .unlock-anim,
  .skeleton span {
    animation: none;
  }
}
</style>
