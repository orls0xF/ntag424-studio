<script setup lang="ts">
// An action in the inspector. It shows a small padlock in the colour of the
// key it needs (green "Anyone" when no key is needed, a grey dashed "…" while
// the rules are not read) and is enabled only when that key is unlocked (or
// anyone may do it). Otherwise its card footer says why, e.g. "Unlock Key 2 to
// do this →" (a shortcut to that key), "Nobody can do this any more", or
// "Place a tag on the reader". An action that opens a guided dialog which asks
// for the key itself stays enabled and says so. It takes part in the key traces.
//
// Props
//   label:            string
//   description?:     string                 one plain line under the label
//   icon?:            Component              lucide icon
//   needs?:           AccessCond | AccessCond[] | null
//                     what allows it (any of them); omitted = no key needed;
//                     null = the rules are not known yet (never treated as free)
//   asksForKey?:      boolean   the action opens a guided task that asks for the key itself:
//                               enabled even while the key is locked ("Asks for Key 0") (default false)
//   needsTag?:        boolean   needs a tag on the reader (default true)
//   danger?:          boolean   red style, for irreversible actions (default false)
//   busy?:            boolean   spinner, disabled (default false)
//   disabledReason?:  string | null   disables it with this reason (checked after the key rules)
//   traceId?:         string    data-trace id (default: none)
// Events
//   click   the action was pressed (only when enabled)
import { computed, type Component } from 'vue';
import { LoaderCircle, Lock, LockOpen } from '@lucide/vue';
import type { AccessCond } from '../lib/types';
import { FREE, NEVER } from '../lib/fileSettings';
import { allowFor, present, select, type KeyNo } from './chipState';
import { accessColor, accessInk, effectiveCond, keyShort, keysOf, opensAttr, whoLabel } from './keys';
import SealIcon from './SealIcon.vue';

const props = withDefaults(
  defineProps<{
    label: string;
    description?: string;
    icon?: Component;
    needs?: AccessCond | AccessCond[] | null;
    asksForKey?: boolean;
    needsTag?: boolean;
    danger?: boolean;
    busy?: boolean;
    disabledReason?: string | null;
    traceId?: string;
  }>(),
  { description: undefined, icon: undefined, needs: undefined, asksForKey: false, needsTag: true, danger: false, busy: false, disabledReason: null, traceId: undefined },
);
const emit = defineEmits<{ click: [] }>();

const free = computed(() => props.needs === undefined);
/** The rules this action depends on are not read yet (or there is no tag). */
const unknown = computed(() => props.needs === null);
const allow = computed(() => (free.value ? 'free' : allowFor(props.needs)));
const cond = computed<AccessCond>(() => (free.value || props.needs === null ? FREE : effectiveCond(props.needs!)));
const keys = computed(() => (free.value || props.needs === null ? [] : keysOf(props.needs!)));

const blocked = computed<{ text: string; key: number | null } | null>(() => {
  if (props.needsTag && !present.value) return { text: 'Place a tag on the reader', key: null };
  if (allow.value === 'never') return { text: props.disabledReason ?? 'Nobody can do this any more', key: null };
  if (allow.value === 'unknown') return { text: 'Reading the rules…', key: null };
  if (allow.value === 'locked' && !props.asksForKey) {
    const k = keys.value;
    return { text: `Unlock ${k.map(keyShort).join(' or ')} to do this`, key: k[0] ?? null };
  }
  if (props.disabledReason) return { text: props.disabledReason, key: null };
  return null;
});
const enabled = computed(() => !blocked.value && !props.busy);
const lockText = computed(() => {
  if (unknown.value) return '…';
  if (free.value || cond.value === FREE) return 'Anyone';
  if (cond.value === NEVER) return 'Never';
  return whoLabel(props.needs!);
});
/** Enabled although the key is locked: the dialog asks for it. */
const asks = computed(() => props.asksForKey && allow.value === 'locked' && !blocked.value);
const open = computed(() => allow.value === 'free' || allow.value === 'unlocked');

/** Shows that key in the inspector, where it can be unlocked. */
function goUnlock(k: number) {
  select(`key:${k as KeyNo}`);
}

function press() {
  if (enabled.value) emit('click');
}
</script>

<template>
  <div
    class="action cx-dimmable"
    :class="{ danger: danger && enabled, off: !enabled }"
    :data-opens="free || unknown ? undefined : opensAttr(needs)"
    :data-trace="traceId"
    :style="{ '--hit-color': accessColor(cond) }"
  >
    <button type="button" class="act-btn" :disabled="!enabled" @click="press">
      <span class="ic" :class="{ danger }">
        <LoaderCircle v-if="busy" :size="15" class="spin" />
        <component :is="icon" v-else-if="icon" :size="15" />
      </span>
      <span class="min-w-0 flex-1 text-left">
        <span class="flex flex-wrap items-center gap-x-2 gap-y-1">
          <span class="line-clamp-2 min-w-0 flex-1 basis-[120px] text-[13px] font-semibold">{{ label }}</span>
          <span v-if="unknown" class="lock unknown" title="The rules are not read yet">
            <Lock :size="11" :stroke-width="2.6" /> …
          </span>
          <span v-else class="lock" :style="{ '--lc': accessColor(cond), color: accessInk(cond) }" :title="free ? 'No key needed' : `Needs ${lockText}`">
            <SealIcon v-if="cond === NEVER" :size="12" />
            <LockOpen v-else-if="open" :size="11" :stroke-width="2.6" />
            <Lock v-else :size="11" :stroke-width="2.6" />
            {{ lockText }}
          </span>
        </span>
        <span v-if="description" class="mt-0.5 block text-[11.5px] leading-snug text-muted">{{ description }}</span>
      </span>
    </button>
    <div v-if="blocked || asks" class="why">
      <button v-if="blocked && blocked.key !== null" type="button" class="unlock-link" :style="{ color: accessInk(blocked.key) }" @click="goUnlock(blocked.key)">
        {{ blocked.text }} →
      </button>
      <span v-else-if="blocked">{{ blocked.text }}</span>
      <span v-else>The dialog asks for {{ lockText }} itself, so you do not need to unlock it first.</span>
    </div>
  </div>
</template>

<style scoped>
.action {
  border-radius: 10px;
  border: 1px solid var(--c-border);
  background: var(--c-surface-2);
  overflow: hidden;
  transition: border-color 0.15s;
}
.action:hover:not(.off) {
  border-color: var(--c-border-strong);
}
.action.danger {
  border-color: color-mix(in srgb, var(--c-danger) 40%, transparent);
}
.act-btn {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  width: 100%;
  padding: 8px 10px;
  color: var(--c-fg);
  cursor: pointer;
  transition: background 0.15s;
}
.act-btn:hover:not(:disabled) {
  background: var(--c-surface-3);
}
.act-btn:disabled {
  cursor: not-allowed;
}
.off .act-btn {
  opacity: 0.6;
}
.ic {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 28px;
  height: 28px;
  flex-shrink: 0;
  border-radius: 8px;
  color: var(--c-muted);
  background: var(--c-surface-3);
}
.ic.danger {
  color: var(--c-danger);
  background: var(--c-danger-soft);
}
.lock {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  flex-shrink: 0;
  padding: 2px 7px;
  border-radius: 99px;
  font-size: 10.5px;
  font-weight: 650;
  white-space: nowrap;
  background: color-mix(in srgb, var(--lc) 13%, transparent);
  border: 1px solid color-mix(in srgb, var(--lc) 35%, transparent);
}
.lock.unknown {
  color: var(--c-muted);
  background: transparent;
  border: 1px dashed var(--region-border-hover);
}
.why {
  padding: 5px 10px 6px 48px;
  border-top: 1px solid var(--c-border);
  font-size: 11.5px;
  color: var(--c-subtle);
}
.unlock-link {
  font-size: 11.5px;
  font-weight: 650;
  text-align: left;
  cursor: pointer;
}
.unlock-link:hover {
  text-decoration: underline;
}
</style>
