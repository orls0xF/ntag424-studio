<script setup lang="ts">
// An action in the ACTIONS zone of the inspector: a real button (border, fill,
// hover, pointer). It is enabled only when the key it needs is unlocked (or
// anyone may do it). When it is not available it is a disabled button with a
// small padlock in the colour of the key it needs (a red seal for Never, a grey
// padlock while the rules are not read); the reason is only in its tooltip.
// A padlock means "unavailable", so it is never drawn on an enabled button: an
// enabled action that uses a key shows only a small dot in that key's colour. `edit` draws it as an editable value instead (input look: border,
// recessed fill, pencil at the right). An action that opens a guided dialog
// which asks for the key itself stays enabled. It takes part in the key traces.
//
// Props
//   label:            string                 one or two words
//   icon?:            Component              lucide icon
//   needs?:           AccessCond | AccessCond[] | null
//                     what allows it (any of them); omitted = no key needed;
//                     null = the rules are not known yet (never treated as free)
//   asksForKey?:      boolean   opens a guided task that asks for the key itself:
//                               enabled even while the key is locked (default false)
//   needsTag?:        boolean   needs a tag on the reader (default true)
//   danger?:          boolean   red, for irreversible actions (default false)
//   edit?:            boolean   looks like an editable value (default false)
//   pressed?:         boolean   its editor is open (default false)
//   busy?:            boolean   spinner, disabled (default false)
//   disabledReason?:  string | null   disables it with this reason (tooltip; checked after the key rules)
//   traceId?:         string    data-trace id (default: none)
// Events
//   click   the action was pressed (only when enabled)
import { computed, type Component } from 'vue';
import { LoaderCircle, Lock, Pencil } from '@lucide/vue';
import type { AccessCond } from '../lib/types';
import { FREE, NEVER } from '../lib/fileSettings';
import { allowFor, present } from './chipState';
import { accessColor, accessInk, effectiveCond, keyShort, keysOf, opensAttr, whoLabel } from './keys';
import SealIcon from './SealIcon.vue';

const props = withDefaults(
  defineProps<{
    label: string;
    icon?: Component;
    needs?: AccessCond | AccessCond[] | null;
    asksForKey?: boolean;
    needsTag?: boolean;
    danger?: boolean;
    edit?: boolean;
    pressed?: boolean;
    busy?: boolean;
    disabledReason?: string | null;
    traceId?: string;
  }>(),
  { icon: undefined, needs: undefined, asksForKey: false, needsTag: true, danger: false, edit: false, pressed: false, busy: false, disabledReason: null, traceId: undefined },
);
const emit = defineEmits<{ click: [] }>();

const free = computed(() => props.needs === undefined);
const unknown = computed(() => props.needs === null);
const allow = computed(() => (free.value ? 'free' : allowFor(props.needs)));
const cond = computed<AccessCond>(() => (free.value || props.needs === null ? FREE : effectiveCond(props.needs!)));
const keys = computed(() => (free.value || props.needs === null ? [] : keysOf(props.needs!)));

/** Why it is disabled (tooltip only), or null. */
const blocked = computed<string | null>(() => {
  if (props.needsTag && !present.value) return 'No tag';
  if (allow.value === 'never') return props.disabledReason ?? 'Never';
  if (allow.value === 'unknown') return 'Reading rules…';
  if (allow.value === 'locked' && !props.asksForKey) return `Needs ${keys.value.map(keyShort).join(' or ')}`;
  if (props.disabledReason) return props.disabledReason;
  return null;
});
const enabled = computed(() => !blocked.value && !props.busy);
/** Which mark sits at the right: disabled, a padlock in the key's colour (or the Never seal); enabled, a key-coloured dot; or nothing. */
const mark = computed<'seal' | 'lock' | 'dot' | 'unknown' | null>(() => {
  if (!props.needsTag) return null;
  if (!enabled.value) {
    if (unknown.value) return 'unknown';
    if (free.value || cond.value === FREE) return null;
    return cond.value === NEVER ? 'seal' : 'lock';
  }
  if (unknown.value || free.value || cond.value === FREE || cond.value === NEVER) return null;
  return 'dot';
});
const tip = computed(() => {
  if (blocked.value) return blocked.value;
  if (!free.value && !unknown.value && cond.value !== FREE) return whoLabel(props.needs!);
  return undefined;
});
</script>

<template>
  <button
    type="button"
    class="act cx-dimmable"
    :class="{ danger, edit, pressed }"
    :disabled="!enabled"
    :aria-pressed="edit ? pressed : undefined"
    :title="tip"
    :aria-description="tip"
    :data-opens="free || unknown ? undefined : opensAttr(needs)"
    :data-trace="traceId"
    :style="{ '--hit-color': accessColor(cond), '--mk': accessInk(cond) }"
    @click="enabled && emit('click')"
  >
    <LoaderCircle v-if="busy" :size="14" class="spin ic" />
    <component :is="icon" v-else-if="icon && !edit" :size="14" class="ic" />
    <span class="lbl">{{ label }}</span>
    <span v-if="mark" class="mk" :class="mark" aria-hidden="true">
      <SealIcon v-if="mark === 'seal'" :size="12" />
      <span v-else-if="mark === 'dot'" class="dot" />
      <Lock v-else :size="12" :stroke-width="2.6" />
    </span>
    <Pencil v-if="edit && enabled" :size="13" class="pen" aria-hidden="true" />
  </button>
</template>

<style scoped>
/* Action: a real button. */
.act {
  display: flex;
  align-items: center;
  gap: 7px;
  width: 100%;
  min-width: 0;
  height: 32px;
  padding: 0 9px;
  border-radius: 8px;
  border: 1px solid var(--c-border-strong);
  background: var(--c-surface-3);
  font-size: 12.5px;
  font-weight: 600;
  color: var(--c-fg);
  text-align: left;
  cursor: pointer;
  transition: background-color 0.12s, border-color 0.12s;
}
.act:hover:not(:disabled) {
  border-color: color-mix(in srgb, var(--c-fg) 35%, transparent);
  background: color-mix(in srgb, var(--c-fg) 9%, var(--c-surface-3));
}
.act:disabled {
  cursor: not-allowed;
  background: transparent;
  border-color: var(--c-border);
}
.act:disabled .lbl,
.act:disabled .ic {
  opacity: 0.5;
}
.ic {
  flex-shrink: 0;
  color: var(--c-muted);
}
.lbl {
  min-width: 0;
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.act.danger {
  color: var(--c-danger);
  border-color: color-mix(in srgb, var(--c-danger) 45%, transparent);
  background: var(--c-danger-soft);
}
.act.danger .ic {
  color: var(--c-danger);
}
.act.danger:hover:not(:disabled) {
  border-color: var(--c-danger);
  background: color-mix(in srgb, var(--c-danger) 18%, var(--c-surface));
}
.act.danger:disabled {
  background: transparent;
  border-color: color-mix(in srgb, var(--c-danger) 25%, transparent);
}
/* Editable value: input look (recessed fill, thin border, pencil at the right). */
.act.edit {
  font-weight: 500;
  background: var(--c-surface);
  border-color: var(--c-border-strong);
  cursor: text;
}
.act.edit:hover:not(:disabled) {
  background: var(--c-surface);
  border-color: var(--c-accent);
}
.act.edit.pressed {
  border-color: var(--c-accent);
  box-shadow: 0 0 0 2px var(--c-ring);
}
.act.edit:disabled {
  cursor: not-allowed;
  background: transparent;
}
.pen {
  flex-shrink: 0;
  color: var(--c-muted);
}
.mk {
  display: inline-flex;
  flex-shrink: 0;
  color: var(--mk);
}
.mk.unknown {
  color: var(--c-subtle);
}
.dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--hit-color);
}
</style>
