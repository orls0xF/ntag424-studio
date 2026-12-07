<script setup lang="ts">
// Identity inspector: what the chip is (product), its serial number (UID) with
// a copy button, whether that number is fixed or random, the genuine-chip
// check (NXP originality signature) with what it proves and what it does not,
// and the GetVersion details behind "Technical details".
import { computed, ref } from 'vue';
import { BadgeCheck, Eye, LoaderCircle, ScanLine, Shuffle, ShieldQuestion, ShieldX, Fingerprint, Check, X } from '@lucide/vue';
import * as api from '../../lib/api';
import { byteHex, spacedHex } from '../../lib/hex';
import { plainError } from '../../lib/plainErrors';
import { app, call, openTask } from '../../state/app';
import Explain from '../../components/Explain.vue';
import CopyButton from '../../components/CopyButton.vue';
import Disclosure from '../../views/tasks/read-write-check/Disclosure.vue';
import { activeKey, checkGenuine, holdTag, present, select, summary } from '../chipState';
import { configFacts } from '../chipConfig';
import ActionButton from '../ActionButton.vue';
import Section from './Section.vue';

const tag = computed(() => app.tag);
const v = computed(() => tag.value?.version ?? null);
const uidGroups = computed(() => summary.uid?.match(/.{2}/g) ?? null);
const random = computed(() => configFacts.value.randomId.state === 'on');
/** Serial number hidden by Random ID and not read with a key yet. */
const hidden = computed(() => summary.identified && !summary.uid);

/** Reading the real serial number (GetCardUID) works with any unlocked key; the master key is suggested. */
const anyKey = computed(() => activeKey.value ?? 0);

const uidBusy = ref(false);
const uidError = ref<string | null>(null);
async function readRealUid() {
  uidBusy.value = true;
  uidError.value = null;
  const gen = app.cardGeneration;
  try {
    const uid = await holdTag(() => call(() => api.tagGetCardUid()));
    if (gen === app.cardGeneration) app.realUid = uid;
  } catch (e) {
    uidError.value = plainError(e);
  } finally {
    uidBusy.value = false;
  }
}

const genuine = computed(() => (summary.checkingGenuine ? 'checking' : summary.genuine));

/** A byte with its plain meaning when known. */
function code(n: number, names: Record<number, string> = {}): string {
  const name = names[n];
  return name ? `${byteHex(n)} · ${name}` : byteHex(n);
}
const VENDOR: Record<number, string> = { 0x04: 'NXP' };
const HW_TYPE: Record<number, string> = { 0x04: 'NTAG' };
const SUBTYPE: Record<number, string> = { 0x02: '50 pF antenna', 0x08: '50 pF, tamper loop (TT)' };
const STORAGE: Record<number, string> = { 0x11: '256 to 512 bytes' };
const PROTOCOL: Record<number, string> = { 0x05: 'ISO/IEC 14443-2 and -3' };
</script>

<template>
  <div>
    <!-- Serial number -->
    <Section title="Serial number">
      <div class="plate">
        <template v-if="!present || !summary.identified">
          <p class="uid ghost">–– –– –– –– –– –– ––</p>
        </template>
        <template v-else-if="uidGroups">
          <div class="flex items-center gap-1">
            <p class="uid cx-etched min-w-0 flex-1">
              <span v-for="(g, i) in uidGroups" :key="i" class="grp">{{ g }}</span>
            </p>
            <CopyButton :value="summary.uid ?? ''" label="Copy the serial number" />
          </div>
        </template>
        <p v-else class="uid cx-etched hidden-uid">Hidden</p>
        <p class="mt-1 text-[12px] text-muted">
          <span class="font-medium text-fg">{{ summary.productName ?? 'NTAG 424 DNA' }}</span>
          <template v-if="v"> · made in week {{ v.productionWeek }} of {{ v.productionYear }}</template>
        </p>
      </div>

      <!-- Fixed or random -->
      <div class="mt-3 flex gap-2.5 text-[12.5px]">
        <span class="mode-ic" :class="random ? 'is-rand' : 'is-fixed'">
          <Shuffle v-if="random" :size="14" />
          <Fingerprint v-else :size="14" />
        </span>
        <div class="min-w-0">
          <p class="font-semibold">
            <template v-if="!present || !summary.identified">Fixed or random</template>
            <template v-else-if="random"><Explain term="random UID">Random serial number</Explain></template>
            <template v-else><Explain term="UID">Fixed serial number</Explain></template>
          </p>
          <p v-if="!present || !summary.identified" class="text-muted">Place a tag on the reader to see its number.</p>
          <p v-else-if="configFacts.randomIdPending" class="text-muted">
            Random ID was just turned on. From the next time the tag is placed on the reader, phones see a new made-up number at every tap.
          </p>
          <p v-else-if="random" class="text-muted">
            Phones see a new made-up number at every tap, so nobody can follow the tag around. The real number is still inside, and only someone with a
            key can read it. This can never be turned off.
          </p>
          <p v-else class="text-muted">
            Every phone that taps the tag sees this same number, so it could be used to follow the tag around. It is written at the factory and can
            never change.
          </p>
          <button type="button" class="link mt-1" @click="select('settings')">See Random ID in chip settings →</button>
        </div>
      </div>

      <div v-if="hidden" class="mt-3">
        <ActionButton
          label="Show the real serial number"
          :description="'Any unlocked key can read it. Changes nothing.'"
          :icon="Eye"
          :needs="anyKey"
          :busy="uidBusy"
          @click="readRealUid"
        />
        <p v-if="uidError" class="mt-1.5 text-[12px] text-danger">{{ uidError }}</p>
      </div>
      <p v-else-if="random && app.realUid && summary.uid" class="mt-2 text-[12px] text-subtle">This is the real number, read with a key. Phones see a random one.</p>
    </Section>

    <!-- Genuine -->
    <Section title="Genuine NXP chip">
      <div class="verdict" :class="genuine">
        <div v-if="genuine === 'yes'" class="holo" aria-hidden="true">
          <BadgeCheck :size="30" :stroke-width="2.2" />
          <span class="holo-text">GENUINE<br />NXP</span>
        </div>
        <div v-else class="seal" :class="genuine" aria-hidden="true">
          <LoaderCircle v-if="genuine === 'checking'" :size="26" class="spin" />
          <ShieldX v-else-if="genuine === 'no'" :size="28" />
          <ShieldQuestion v-else :size="28" />
        </div>
        <div class="min-w-0 flex-1 text-[12.5px]">
          <p class="text-[13.5px] font-semibold">
            <template v-if="genuine === 'yes'">Yes, a real NXP chip</template>
            <template v-else-if="genuine === 'no'">The signature does not match</template>
            <template v-else-if="genuine === 'checking'">Checking…</template>
            <template v-else>Not checked yet</template>
          </p>
          <p class="mt-0.5 text-muted">
            <template v-if="genuine === 'yes'">NXP, the maker, signed this chip’s serial number at the factory, and the signature checks out.</template>
            <template v-else-if="genuine === 'no'">This chip’s signature was not made by NXP for this serial number. It may be a copy or a fake.</template>
            <template v-else-if="genuine === 'checking'">Reading the chip’s signature.</template>
            <template v-else-if="summary.genuineNote">{{ summary.genuineNote }}</template>
            <template v-else>Every real chip carries a <Explain term="genuine NXP chip">signature from NXP</Explain>. The check reads it and changes nothing.</template>
          </p>
        </div>
      </div>

      <div class="mt-3">
        <ActionButton
          label="Check it is genuine"
          :description="summary.uidRandom ? 'This tag hides its serial number, so a key must be unlocked. Changes nothing.' : 'Reads the NXP signature. No key needed, changes nothing.'"
          :icon="BadgeCheck"
          :needs="summary.uidRandom ? anyKey : undefined"
          :busy="summary.checkingGenuine"
          trace-id="identity:genuine"
          @click="checkGenuine()"
        />
      </div>

      <div class="mt-4 grid gap-3 text-[12px]">
        <div>
          <p class="mb-1 font-semibold">What it proves</p>
          <ul class="space-y-1 text-muted">
            <li class="pt"><Check :size="13" class="ok" /> NXP made a chip with this serial number.</li>
            <li class="pt"><Check :size="13" class="ok" /> The number was not invented or changed afterwards.</li>
          </ul>
        </div>
        <div>
          <p class="mb-1 font-semibold">What it does not prove</p>
          <ul class="space-y-1 text-muted">
            <li class="pt"><X :size="13" class="no" /> That this is the same physical chip. The signature never changes, so a clever copy could replay it.</li>
            <li class="pt"><X :size="13" class="no" /> That the link or data on it are yours, or unchanged.</li>
            <li class="pt"><X :size="13" class="no" /> Anything about its keys or who owns it.</li>
          </ul>
          <p class="mt-2 text-subtle">
            To prove a real tap from this very chip, use a <Explain term="secure link">secure link</Explain>: its code changes at every tap and only the
            chip can make it.
          </p>
        </div>
      </div>
    </Section>

    <!-- Technical details -->
    <Section title="More">
      <ActionButton label="Is my tag safe? (summary)" description="Everything about this tag in plain words, and what to fix." :icon="ScanLine" @click="openTask('read')" />
      <div class="mt-3">
        <Disclosure label="Show technical details">
          <p v-if="!v" class="text-[12px] text-muted">Place a tag on the reader to see its details.</p>
          <template v-else>
            <p class="mb-2 text-[12px] text-muted">What the chip answers to GetVersion, the command that asks it what it is.</p>
            <dl class="tech">
              <dt>Maker</dt>
              <dd>{{ code(v.vendorId, VENDOR) }}</dd>
              <dt>Product</dt>
              <dd>{{ v.productName }}</dd>
              <dt>Chip type</dt>
              <dd>{{ code(v.hwType, HW_TYPE) }}</dd>
              <dt>Subtype</dt>
              <dd>{{ code(v.hwSubType, SUBTYPE) }}</dd>
              <dt>Hardware</dt>
              <dd>version {{ v.hwMajor }}.{{ v.hwMinor }}</dd>
              <dt>Software</dt>
              <dd>version {{ v.swMajor }}.{{ v.swMinor }} · type {{ byteHex(v.swType) }}/{{ byteHex(v.swSubType) }}</dd>
              <dt>Memory</dt>
              <dd>{{ code(v.hwStorageSize, STORAGE) }}</dd>
              <dt>Radio</dt>
              <dd>{{ code(v.hwProtocol, PROTOCOL) }}</dd>
              <dt>Made</dt>
              <dd>week {{ v.productionWeek }}, {{ v.productionYear }}</dd>
              <dt>Batch</dt>
              <dd class="mono">{{ spacedHex(v.batchNo) }}</dd>
              <dt>Fab key</dt>
              <dd class="mono">{{ byteHex(v.fabKey) }}</dd>
              <dt>Number in GetVersion</dt>
              <dd class="mono">{{ v.uid ? spacedHex(v.uid) : 'zeros (hidden by Random ID)' }}</dd>
              <dt>Number seen by phones</dt>
              <dd class="mono">{{ tag ? spacedHex(tag.anticollisionUid) : '–' }}</dd>
              <dt><Explain title="ATS" text="Answer To Select: the first bytes the chip sends when a reader starts talking to it.">ATS</Explain></dt>
              <dd class="mono">{{ tag?.ats ? spacedHex(tag.ats) : '–' }}</dd>
            </dl>
            <div class="mt-3">
              <div class="flex items-center justify-between">
                <span class="section-label">Raw answer</span>
                <CopyButton :value="v.raw" label="Copy the raw answer" />
              </div>
              <p class="hex mt-1 rounded-lg bg-surface-2 p-2.5 text-muted">{{ spacedHex(v.raw) }}</p>
            </div>
          </template>
        </Disclosure>
      </div>
    </Section>
  </div>
</template>

<style scoped>
.plate {
  padding: 12px 14px;
  border-radius: 12px;
  border: 1px solid var(--region-border);
  background:
    linear-gradient(180deg, color-mix(in srgb, var(--etch) 6%, transparent), transparent 70%),
    var(--drawer-inset);
}
.uid {
  font: 600 20px/1.3 var(--font-mono);
  letter-spacing: 0.08em;
  white-space: nowrap;
  overflow: hidden;
}
.uid .grp + .grp {
  margin-left: 0.42em;
}
.uid.ghost {
  color: var(--c-subtle);
  opacity: 0.6;
}
.hidden-uid {
  letter-spacing: 0.04em;
}
.mode-ic {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  flex-shrink: 0;
  border-radius: 8px;
}
.mode-ic.is-fixed {
  color: var(--c-muted);
  background: var(--c-surface-3);
}
.mode-ic.is-rand {
  color: var(--c-warn);
  background: var(--c-warn-soft);
}
.link {
  font-size: 12px;
  font-weight: 600;
  color: var(--c-accent);
  cursor: pointer;
}
.link:hover {
  text-decoration: underline;
}

.verdict {
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 12px;
  border-radius: 12px;
  border: 1px solid var(--region-border);
  background: var(--drawer-inset);
}
.verdict.yes {
  border-color: color-mix(in srgb, #b48cff 40%, transparent);
}
.verdict.no {
  border-color: color-mix(in srgb, var(--access-never) 45%, transparent);
  background: color-mix(in srgb, var(--access-never) 7%, var(--drawer-inset));
}
.seal {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 64px;
  height: 64px;
  flex-shrink: 0;
  border-radius: 50%;
  color: var(--c-subtle);
  border: 1.5px dashed var(--region-border-hover);
}
.seal.no {
  color: var(--access-never-ink);
  border: 1.5px solid color-mix(in srgb, var(--access-never) 55%, transparent);
  background: color-mix(in srgb, var(--access-never) 10%, transparent);
}
.seal.checking {
  color: var(--c-accent);
}

/* Holographic seal: a foil disc with a turning rainbow and a sheen. */
.holo {
  position: relative;
  isolation: isolate;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 1px;
  width: 64px;
  height: 64px;
  flex-shrink: 0;
  border-radius: 50%;
  color: #1b1530;
  box-shadow:
    0 0 0 1px rgb(255 255 255 / 0.55),
    0 6px 22px -6px rgb(180 140 255 / 0.7);
  overflow: hidden;
}
.holo::before {
  content: '';
  position: absolute;
  inset: -10%;
  z-index: -2;
  background: conic-gradient(from 0deg, #ffd6f5, #c8f7ff, #fff6c2, #d9c6ff, #b9ffe1, #ffd6f5);
  animation: holo-spin 9s linear infinite;
}
.holo::after {
  content: '';
  position: absolute;
  inset: 0;
  z-index: -1;
  border-radius: 50%;
  box-shadow: 0 0 0 3px rgb(255 255 255 / 0.35) inset;
  background: linear-gradient(110deg, transparent 30%, rgb(255 255 255 / 0.75) 48%, transparent 62%);
  background-size: 260% 100%;
  animation: holo-sheen 3.4s ease-in-out infinite;
}
.holo-text {
  font-size: 8.5px;
  font-weight: 800;
  line-height: 1.05;
  letter-spacing: 0.08em;
  text-align: center;
}
@keyframes holo-spin {
  to {
    transform: rotate(360deg);
  }
}
@keyframes holo-sheen {
  0% {
    background-position: 130% 0;
  }
  60%,
  100% {
    background-position: -120% 0;
  }
}
@media (prefers-reduced-motion: reduce) {
  .holo::before,
  .holo::after {
    animation: none;
  }
}

.pt {
  display: flex;
  gap: 6px;
  align-items: flex-start;
}
.pt > svg {
  margin-top: 2px;
  flex-shrink: 0;
}
.pt .ok {
  color: var(--access-free-ink);
}
.pt .no {
  color: var(--access-never-ink);
}

.tech {
  display: grid;
  grid-template-columns: max-content 1fr;
  gap: 5px 14px;
  font-size: 12px;
}
.tech dt {
  color: var(--c-muted);
}
.tech dd {
  min-width: 0;
  overflow-wrap: anywhere;
}
</style>
