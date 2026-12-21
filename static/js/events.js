import {
  addTabBtn,
  getTab,
  loadState,
  paneStack,
  settingsBtn,
  startWindowDrag,
  state,
  tabsScroll,
  topbar,
} from './core.js';
import {
  handleMachineDelete,
  handleMachineLoginSubmit,
  handleMachineSettingsSubmit,
  handleMachineSubmit,
  handleProfileSubmit,
  handleWindowResize,
  openMachine,
  showMessage,
} from './actions.js';
import {
  activateTab,
  cancelClose,
  closeHomePanel,
  closeTab,
  createHomeTab,
  createSettingsTab,
  ensureSshEventBridge,
  getActiveHomeTab,
  openHomePanel,
  trustHost,
} from './tabs.js';
import { loadSettings, saveSetting } from './settings.js';
import { loadThemePreference, setThemePreference } from './theme.js';

function bindEvents() {
  window.addEventListener('resize', handleWindowResize);
  window.addEventListener('focus', () => {
    document.documentElement.classList.add('window-focused');
  });
  window.addEventListener('blur', () => {
    document.documentElement.classList.remove('window-focused');
  });
  document.documentElement.classList.add('window-focused');

  topbar?.addEventListener('pointerdown', (event) => {
    if (event.button !== 0 || !(event.target instanceof Element)) {
      return;
    }

    if (event.target.closest('.tab, .tab-close, .topbar-action, .add-tab, input, select, textarea')) {
      return;
    }

    if (event.target === tabsScroll && isTabsScrollbarPointer(event)) {
      return;
    }

    if (!event.target.closest('.app-label, .app-logo, .tabs-scroll')) {
      return;
    }

    event.preventDefault();
    startWindowDrag().catch(() => {});
  }, true);

  tabsScroll.addEventListener('click', (event) => {
    const closeButton = event.target.closest('[data-close-tab-id]');
    if (closeButton) {
      event.stopPropagation();
      closeTab(closeButton.dataset.closeTabId);
      return;
    }

    const tabButton = event.target.closest('[data-tab-id]');
    if (tabButton) {
      activateTab(tabButton.dataset.tabId);
    }
  });

  addTabBtn.addEventListener('click', () => {
    createHomeTab();
  });

  settingsBtn.addEventListener('click', () => {
    createSettingsTab();
  });

  paneStack.addEventListener('click', (event) => {
    const actionTarget = event.target.closest('[data-action]');
    if (!actionTarget) {
      return;
    }

    const homeTab = getActiveHomeTab();
    const action = actionTarget.dataset.action;

    if (action === 'show-create-machine' && homeTab) {
      openHomePanel(homeTab, 'create-machine');
      return;
    }

    if (action === 'show-create-profile' && homeTab) {
      openHomePanel(homeTab, 'create-profile');
      return;
    }

    if (action === 'settings-machine' && homeTab) {
      event.stopPropagation();
      openHomePanel(homeTab, 'machine-settings', actionTarget.dataset.machineId);
      return;
    }

    if (action === 'open-machine') {
      openMachine(actionTarget.dataset.machineId);
      return;
    }

    if (action === 'delete-machine' && homeTab) {
      // The webview has no window.confirm on macOS, so ask with a second click.
      if (!actionTarget.dataset.confirming) {
        actionTarget.dataset.confirming = 'true';
        actionTarget.textContent = 'Confirm delete';
        actionTarget.classList.add('danger');
        return;
      }
      handleMachineDelete(actionTarget.dataset.machineId).catch((error) => {
        showMessage('machine-settings', `Failed to delete machine: ${error}`);
      });
      return;
    }

    if (action === 'close-panel' && homeTab) {
      closeHomePanel(homeTab);
      return;
    }

    if (action === 'trust-host') {
      trustHost(actionTarget.dataset.tabId);
      return;
    }

    if (action === 'reject-host' || action === 'confirm-close') {
      closeTab(actionTarget.dataset.tabId, true);
      return;
    }

    if (action === 'cancel-close') {
      cancelClose(actionTarget.dataset.tabId);
      return;
    }

    if (action === 'set-theme') {
      setThemePreference(actionTarget.dataset.theme);
    }
  });

  paneStack.addEventListener('change', (event) => {
    const control = event.target.closest('[data-setting]');
    if (!control) {
      return;
    }
    saveSetting(
      control.dataset.setting,
      control.type === 'checkbox' ? control.checked : control.value
    );
  });

  paneStack.addEventListener('submit', async (event) => {
    const form = event.target.closest('form[data-form]');
    if (!form) {
      return;
    }

    event.preventDefault();

    try {
      if (form.dataset.form === 'machine') {
        await handleMachineSubmit(form);
        return;
      }

      if (form.dataset.form === 'profile') {
        await handleProfileSubmit(form);
        return;
      }

      if (form.dataset.form === 'machine-settings') {
        await handleMachineSettingsSubmit(form);
        return;
      }

      if (form.dataset.form === 'machine-login') {
        handleMachineLoginSubmit(form);
      }
    } catch (error) {
      if (form.dataset.form === 'machine') {
        showMessage('machine', `Failed to save machine: ${error}`);
        return;
      }

      if (form.dataset.form === 'profile') {
        showMessage('profile', `Failed to save profile: ${error}`);
        return;
      }

      if (form.dataset.form === 'machine-settings') {
        showMessage('machine-settings', `Failed to save settings: ${error}`);
      }
    }
  });
}

function isTabsScrollbarPointer(event) {
  const rect = tabsScroll.getBoundingClientRect();
  const scrollbarHeight = tabsScroll.offsetHeight - tabsScroll.clientHeight;
  if (scrollbarHeight <= 0) {
    return false;
  }

  return event.clientY >= rect.bottom - scrollbarHeight;
}

export async function initApp() {
  await ensureSshEventBridge();
  loadSettings();
  bindEvents();
  loadThemePreference();

  try {
    await loadState();
    createHomeTab();
  } catch (error) {
    state.machines = [];
    state.profiles = [];
    state.warning = `Your saved machines could not be loaded: ${error}`;
    createHomeTab();
  }
}
