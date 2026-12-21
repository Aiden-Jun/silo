import { escapeHtml, getMachine, state } from './core.js';
import { settingDefinitions } from './settings.js';

const themeOptions = [
  ['light', 'Light', 'Bright workspace with the light logo.'],
  ['dark', 'Dark', 'Low-glare workspace with the dark logo.'],
  ['system', 'System', 'Match the appearance of your Mac.'],
];

function selectRow(key, label) {
  const options = settingDefinitions[key].options.map(([value, text]) => `
    <option value="${value}"${state.settings[key] === value ? ' selected' : ''}>${text}</option>
  `).join('');
  return `
    <label class="setting-row">
      <span class="setting-label">${label}</span>
      <select data-setting="${key}">${options}</select>
    </label>
  `;
}

function toggleRow(key, label, hint = '') {
  return `
    <label class="setting-row">
      <span class="setting-label">${label}${hint ? `<small>${hint}</small>` : ''}</span>
      <input type="checkbox" data-setting="${key}"${state.settings[key] ? ' checked' : ''}>
    </label>
  `;
}

export function renderSettingsPane(tab) {
  tab.paneEl.innerHTML = `
    <div class="settings-shell">
      <header class="settings-header">
        <h2>Settings</h2>
      </header>
      <section class="settings-section">
        <h3>Theme</h3>
        <p>Switch the interface and logo between light and dark modes.</p>
        <div class="theme-options">
          ${themeOptions.map(([theme, title, copy]) => `
            <button class="theme-option${state.themePreference === theme ? ' active' : ''}" type="button" data-action="set-theme" data-theme="${theme}">
              <span class="theme-option-title">${title}</span>
              <span class="theme-option-copy">${copy}</span>
            </button>
          `).join('')}
        </div>
      </section>
      <section class="settings-section">
        <h3>Terminal</h3>
        ${selectRow('fontFamily', 'Font')}
        ${selectRow('fontSize', 'Font size')}
        ${selectRow('cursorStyle', 'Cursor')}
        ${toggleRow('cursorBlink', 'Blinking cursor')}
        ${selectRow('scrollback', 'Scrollback')}
        ${toggleRow('optionIsMeta', 'Use Option as Meta key', 'For shortcuts such as Option-B in the shell. Turns off typing special characters with Option.')}
      </section>
      <section class="settings-section">
        <h3>Sessions</h3>
        ${toggleRow('confirmClose', 'Ask before closing a connected tab')}
      </section>
    </div>
  `;
}

export function renderHomePane(tab) {
  const machinesMarkup = state.machines.length
    ? state.machines.map((machine) => `
        <article class="machine-card" data-action="open-machine" data-machine-id="${machine.id}">
          <div class="machine-card-head">
            <button class="machine-main" type="button" tabindex="-1" aria-hidden="true">
              <h3>${escapeHtml(machine.name)}</h3>
              <p>${escapeHtml(machine.host)}</p>
            </button>
            <button class="machine-settings" type="button" data-action="settings-machine" data-machine-id="${machine.id}" aria-label="Machine settings">
              ...
            </button>
          </div>
        </article>
      `).join('')
    : '<div class="empty-state">No machines yet.</div>';

  const sideMarkup = renderSidePanelMarkup(tab);

  tab.paneEl.innerHTML = `
    <div class="home-layout">
      <section class="main-column">
        <div class="toolbar">
          <button type="button" data-action="show-create-machine">Create Machine</button>
          <button type="button" data-action="show-create-profile">Create Profile</button>
        </div>
        ${state.warning ? `<div class="warning-banner" role="alert">${escapeHtml(state.warning)}</div>` : ''}
        <div class="machines-grid">${machinesMarkup}</div>
      </section>
      <aside class="side-column${tab.sidePanel.mode ? ' open' : ''}">
        ${sideMarkup}
      </aside>
    </div>
  `;
}

function renderSidePanelMarkup(tab) {
  const mode = tab.sidePanel.mode;
  const machine = getMachine(tab.sidePanel.machineId);

  if (!mode) {
    return '';
  }

  if (mode === 'create-machine') {
    return `
      <div class="side-panel">
        <div class="side-header">
          <h2>Create Machine</h2>
          <button class="icon-button" type="button" data-action="close-panel">x</button>
        </div>
        <form data-form="machine">
          <div class="field-group">
            <div class="field">
              <label>Name</label>
              <input name="name" type="text" placeholder="Production" required>
            </div>
            <div class="row">
              <div class="field">
                <label>IP</label>
                <input name="host" type="text" placeholder="192.168.1.10" required>
              </div>
              <div class="field">
                <label>Port</label>
                <input name="port" type="number" value="22" required>
              </div>
            </div>
          </div>
          <div class="panel-actions">
            <button type="submit">Save Machine</button>
          </div>
          <div class="inline-message" data-message="machine"></div>
        </form>
      </div>
    `;
  }

  if (mode === 'create-profile') {
    return `
      <div class="side-panel">
        <div class="side-header">
          <h2>Create Profile</h2>
          <button class="icon-button" type="button" data-action="close-panel">x</button>
        </div>
        <form data-form="profile">
          <div class="field-group">
            <div class="field">
              <label>Name</label>
              <input name="name" type="text" placeholder="Deploy User" required>
            </div>
            <div class="field">
              <label>Username</label>
              <input name="username" type="text" placeholder="ubuntu" required>
            </div>
            <div class="field">
              <label>Password</label>
              <input name="password" type="password" required>
            </div>
          </div>
          <div class="panel-actions">
            <button type="submit">Save Profile</button>
          </div>
          <div class="inline-message" data-message="profile"></div>
        </form>
      </div>
    `;
  }

  if (mode === 'machine-settings' && machine) {
    const profileOptions = ['<option value="">No default profile</option>']
      .concat(state.profiles.map((profile) => `
        <option value="${profile.id}"${machine.defaultProfileId === profile.id ? ' selected' : ''}>
          ${escapeHtml(profile.name)} (${escapeHtml(profile.username)})
        </option>
      `))
      .join('');

    const profileList = state.profiles.length
      ? `
          <div class="profile-list">
            ${state.profiles.map((profile) => `
              <div class="profile-item">
                <strong>${escapeHtml(profile.name)}</strong>
                <span>${escapeHtml(profile.username)}</span>
              </div>
            `).join('')}
          </div>
        `
      : '<div class="empty-state">No global profiles yet.</div>';

    return `
      <div class="side-panel">
        <div class="side-header">
          <h2>${escapeHtml(machine.name)}</h2>
          <button class="icon-button" type="button" data-action="close-panel">x</button>
        </div>
        <p class="helper">Choose the default global profile for this machine. If you leave it empty, opening this machine will ask for username and password.</p>
        <form data-form="machine-settings" data-machine-id="${machine.id}">
          <div class="field-group">
            <div class="field">
              <label>Default Profile</label>
              <select name="defaultProfileId">
                ${profileOptions}
              </select>
            </div>
          </div>
          <div class="panel-actions">
            <button type="submit">Save Settings</button>
            <button type="button" data-action="delete-machine" data-machine-id="${machine.id}">Delete</button>
          </div>
          <div class="inline-message" data-message="machine-settings"></div>
        </form>
        <p class="helper">Global profiles</p>
        ${profileList}
      </div>
    `;
  }

  if (mode === 'machine-login' && machine) {
    return `
      <div class="side-panel">
        <div class="side-header">
          <h2>${escapeHtml(machine.name)}</h2>
          <button class="icon-button" type="button" data-action="close-panel">x</button>
        </div>
        <p class="helper">No default profile is set for this machine. Enter a username and password to open SSH now.</p>
        <form data-form="machine-login" data-machine-id="${machine.id}">
          <div class="field-group">
            <div class="field">
              <label>Username</label>
              <input name="username" type="text" required>
            </div>
            <div class="field">
              <label>Password</label>
              <input name="password" type="password" required>
            </div>
          </div>
          <div class="panel-actions">
            <button type="submit">Open SSH</button>
          </div>
          <div class="inline-message" data-message="machine-login"></div>
        </form>
      </div>
    `;
  }

  return '';
}
