import {
  appLogo,
  favicon,
  faviconAsset,
  state,
  THEME_STORAGE_KEY,
  themeAssets,
} from './core.js';
import { renderSettingsPane } from './renderers.js';
import { syncTerminalSize } from './tabs.js';

const systemDark = window.matchMedia('(prefers-color-scheme: dark)');

export function setThemePreference(preference) {
  state.themePreference = ['dark', 'system'].includes(preference) ? preference : 'light';
  localStorage.setItem(THEME_STORAGE_KEY, state.themePreference);
  applyTheme();
}

function applyTheme() {
  const systemTheme = systemDark.matches ? 'dark' : 'light';
  state.theme = state.themePreference === 'system' ? systemTheme : state.themePreference;
  document.documentElement.dataset.theme = state.theme;

  const logoPath = themeAssets[state.theme];
  if (appLogo) {
    appLogo.src = logoPath;
  }
  if (favicon) {
    favicon.href = faviconAsset;
  }

  for (const tab of state.tabs) {
    if (tab.type === 'settings') {
      renderSettingsPane(tab);
    }
    if (tab.type === 'ssh' && tab.term) {
      tab.term.options.theme = {
        ...tab.term.options.theme,
        ...getCurrentTerminalTheme(),
      };
      requestAnimationFrame(() => syncTerminalSize(tab));
    }
  }
}

export function loadThemePreference() {
  setThemePreference(localStorage.getItem(THEME_STORAGE_KEY));
  systemDark.addEventListener('change', () => {
    if (state.themePreference === 'system') {
      applyTheme();
    }
  });
}

function getCurrentTerminalTheme() {
  if (state.theme === 'dark') {
    return {
      background: '#0b0f14',
      foreground: '#e6edf3',
      cursor: '#e6edf3',
      selectionBackground: '#264f78',
      black: '#0b0f14',
      red: '#ff7b72',
      green: '#7ee787',
      yellow: '#e3b341',
      blue: '#79c0ff',
      magenta: '#d2a8ff',
      cyan: '#56d4dd',
      white: '#e6edf3',
      brightBlack: '#6e7681',
      brightRed: '#ffa198',
      brightGreen: '#56d364',
      brightYellow: '#f2cc60',
      brightBlue: '#a5d6ff',
      brightMagenta: '#e2c5ff',
      brightCyan: '#7ee7fc',
      brightWhite: '#f0f6fc',
    };
  }

  return {
    background: '#000000',
    foreground: '#ffffff',
    cursor: '#ffffff',
    selectionBackground: '#333333',
    black: '#000000',
    red: '#ff5555',
    green: '#50fa7b',
    yellow: '#f1fa8c',
    blue: '#8be9fd',
    magenta: '#ff79c6',
    cyan: '#8be9fd',
    white: '#f8f8f2',
    brightBlack: '#6272a4',
    brightRed: '#ff6e6e',
    brightGreen: '#69ff94',
    brightYellow: '#ffffa5',
    brightBlue: '#d6acff',
    brightMagenta: '#ff92df',
    brightCyan: '#a4ffff',
    brightWhite: '#ffffff',
  };
}
