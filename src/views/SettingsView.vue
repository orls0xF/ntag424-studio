<script setup lang="ts">
// Settings drawer: UI preferences from state/settings.ts plus the theme.
import AccessPicker from '../chip/files/AccessPicker.vue';
import { settings } from '../state/settings';
import { theme, type Theme } from '../state/theme';
import type { CommMode } from '../lib/types';

const ACCESS = [0, 1, 2, 3, 4, 0xe, 0xf];
const REVEAL = [10, 20, 60, 0];
const AUTOLOCK = [1, 5, 15, 30, 60, 0];
const COMM: CommMode[] = ['plain', 'mac', 'full'];
const SDM_KEYS = [
  ['piccKey', 'PICCData key'],
  ['macKey', 'MAC key'],
  ['ctrRetKey', 'CtrRet key'],
] as const;
const RIGHTS = [
  ['read', 'Read'],
  ['write', 'Write'],
  ['readWrite', 'Read & write'],
  ['change', 'Change'],
] as const;
const setTheme = (t: Theme) => (theme.value = t);
</script>

<template>
  <div class="settings">
    <h3 class="info-title">Keys</h3>
    <label class="row"><span>Try the factory key on every key when a tag is placed (key 0 stays unlocked)</span><input v-model="settings.autoUnlockFactory" type="checkbox" class="checkbox" /></label>
    <label class="row"><span>Show key values</span><input v-model="settings.showKeyValues" type="checkbox" class="checkbox" /></label>
    <div class="row">
      <span>Hide revealed saved keys after</span>
      <div class="seg">
        <button v-for="s in REVEAL" :key="s" type="button" :aria-pressed="settings.revealSeconds === s" @click="settings.revealSeconds = s">{{ s ? `${s} s` : 'Never' }}</button>
      </div>
    </div>

    <h3 class="info-title">Key change</h3>
    <label class="row"><span>Verify a new key by unlocking with it</span><input v-model="settings.verifyKeyChange" type="checkbox" class="checkbox" /></label>

    <h3 class="info-title">Set up SDM defaults</h3>
    <label class="label" for="set-url">URL template</label>
    <input id="set-url" v-model="settings.sdm.url" class="input mono text-[12px]" placeholder="https://…{PICC}…{MAC}" spellcheck="false" />
    <div class="mt-2.5 grid grid-cols-3 gap-2">
      <div v-for="[k, l] in SDM_KEYS" :key="k">
        <label class="label" :for="`set-${k}`">{{ l }}</label>
        <AccessPicker :id="`set-${k}`" v-model="settings.sdm[k]" :choices="ACCESS" />
      </div>
    </div>
    <div class="mt-2 grid grid-cols-2 gap-2">
      <div v-for="[k, l] in RIGHTS" :key="k">
        <label class="label" :for="`set-${k}`">{{ l }}</label>
        <AccessPicker :id="`set-${k}`" v-model="settings.sdm[k]" :choices="ACCESS" />
      </div>
    </div>
    <div class="row">
      <span>Comm mode</span>
      <div class="seg">
        <button v-for="m in COMM" :key="m" type="button" :aria-pressed="settings.sdm.commMode === m" @click="settings.sdm.commMode = m">{{ m === 'plain' ? 'Plain' : m.toUpperCase() === 'MAC' ? 'MAC' : 'Full' }}</button>
      </div>
    </div>

    <h3 class="info-title">Reading</h3>
    <label class="row"><span>Read the SDM link inside the session</span><input v-model="settings.readInSession" type="checkbox" class="checkbox" /></label>

    <h3 class="info-title">Your keys</h3>
    <div class="row">
      <span>Auto-lock after</span>
      <div class="seg">
        <button v-for="m in AUTOLOCK" :key="m" type="button" :aria-pressed="settings.autoLockMinutes === m" @click="settings.autoLockMinutes = m">{{ m ? `${m}m` : 'Never' }}</button>
      </div>
    </div>

    <h3 class="info-title">Theme</h3>
    <div class="seg">
      <button type="button" :aria-pressed="theme === 'dark'" @click="setTheme('dark')">Dark</button>
      <button type="button" :aria-pressed="theme === 'light'" @click="setTheme('light')">Light</button>
    </div>
  </div>
</template>

<style scoped>
.settings {
  font-size: 12.5px;
}
.row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  min-height: 34px;
}
label.row {
  cursor: pointer;
}
</style>
