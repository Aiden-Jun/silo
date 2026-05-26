import {
  closeSshSession,
  getSettingsTab,
  getTab,
  getTerminalTheme,
  homeTabCounter,
  incrementHomeTabCounter,
  makeId,
  listen,
  openSshSession,
  paneStack,
  resizeSshSession,
  state,
  tabsScroll,
  writeSshSession,
} from './core.js';
import { renderHomePane, renderSettingsPane } from './renderers.js';

let sshEventBridgeReady = false;

export function createHomeTab() {
  const tab = {
    id: makeId('home-tab'),
    type: 'home',
    title: homeTabCounter === 1 ? 'Main Menu' : `Main Menu ${homeTabCounter}`,
    paneEl: document.createElement('section'),
    sidePanel: {
      mode: null,
      machineId: null,
    },
  };

  incrementHomeTabCounter();
  tab.paneEl.className = 'pane home-pane';
  paneStack.appendChild(tab.paneEl);
  state.tabs.push(tab);
  renderHomePane(tab);
  activateTab(tab.id);
}

export function createSettingsTab() {
  const existingTab = getSettingsTab();
  if (existingTab) {
    activateTab(existingTab.id);
    return;
  }

  const tab = {
    id: makeId('settings-tab'),
    type: 'settings',
    title: 'Settings',
    paneEl: document.createElement('section'),
  };

  tab.paneEl.className = 'pane settings-pane';
  paneStack.appendChild(tab.paneEl);
  state.tabs.push(tab);
  renderSettingsPane(tab);
  activateTab(tab.id);
}

export function createSshTab(machine, credentials, label) {
  const tab = {
    id: makeId('ssh-tab'),
    type: 'ssh',
    title: label,
    paneEl: document.createElement('section'),
    terminalHostEl: document.createElement('div'),
    statusEl: document.createElement('div'),
    term: null,
    fitAddon: null,
    isClosing: false,
    sshSessionOpen: false,
    status: 'Connecting',
    machineId: machine.id,
  };

  tab.paneEl.className = 'pane ssh-pane';
  tab.terminalHostEl.className = 'terminal-host';
  tab.statusEl.className = 'ssh-status';

  const shell = document.createElement('div');
  shell.className = 'ssh-shell';
  const header = document.createElement('div');
  header.className = 'ssh-header';

  const title = document.createElement('div');
  title.className = 'ssh-title';
  title.textContent = `${machine.name} ${credentials.username}@${machine.host}:${machine.port}`;

  header.appendChild(title);
  header.appendChild(tab.statusEl);
  shell.appendChild(header);
  shell.appendChild(tab.terminalHostEl);
  tab.paneEl.appendChild(shell);
  paneStack.appendChild(tab.paneEl);

  state.tabs.push(tab);
  activateTab(tab.id);
  initTerminal(tab);
  connectSshTab(tab, machine, credentials);
}

function initTerminal(tab) {
  tab.term = new globalThis.Terminal({
    cursorBlink: true,
    cursorStyle: 'block',
    fontSize: 14,
    fontFamily: "'JetBrains Mono', 'Fira Code', 'Cascadia Code', 'Consolas', monospace",
    theme: getTerminalTheme(),
    allowTransparency: false,
    scrollback: 5000,
  });

  tab.fitAddon = new globalThis.FitAddon.FitAddon();
  tab.term.loadAddon(tab.fitAddon);
  tab.term.open(tab.terminalHostEl);
  tab.term.onData((data) => {
    if (!tab.sshSessionOpen) {
      return;
    }

    writeSshSession(tab.id, data).catch(() => {
      setTabStatus(tab, 'Error');
    });
  });
  tab.term.onResize(({ cols, rows }) => {
    if (!tab.sshSessionOpen) {
      return;
    }

    resizeSshSession(tab.id, cols, rows).catch(() => {
      setTabStatus(tab, 'Error');
    });
  });
  syncTerminalSize(tab);
}

async function connectSshTab(tab, machine, credentials) {
  setTabStatus(tab, 'Connecting');
  try {
    await openSshSession(tab.id, machine, credentials);
    tab.sshSessionOpen = true;
    syncTerminalSize(tab);
  } catch (error) {
    if (tab.term) {
      tab.term.write(`\r\n\x1b[31m${error}\x1b[0m\r\n`);
    }
    setTabStatus(tab, 'Error');
  }
}

export function syncTerminalSize(tab) {
  if (!tab || tab.type !== 'ssh' || !tab.term || !tab.fitAddon) {
    return;
  }

  if (tab.id !== state.activeTabId) {
    return;
  }

  tab.fitAddon.fit();

  resizeSshSession(tab.id, tab.term.cols, tab.term.rows).catch(() => {});
}

function setTabStatus(tab, status) {
  tab.status = status;
  if (tab.statusEl) {
    tab.statusEl.textContent = status;
  }
}

export function activateTab(tabId) {
  state.activeTabId = tabId;
  for (const tab of state.tabs) {
    tab.paneEl.classList.toggle('active', tab.id === tabId);
  }
  renderTabs();
  const tab = getTab(tabId);
  if (tab && tab.type === 'ssh') {
    requestAnimationFrame(() => syncTerminalSize(tab));
  }
}

export function closeTab(tabId) {
  const index = state.tabs.findIndex((tab) => tab.id === tabId);
  if (index === -1) {
    return;
  }

  const [tab] = state.tabs.splice(index, 1);
  if (tab.type === 'ssh') {
    tab.isClosing = true;
    tab.sshSessionOpen = false;
    closeSshSession(tab.id).catch(() => {});
    if (tab.term) {
      tab.term.dispose();
    }
  }
  tab.paneEl.remove();

  if (!state.tabs.length) {
    createHomeTab();
    return;
  }

  if (state.activeTabId === tabId) {
    const fallback = state.tabs[Math.max(0, index - 1)] || state.tabs[0];
    activateTab(fallback.id);
  } else {
    renderTabs();
  }
}

export function renderTabs() {
  tabsScroll.innerHTML = '';

  for (const tab of state.tabs) {
    const button = document.createElement('button');
    button.type = 'button';
    button.className = `tab${tab.id === state.activeTabId ? ' active' : ''}`;
    button.dataset.tabId = tab.id;
    button.setAttribute('data-tauri-drag-region', 'false');

    const title = document.createElement('div');
    title.className = 'tab-title';
    title.textContent = tab.title;
    button.appendChild(title);

    const close = document.createElement('button');
    close.type = 'button';
    close.className = 'tab-close';
    close.textContent = 'x';
    close.dataset.closeTabId = tab.id;
    close.setAttribute('data-tauri-drag-region', 'false');
    close.setAttribute('aria-label', `Close ${tab.title}`);
    button.appendChild(close);

    tabsScroll.appendChild(button);
  }
}

export function openHomePanel(tab, mode, machineId = null) {
  tab.sidePanel.mode = mode;
  tab.sidePanel.machineId = machineId;
  renderHomePane(tab);
}

export function closeHomePanel(tab) {
  tab.sidePanel.mode = null;
  tab.sidePanel.machineId = null;
  renderHomePane(tab);
}

export function renderAllHomePanes() {
  for (const tab of state.tabs) {
    if (tab.type === 'home') {
      renderHomePane(tab);
    }
  }
}

export function getActiveHomeTab() {
  const tab = getTab(state.activeTabId);
  return tab && tab.type === 'home' ? tab : null;
}

export async function ensureSshEventBridge() {
  if (sshEventBridgeReady) {
    return;
  }

  await listen('ssh-output', (event) => {
    const tab = getTab(event.payload.sessionId);
    if (!tab || tab.type !== 'ssh' || !tab.term) {
      return;
    }
    tab.term.write(event.payload.data);
    if (tab.status !== 'Connected') {
      setTabStatus(tab, 'Connected');
    }
  });

  await listen('ssh-status', (event) => {
    const tab = getTab(event.payload.sessionId);
    if (!tab || tab.type !== 'ssh') {
      return;
    }

    setTabStatus(tab, event.payload.status);
    if (event.payload.message && tab.term) {
      tab.term.write(event.payload.message);
    }
  });

  sshEventBridgeReady = true;
}
