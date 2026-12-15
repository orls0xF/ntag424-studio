// Light/dark theme. Dark is the default; the choice is persisted.

import { ref, watch } from 'vue';
import { loadPref, prefKey, savePref } from './storage';

/** Available colour themes. */
export type Theme = 'dark' | 'light';

/** Current theme (reactive). */
export const theme = ref<Theme>(loadPref('theme') === 'light' ? 'light' : 'dark');

function apply(t: Theme) {
  document.documentElement.classList.toggle('dark', t === 'dark');
}

/** Applies the stored theme and keeps the document class in sync. */
export function initTheme(): void {
  apply(theme.value);
  watch(theme, (t) => {
    apply(t);
    savePref('theme', t);
  });
  // Changed in the Settings window: follow it here.
  window.addEventListener('storage', (e) => {
    if (e.key === prefKey('theme')) theme.value = e.newValue === 'light' ? 'light' : 'dark';
  });
}

/** Switches between dark and light. */
export function toggleTheme(): void {
  theme.value = theme.value === 'dark' ? 'light' : 'dark';
}
