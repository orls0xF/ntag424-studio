import { createApp } from 'vue';
import App from './App.vue';
import './styles.css';
import { initTheme } from './state/theme';

initTheme();
createApp(App).mount('#app');
