import {
  getMachine,
  getProfile,
  getTab,
  makeId,
  saveState,
  state,
} from './core.js';
import {
  closeHomePanel,
  createSshTab,
  getActiveHomeTab,
  openHomePanel,
  renderAllHomePanes,
  syncTerminalSize,
} from './tabs.js';

export function showMessage(key, text, ok = false) {
  const homeTab = getActiveHomeTab();
  if (!homeTab) {
    return;
  }
  const messageEl = homeTab.paneEl.querySelector(`[data-message="${key}"]`);
  if (!messageEl) {
    return;
  }
  messageEl.textContent = text;
  messageEl.style.color = ok ? '#ffffff' : 'var(--danger)';
}

export async function handleMachineSubmit(form) {
  const formData = new FormData(form);
  const name = (formData.get('name') || '').toString().trim();
  const host = (formData.get('host') || '').toString().trim();
  const port = Number((formData.get('port') || '').toString().trim()) || 22;

  if (!name || !host || !port) {
    showMessage('machine', 'Name, IP, and port are required.');
    return;
  }

  state.machines.unshift({
    id: makeId('machine'),
    name,
    host,
    port,
    defaultProfileId: '',
  });
  await saveState();

  const homeTab = getActiveHomeTab();
  if (homeTab) {
    closeHomePanel(homeTab);
  } else {
    renderAllHomePanes();
  }
}

export async function handleProfileSubmit(form) {
  const formData = new FormData(form);
  const name = (formData.get('name') || '').toString().trim();
  const username = (formData.get('username') || '').toString().trim();
  const password = (formData.get('password') || '').toString();

  if (!name || !username || !password) {
    showMessage('profile', 'Name, username, and password are required.');
    return;
  }

  state.profiles.unshift({
    id: makeId('profile'),
    name,
    username,
    password,
  });
  await saveState();
  renderAllHomePanes();
  showMessage('profile', 'Profile saved.', true);
}

export async function handleMachineSettingsSubmit(form) {
  const machine = getMachine(form.dataset.machineId);
  if (!machine) {
    return;
  }

  const formData = new FormData(form);
  machine.defaultProfileId = (formData.get('defaultProfileId') || '').toString();
  await saveState();
  renderAllHomePanes();
  showMessage('machine-settings', 'Settings saved.', true);
}

export async function handleMachineDelete(machineId) {
  const machineIndex = state.machines.findIndex((machine) => machine.id === machineId);
  if (machineIndex === -1) {
    return;
  }

  const machine = state.machines[machineIndex];
  const homeTab = getActiveHomeTab();
  const confirmed = window.confirm(`Delete machine "${machine.name}"?`);
  if (!confirmed) {
    return;
  }

  state.machines.splice(machineIndex, 1);
  await saveState();

  if (homeTab) {
    closeHomePanel(homeTab);
  }

  renderAllHomePanes();
}

export function handleMachineLoginSubmit(form) {
  const machine = getMachine(form.dataset.machineId);
  if (!machine) {
    return;
  }

  const formData = new FormData(form);
  const username = (formData.get('username') || '').toString().trim();
  const password = (formData.get('password') || '').toString();

  if (!username || !password) {
    showMessage('machine-login', 'Username and password are required.');
    return;
  }

  createSshTab(machine, { username, password }, machine.name);
}

export function openMachine(machineId) {
  const homeTab = getActiveHomeTab();
  const machine = getMachine(machineId);
  if (!homeTab || !machine) {
    return;
  }

  if (machine.defaultProfileId) {
    const profile = getProfile(machine.defaultProfileId);
    if (profile) {
      createSshTab(
        machine,
        { username: profile.username, password: profile.password },
        machine.name
      );
      return;
    }
  }

  openHomePanel(homeTab, 'machine-login', machineId);
}

export function handleWindowResize() {
  const tab = getTab(state.activeTabId);
  if (tab && tab.type === 'ssh') {
    syncTerminalSize(tab);
  }
}
