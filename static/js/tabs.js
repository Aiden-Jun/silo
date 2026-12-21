import {
  closeSshSession,
  escapeHtml,
  getSettingsTab,
  getTab,
  getTerminalTheme,
  homeTabCounter,
  incrementHomeTabCounter,
  makeId,
  listen,
  openSshSession,
  paneStack,
  reportSshDrawn,
  resizeSshSession,
  state,
  tabsScroll,
  trustSshHost,
  writeSshSession,
} from './core.js';
import { renderHomePane, renderSettingsPane } from './renderers.js';
import { getTerminalOptions } from './settings.js';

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

export function createSshTab(machine, login, label) {
  const tab = {
    id: makeId('ssh-tab'),
    type: 'ssh',
    title: label,
    paneEl: document.createElement('section'),
    terminalHostEl: document.createElement('div'),
    statusEl: document.createElement('div'),
    hostPromptEl: null,
    closePromptEl: null,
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
  title.textContent = `${machine.name} ${login.username}@${machine.host}:${machine.port}`;

  header.appendChild(title);
  header.appendChild(tab.statusEl);
  shell.appendChild(header);
  shell.appendChild(tab.terminalHostEl);
  tab.paneEl.appendChild(shell);
  paneStack.appendChild(tab.paneEl);

  state.tabs.push(tab);
  activateTab(tab.id);
  initTerminal(tab);
  connectSshTab(tab, machine, login);
}

function initTerminal(tab) {
  tab.term = new globalThis.Terminal({
    ...getTerminalOptions(),
    theme: getTerminalTheme(),
    allowTransparency: false,
  });

  tab.fitAddon = new globalThis.FitAddon.FitAddon();
  tab.term.loadAddon(tab.fitAddon);
  tab.term.open(tab.terminalHostEl);
  tab.term.onData((data) => {
    if (!tab.sshSessionOpen) {
      return;
    }

    writeSshSession(tab.id, data).catch(() => {});
  });
  tab.term.onResize(({ cols, rows }) => {
    if (!tab.sshSessionOpen) {
      return;
    }

    resizeSshSession(tab.id, cols, rows).catch(() => {});
  });
  syncTerminalSize(tab);
}

async function connectSshTab(tab, machine, login) {
  setTabStatus(tab, 'Connecting');
  try {
    await openSshSession(tab.id, machine, login);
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

  if (!tab.sshSessionOpen) {
    return;
  }

  resizeSshSession(tab.id, tab.term.cols, tab.term.rows).catch(() => {});
}

function setTabStatus(tab, status) {
  tab.status = status;
  tab.sshSessionOpen = status === 'Connected';
  if (status !== 'Connecting') {
    hideHostPrompt(tab);
  }
  if (tab.statusEl) {
    tab.statusEl.textContent = status;
  }
}

function showHostPrompt(tab, { host, algorithm, fingerprint }) {
  hideHostPrompt(tab);
  tab.hostPromptEl = document.createElement('div');
  tab.hostPromptEl.className = 'host-prompt';
  tab.hostPromptEl.innerHTML = `
    <div class="host-prompt-card" role="alertdialog" aria-label="Verify server identity">
      <h2>First connection to ${escapeHtml(host)}</h2>
      <p>Silo has not seen this server before. If you can, compare its fingerprint with one from the server's owner.</p>
      <p class="host-fingerprint">${escapeHtml(algorithm)}<br>${escapeHtml(fingerprint)}</p>
      <div class="panel-actions">
        <button type="button" data-action="trust-host" data-tab-id="${tab.id}">Trust and Connect</button>
        <button type="button" data-action="reject-host" data-tab-id="${tab.id}">Cancel</button>
      </div>
    </div>
  `;
  tab.paneEl.appendChild(tab.hostPromptEl);
}

function hideHostPrompt(tab) {
  tab.hostPromptEl?.remove();
  tab.hostPromptEl = null;
}

export function trustHost(tabId) {
  const tab = getTab(tabId);
  if (!tab) {
    return;
  }
  hideHostPrompt(tab);
  trustSshHost(tabId).catch(() => {});
}

export function activateTab(tabId) {
  state.activeTabId = tabId;
  for (const tab of state.tabs) {
    tab.paneEl.classList.toggle('active', tab.id === tabId);
  }
  renderTabs();
  const tab = getTab(tabId);
  if (tab && tab.type === 'ssh') {
    if (tab.term) {
      // Changed settings are applied here, not while the tab is hidden, because
      // xterm cannot measure a new font until the terminal is visible.
      Object.assign(tab.term.options, getTerminalOptions());
    }
    requestAnimationFrame(() => syncTerminalSize(tab));
  }
}

function showClosePrompt(tab) {
  activateTab(tab.id);
  if (!tab.closePromptEl) {
    tab.closePromptEl = document.createElement('div');
    tab.closePromptEl.className = 'host-prompt';
    tab.closePromptEl.innerHTML = `
      <div class="host-prompt-card" role="alertdialog" aria-label="Close connected tab">
        <h2>Close ${escapeHtml(tab.title)}?</h2>
        <p>You are still connected. Closing this tab ends the session and anything running in it.</p>
        <div class="panel-actions">
          <button type="button" class="danger" data-action="confirm-close" data-tab-id="${tab.id}">Close Tab</button>
          <button type="button" data-action="cancel-close" data-tab-id="${tab.id}">Cancel</button>
        </div>
      </div>
    `;
    tab.paneEl.appendChild(tab.closePromptEl);
  }
  tab.closePromptEl.querySelector('[data-action="cancel-close"]').focus();
}

export function cancelClose(tabId) {
  const tab = getTab(tabId);
  tab?.closePromptEl?.remove();
  if (tab) {
    tab.closePromptEl = null;
    tab.term?.focus();
  }
}

export function closeTab(tabId, confirmed = false) {
  const index = state.tabs.findIndex((tab) => tab.id === tabId);
  if (index === -1) {
    return;
  }

  if (state.settings.confirmClose && !confirmed && state.tabs[index].sshSessionOpen) {
    showClosePrompt(state.tabs[index]);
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
    // Silo pauses reading from the server until output has been drawn.
    tab.term.write(event.payload.data, () => {
      reportSshDrawn(tab.id, event.payload.bytes).catch(() => {});
    });
  });

  await listen('ssh-host-key', (event) => {
    const tab = getTab(event.payload.sessionId);
    if (tab?.type === 'ssh') {
      showHostPrompt(tab, event.payload);
    }
  });

  await listen('ssh-status', (event) => {
    const tab = getTab(event.payload.sessionId);
    if (!tab || tab.type !== 'ssh') {
      return;
    }

    setTabStatus(tab, event.payload.status);
    if (tab.sshSessionOpen) {
      syncTerminalSize(tab);
      if (tab.id === state.activeTabId) {
        tab.term?.focus();
      }
    }
    if (event.payload.message && tab.term) {
      tab.term.write(event.payload.message);
    }
  });

  sshEventBridgeReady = true;
}
