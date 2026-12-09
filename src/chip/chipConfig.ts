// Chip settings (SetConfiguration): what is known about Random ID, LRP mode and
// the failed-try counter of the tag on the reader, and the three changes.
//
// The tag tells only part of this: Random ID shows from the outside, LRP is
// told by any accepted key, and the failed-try counter can
// never be read back. What this app itself set on a tag (in this run) is
// remembered here, per tag, so the chip can show it.
//
//   configFacts.value      { randomId, lrp, failedCtr } for the tag on the reader (see ConfigFacts)
//   setRandomId(phrase)    turn Random ID on (irreversible; CONFIRM.randomId)
//   enableLrp(phrase)      turn LRP mode on (irreversible; CONFIRM.lrp)
//   setFailedCtr(opts, phrase)  failed-try counter (reversible; CONFIRM.keyLockout when risky)
//   failedCtrRisky(opts)   true when the backend asks for CONFIRM.keyLockout
//   ttFacts.value          Tag Tamper (TagTamper only): on/off and who may read the loop (TTStatusKey)
//   setTagTamper(enable, key, phrase)  SetConfiguration 07h (enable is irreversible; CONFIRM.tagTamper)
// Each change needs the master key (key 0) unlocked, runs inside holdTag (no
// automatic re-read in between) and never throws: it returns { ok } or a plain message.

import { computed, reactive } from 'vue';
import * as api from '../lib/api';
import type { AccessCond } from '../lib/types';
import { FREE, NEVER } from '../lib/fileSettings';
import { plainError } from '../lib/plainErrors';
import { app, call, tagUid } from '../state/app';
import { toast } from '../state/toasts';
import { holdTag, summary } from './chipState';

/** Failed-try counter settings, as sent to the tag. */
export interface FailedCtr {
  enabled: boolean;
  /** Wrong tries before a key is blocked (1..65535). */
  limit: number;
  /** How much each accepted key takes off the count (0..65535). */
  decrement: number;
}

/** Factory values of the failed-try counter (NXP datasheet). */
export const FAILED_CTR_FACTORY: FailedCtr = { enabled: true, limit: 1000, decrement: 10 };

/** What this app set on one tag in this run. */
interface Learned {
  randomId?: boolean;
  lrp?: boolean;
  failedCtr?: FailedCtr;
  /** Tag Tamper turned on from here. */
  tt?: boolean;
  /** TTStatusKey set from here. */
  ttKey?: AccessCond;
}
const learned = reactive(new Map<string, Learned>());

/** The tag on the reader, as a key of `learned`: its serial number, or (hidden by Random ID) this reader session. */
const tagKey = computed(() => tagUid.value ?? `gen:${app.cardGeneration}`);

/** Forgets what this app set (the demo swaps the simulated tag for a fresh one with the same serial number). */
export function forgetConfigFacts(): void {
  learned.clear();
}

function remember(patch: Learned): void {
  const k = tagKey.value;
  learned.set(k, { ...(learned.get(k) ?? {}), ...patch });
}

/** How one setting stands: 'on' / 'off' / 'unknown', and whether this app set it (in this run). */
export interface Fact {
  state: 'on' | 'off' | 'unknown';
  /** True when the value comes from a change made from this app. */
  setHere: boolean;
}

/** What is known about the chip settings of the tag on the reader. */
export interface ConfigFacts {
  randomId: Fact;
  /** True when Random ID was turned on from here but the tag still shows its fixed serial number (until it is placed again). */
  randomIdPending: boolean;
  lrp: Fact;
  /** Values set from this app, or null when not known (the tag never tells). */
  failedCtr: FailedCtr | null;
}

export const configFacts = computed<ConfigFacts>(() => {
  const l = summary.present ? (learned.get(tagKey.value) ?? {}) : {};
  const ridSeen = summary.present && summary.identified && summary.uidRandom;
  const randomId: Fact = !summary.present || !summary.identified ? { state: 'unknown', setHere: false } : ridSeen || l.randomId ? { state: 'on', setHere: !ridSeen } : { state: 'off', setHere: false };
  const lrp: Fact = l.lrp ? { state: 'on', setHere: true } : summary.cryptoMode ? { state: summary.cryptoMode === 'lrp' ? 'on' : 'off', setHere: false } : { state: 'unknown', setHere: false };
  return { randomId, randomIdPending: !!l.randomId && !ridSeen, lrp, failedCtr: l.failedCtr ?? null };
});

/** Tag Tamper on the tag on the reader (NT4H2421Tx §10): the tag never reports TTStatusKey, so it is told by GetTTStatus answers or by a change made here. */
export interface TtFacts {
  state: 'on' | 'off' | 'unknown';
  /** Who may read the loop (GetTTStatus): a key, Anyone (E), Never (F); null = not known. */
  readCond: AccessCond | null;
}

export const ttFacts = computed<TtFacts>(() => {
  const l = summary.present ? (learned.get(tagKey.value) ?? {}) : {};
  const t = summary.tt;
  // 'I' = feature off; a refusal (no access / needs a key) only happens once TTStatusKey was set.
  const state: TtFacts['state'] = t ? (t.perm === 'invalid' && t.curr === 'invalid' && !l.tt ? 'off' : 'on') : l.tt || summary.ttSw === 0x919d || summary.ttSw === 0x91ae ? 'on' : 'unknown';
  const readCond = l.ttKey ?? (t && summary.ttWith === 'free' ? FREE : summary.ttSw === 0x919d ? NEVER : null);
  return { state, readCond };
});

/** Result of a change. */
export type ConfigResult = { ok: true } | { ok: false; message: string };

async function change(fn: () => Promise<void>): Promise<ConfigResult> {
  try {
    await holdTag(() => call(fn));
    return { ok: true };
  } catch (e) {
    const message = plainError(e);
    // Also as a toast: the inline message is lost if the inspector is closed meanwhile.
    toast('error', 'Configuration unchanged', message);
    return { ok: false, message };
  }
}

/** Turns Random ID on, for ever. `phrase` must be CONFIRM.randomId (checked again by the backend). */
export async function setRandomId(phrase: string): Promise<ConfigResult> {
  const r = await change(() => api.configSetRandomId(api.ackFor(phrase)));
  if (r.ok) remember({ randomId: true });
  return r;
}

/** Turns LRP mode on, for ever. `phrase` must be CONFIRM.lrp (checked again by the backend). */
export async function enableLrp(phrase: string): Promise<ConfigResult> {
  const key = tagKey.value;
  const r = await change(() => api.configEnableLrp(api.ackFor(phrase)));
  if (r.ok) learned.set(key, { ...(learned.get(key) ?? {}), lrp: true });
  return r;
}

/** Generic SetConfiguration (option byte + data hex). `phrase` is sent as its Ack when given. */
export async function setOption(option: number, dataHex: string, phrase: string | null): Promise<ConfigResult> {
  const data = dataHex.replace(/\s+/g, '').toUpperCase();
  const r = await change(() => api.configSet(option, data, api.ackFor(phrase)));
  if (r.ok && option === 0x00 && parseInt(data.slice(0, 2) || '0', 16) & 0x02) remember({ randomId: true });
  if (r.ok && option === 0x07 && data.length === 4) {
    const b0 = parseInt(data.slice(0, 2), 16);
    remember({ ttKey: parseInt(data.slice(2, 4), 16), ...(b0 & 1 ? { tt: true } : {}) });
  }
  if (r.ok && option === 0x05 && parseInt(data.slice(8, 10) || '0', 16) & 0x02) learned.set(tagKey.value, { ...(learned.get(tagKey.value) ?? {}), lrp: true });
  return r;
}

/** SetConfiguration 07h: `enable` turns Tag Tamper on for good (`phrase` must be CONFIRM.tagTamper); `key` is TTStatusKey. */
export async function setTagTamper(enable: boolean, key: AccessCond, phrase: string | null): Promise<ConfigResult> {
  const r = await change(() => api.configTagTamper(enable, key, enable ? api.ackFor(phrase) : []));
  if (r.ok) remember(enable ? { tt: true, ttKey: key } : { ttKey: key });
  return r;
}

/** Same rule as the backend: a limit under 10 or no decrement can block the master key for good. */
export function failedCtrRisky(c: FailedCtr): boolean {
  return c.enabled && (c.limit < 10 || c.decrement === 0);
}

/** Sets the failed-try counter. `phrase` (CONFIRM.keyLockout) is sent only when the settings are risky. */
export async function setFailedCtr(c: FailedCtr, phrase: string | null): Promise<ConfigResult> {
  const r = await change(() => api.configFailedCtr(c.enabled, c.limit, c.decrement, failedCtrRisky(c) ? api.ackFor(phrase) : []));
  if (r.ok) remember({ failedCtr: { ...c } });
  return r;
}
