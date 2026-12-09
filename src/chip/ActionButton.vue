<script setup lang="ts">
// An action in the ACTIONS zone of the inspector: a real button (border, fill,
// hover, pointer). It is enabled only when the key it needs is unlocked (or
// anyone may do it). An action that uses a key shows that key at the right as
// the KEYS panel draws it (KeyMark), faded while the button is disabled; Never
// shows the red seal. Why it is disabled is in its tooltip (docs/DESIGN.md).
// `edit` draws it as an editable value instead (input look: border,
// recessed fill, pencil at the right). An action that opens a guided dialog
// which asks for the key itself stays enabled. When the needed key is locked but
// its value is known in this window (factory accepted, typed, replaced), the
// button stays enabled and unlocks that key first. It takes part in the key traces.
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
import { computed, ref, type Component } from 'vue';
import { LoaderCircle, Pencil } from '@lucide/vue';
import type { AccessCond, KeyRef } from '../lib/types';
import { reopenRef } from '../state/knownKeys';
import { toast } from '../state/toasts';
import { FREE, NEVER } from '../lib/fileSettings';
import { allowFor, keyStates, present, unlock } from './chipState';
import { accessColor, accessInk, effectiveCond, keyShort, keysOf, opensAttr, whoLabel } from './keys';
import SealIcon from './SealIcon.vue';
import KeyMark from './KeyMark.vue';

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

/** How key `k` opens with nothing asked (its known value, or how it was unlocked before), or null. */
function knownRef(k: number): KeyRef | null {
  return reopenRef(k) ?? (keyStates.value[k] === 'factory' ? { kind: 'default' } : null);
}
/** Locked, but a needed key is known: unlocked on press, nothing asked. */
const autoKey = computed(() => {
  if (allow.value !== 'locked' || props.asksForKey) return null;
  for (const k of keys.value) {
    const ref = knownRef(k);
    if (ref) return { keyNo: k, ref };
  }
  return null;
});
const unlocking = ref(false);

/** Why it is disabled (tooltip only), or null. */
const blocked = computed<string | null>(() => {
  if (props.needsTag && !present.value) return 'No tag';
  if (allow.value === 'never') return props.disabledReason ?? 'Never';
  if (allow.value === 'unknown') return 'Reading rules…';
  if (allow.value === 'locked' && !props.asksForKey && !autoKey.value) return `Needs ${keys.value.map(keyShort).join(' or ')}`;
  if (props.disabledReason) return props.disabledReason;
  return null;
});
const enabled = computed(() => !blocked.value && !props.busy && !unlocking.value);

async function press() {
  if (!enabled.value) return;
  const auto = autoKey.value;
  if (auto) {
    unlocking.value = true;
    try {
      const r = await unlock(auto.keyNo, auto.ref);
      if (!r.ok) {
        toast('error', `${keyShort(auto.keyNo)} not unlocked`, r.message);
        return;
      }
    } finally {
      unlocking.value = false;
    }
  }
  emit('click');
}
/** Which mark sits at the right: the Never seal, the key(s) it uses, or nothing (free, or rules not read yet). */
const mark = computed<'seal' | 'keys' | null>(() => {
  if (!props.needsTag || unknown.value || free.value || cond.value === FREE) return null;
  if (cond.value === NEVER) return enabled.value ? null : 'seal';
  return keys.value.length ? 'keys' : null;
});
const tip = computed(() => {
  if (blocked.value) return blocked.value;
  if (autoKey.value) return `${whoLabel(props.needs!)} · unlocks it (known)`;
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
    @click="press"
  >
    <LoaderCircle v-if="busy || unlocking" :size="14" class="spin ic" />
    <component :is="icon" v-else-if="icon && !edit" :size="14" class="ic" />
    <span class="lbl">{{ label }}</span>
    <span v-if="mark" class="mk" aria-hidden="true">
      <SealIcon v-if="mark === 'seal'" :size="12" />
      <template v-else><KeyMark v-for="k in keys" :key="k" :key-no="k" :length="24" :faded="!enabled" /></template>
    </span>
    <Pencil v-if="edit && enabled" :size="13" class="pen" aria-hidden="true" />
  </button>
</template>

<style scoped>
/* Action: a real button. */
.act {
  display: flex;
  align-items: center;
  gap: 6px;
  width: 100%;
  min-width: 0;
  height: 32px;
  padding: 0 8px;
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
  align-items: center;
  gap: 4px;
  flex-shrink: 0;
  color: var(--mk);
}
</style>
