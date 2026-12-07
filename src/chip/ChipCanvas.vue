<script setup lang="ts">
// The chip drawing: the board, the NFC antenna around the chip (the tag is an
// antenna and a chip), and the chip with its regions: Identity, SDM read counter,
// Files (three files with their access-right pads), Keys, Configuration. The
// copper traces between keys and pads (BoardTraces.vue) run in the gutter
// between the files and the keys column. Without a tag the chip is greyed out
// with "No tag"; without a reader, "No reader".
// Responsive from 1100 to 1800 px window width (the inspector takes the right side).
import { computed, onBeforeUnmount, onMounted, reactive, ref } from 'vue';
import { LoaderCircle, Plug, Usb } from '@lucide/vue';
import { app, connectReader, refreshReader } from '../state/app';
import AntennaCoil from './AntennaCoil.vue';
import IdentityRegion from './IdentityRegion.vue';
import CounterRegion from './CounterRegion.vue';
import MemoryRegion from './MemoryRegion.vue';
import KeyRing from './KeyRing.vue';
import ChipSettingsRegion from './ChipSettingsRegion.vue';
import Region from './Region.vue';
import BoardTraces from './BoardTraces.vue';
import { chip, present, select, summary } from './chipState';

const board = ref<HTMLElement | null>(null);
/** Size of the board (it grows with its content) and of the visible area around it. */
const size = reactive({ w: 0, h: 0, viewH: 0 });
let ro: ResizeObserver | null = null;
onMounted(() => {
  ro = new ResizeObserver(() => {
    if (!board.value) return;
    size.w = board.value.offsetWidth;
    size.h = board.value.offsetHeight;
    size.viewH = board.value.parentElement?.clientHeight ?? size.h;
  });
  if (board.value) {
    ro.observe(board.value);
    if (board.value.parentElement) ro.observe(board.value.parentElement);
  }
});
onBeforeUnmount(() => ro?.disconnect());

const readerState = computed<'none' | 'disconnected' | 'no-tag' | 'ready'>(() => {
  if (!app.reader?.readers.length) return 'none';
  if (!app.reader.connected) return 'disconnected';
  // A demo tag being swapped counts as there: no "Place a tag" card in between.
  return present.value || app.swapping ? 'ready' : 'no-tag';
});
/** Short window (the visible chip area, not the board, which grows with its content): tighter layout. */
const compact = computed(() => size.viewH > 0 && size.viewH < 760);
/** Room for the antenna around the die (less in a short window). */
const INSET = computed(() => (compact.value ? 32 : 44));
</script>

<template>
  <div ref="board" class="chip-board cx-board" :style="{ padding: INSET + 'px' }" @click.self="select(null)">
    <AntennaCoil v-if="size.w" :width="size.w" :height="size.h" :active="present" :wave="chip.wave" :inset="INSET" />

    <div class="die" :class="{ off: readerState !== 'ready', compact }" @click.self="select(null)">
      <div class="die-grid" @click.self="select(null)">
        <div class="row-top" @click.self="select(null)">
          <IdentityRegion :compact="compact" />
          <CounterRegion />
        </div>
        <div class="row-main" @click.self="select(null)">
          <MemoryRegion :compact="compact" data-col="files" />
          <div class="side" data-col="side" @click.self="select(null)">
            <Region caption="Keys" class="keys-region">
              <KeyRing />
            </Region>
            <ChipSettingsRegion />
          </div>
        </div>
      </div>
      <p class="die-mark cx-etched">NTAG 424 DNA</p>
    </div>

    <BoardTraces :board="board" :width="size.w" :height="size.h" />

    <Transition name="fade">
      <div v-if="readerState === 'ready' && (summary.loading || app.swapping)" class="reading"><LoaderCircle :size="13" class="spin" /> Reading…</div>
    </Transition>

    <!-- No reader / no tag -->
    <div v-if="readerState !== 'ready'" class="veil">
      <div class="veil-card">
        <template v-if="readerState === 'no-tag'">
          <div class="field" aria-hidden="true"><span /><span /><span /></div>
          <p class="text-[17px] font-semibold">No tag</p>
        </template>
        <template v-else-if="readerState === 'disconnected'">
          <div class="icon"><Usb :size="22" /></div>
          <p class="text-[17px] font-semibold">Reader not connected</p>
          <button type="button" class="btn btn-primary mt-4" @click="connectReader(null)"><Plug :size="14" /> Connect</button>
        </template>
        <template v-else>
          <div class="icon"><Usb :size="22" /></div>
          <p class="text-[17px] font-semibold">No reader</p>
          <button type="button" class="btn mt-4" @click="refreshReader">Refresh</button>
        </template>
      </div>
    </div>
  </div>
</template>

<style scoped>
.chip-board {
  position: relative;
  min-height: 100%;
  min-width: 0;
  display: flex;
  justify-content: center;
}
.die {
  position: relative;
  flex: 1;
  min-width: 0;
  max-width: 1240px;
  margin-inline: auto;
  display: flex;
  flex-direction: column;
  border-radius: 14px;
  border: 1px solid var(--die-border);
  background:
    linear-gradient(var(--die-grid) 1px, transparent 1px) 0 0 / 12px 12px,
    linear-gradient(90deg, var(--die-grid) 1px, transparent 1px) 0 0 / 12px 12px,
    var(--die-bg);
  transition: opacity 0.3s ease;
}
.die.off {
  opacity: 0.35;
  pointer-events: none;
}
.die-grid {
  --gutter: 50px;
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 14px;
  padding: 18px 20px 22px;
}
.die.compact .die-grid {
  gap: 10px;
  padding: 14px 16px 18px;
}
.die.compact .row-top,
.die.compact .row-main {
  row-gap: 10px;
}
.die.compact .side {
  gap: 10px;
}
.row-top {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 204px;
  gap: 14px var(--gutter);
}
/* The gutter between the files and the keys column carries one copper lane per key. */
.row-main {
  display: grid;
  align-items: start;
  grid-template-columns: minmax(0, 1fr) 204px;
  gap: 14px var(--gutter);
}
.side {
  display: flex;
  flex-direction: column;
  gap: 14px;
  min-width: 0;
}
.die-mark {
  position: absolute;
  right: 26px;
  bottom: 12px;
  font: 700 9.5px/1 var(--font-mono);
  letter-spacing: 0.3em;
  opacity: 0.6;
}
.reading {
  position: absolute;
  top: 14px;
  left: 50%;
  transform: translateX(-50%);
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 3px 10px;
  border-radius: 99px;
  font-size: 11.5px;
  color: var(--c-muted);
  background: var(--c-surface);
  border: 1px solid var(--c-border);
  z-index: 3;
}
.veil {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 4;
}
.veil-card {
  display: flex;
  flex-direction: column;
  align-items: center;
  text-align: center;
  padding: 26px 34px;
  border-radius: 18px;
  background: var(--c-surface);
  border: 1px solid var(--c-border);
  box-shadow: var(--shadow-pop);
}
.icon {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 46px;
  height: 46px;
  margin-bottom: 12px;
  border-radius: 14px;
  color: var(--c-muted);
  background: var(--c-surface-3);
}
.field {
  position: relative;
  width: 54px;
  height: 54px;
  margin-bottom: 12px;
}
.field span {
  position: absolute;
  inset: 0;
  border-radius: 99px;
  border: 2px solid var(--coil-hi);
  opacity: 0.8;
  transform: scale(0.35);
}
/* Static field rings (no running animation) */
.field span:nth-child(2) {
  opacity: 0.5;
  transform: scale(0.68);
}
.field span:nth-child(3) {
  opacity: 0.25;
  transform: scale(1);
}
.fade-enter-active,
.fade-leave-active {
  transition: opacity 0.25s;
}
.fade-enter-from,
.fade-leave-to {
  opacity: 0;
}
@media (min-width: 1560px) {
  .die-grid {
    gap: 18px;
    padding: 26px 30px 32px;
  }
  .row-main {
    grid-template-columns: minmax(0, 1fr) 236px;
    row-gap: 18px;
  }
  .row-top {
    grid-template-columns: minmax(0, 1fr) 236px;
    row-gap: 18px;
  }
}
</style>
