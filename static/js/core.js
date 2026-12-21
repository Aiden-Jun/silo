const tauri = window.__TAURI__;

if (!tauri?.core?.invoke || !tauri?.event?.listen) {
  throw new Error('Silo now runs inside Tauri. Start it with `cargo tauri dev`.');
}

export const invoke = tauri.core.invoke;
export const listen = tauri.event.listen;

export const tabsScroll = document.getElementById('tabs-scroll');
export const paneStack = document.getElementById('pane-stack');
export const addTabBtn = document.getElementById('add-tab-btn');
export const settingsBtn = document.getElementById('settings-btn');
export const appLogo = document.getElementById('app-logo');
export const favicon = document.getElementById('app-favicon');
export const topbar = document.querySelector('.topbar');

export const THEME_STORAGE_KEY = 'silo-theme';
export const themeAssets = {
  light: '/logos/lightLogo.svg',
  dark: '/logos/darkLogo.svg',
};
export const faviconAsset = '/logos/darkLogo.svg';

export const state = {
  machines: [],
  profiles: [],
  tabs: [],
  activeTabId: null,
  theme: 'light',
  themePreference: 'light',
  settings: {},
  warning: null,
};

export let homeTabCounter = 1;

export function incrementHomeTabCounter() {
  homeTabCounter += 1;
}

export async function loadState() {
  applySavedState(await invoke('get_state'));
}

function applySavedState(data) {
  state.machines = Array.isArray(data.machines) ? data.machines : [];
  state.profiles = Array.isArray(data.profiles) ? data.profiles : [];
  state.warning = data.warning || null;
}

export async function saveState() {
  try {
    // The reply has new passwords stripped: they are now in the keychain.
    applySavedState(await invoke('save_state', {
      payload: {
        machines: state.machines,
        profiles: state.profiles,
      },
    }));
  } catch (error) {
    await loadState();
    throw error;
  }
}

export async function openSshSession(sessionId, machine, login) {
  await invoke('ssh_open', {
    sessionId,
    host: machine.host,
    port: Number(machine.port),
    profileId: login.profileId ?? null,
    username: login.username,
    password: login.password ?? null,
  });
}

export async function trustSshHost(sessionId) {
  await invoke('ssh_trust_host', { sessionId });
}

export async function reportSshDrawn(sessionId, bytes) {
  await invoke('ssh_drawn', { sessionId, bytes });
}

export async function writeSshSession(sessionId, data) {
  await invoke('ssh_write', { sessionId, data });
}

export async function resizeSshSession(sessionId, cols, rows) {
  await invoke('ssh_resize', { sessionId, cols, rows });
}

export async function closeSshSession(sessionId) {
  await invoke('ssh_close', { sessionId });
}

export async function startWindowDrag() {
  await invoke('start_window_drag');
}

export function makeId(prefix) {
  if (window.crypto && crypto.randomUUID) {
    return `${prefix}-${crypto.randomUUID()}`;
  }
  return `${prefix}-${Date.now()}-${Math.random().toString(16).slice(2)}`;
}

export function escapeHtml(value) {
  return String(value).replace(/[&<>"']/g, (char) => (
    {
      '&': '&amp;',
      '<': '&lt;',
      '>': '&gt;',
      '"': '&quot;',
      "'": '&#39;',
    }[char]
  ));
}

export function getMachine(machineId) {
  return state.machines.find((machine) => machine.id === machineId) || null;
}

export function getProfile(profileId) {
  return state.profiles.find((profile) => profile.id === profileId) || null;
}

export function getTab(tabId) {
  return state.tabs.find((tab) => tab.id === tabId) || null;
}

export function getSettingsTab() {
  return state.tabs.find((tab) => tab.type === 'settings') || null;
}

export function getTerminalTheme() {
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
