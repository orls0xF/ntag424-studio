import { createApp } from 'vue';
import App from './App.vue';
import SettingsWindow from './SettingsWindow.vue';
import './styles.css';
import { initTheme } from './state/theme';

initTheme();
// The app menu opens Settings in its own window (index.html?window=settings).
const isSettingsWindow = new URLSearchParams(window.location.search).get('window') === 'settings';
if (isSettingsWindow) document.documentElement.classList.add('settings-window');
createApp(isSettingsWindow ? SettingsWindow : App).mount('#app');
