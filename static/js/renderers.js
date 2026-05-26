import { escapeHtml, getMachine, state } from './core.js';

export function renderSettingsPane(tab) {
  tab.paneEl.innerHTML = `
    <div class="settings-shell">
      <header class="settings-header">
        <h2>Settings</h2>
        <p>Choose how Silo looks and feels.</p>
      </header>
      <section class="settings-section">
        <h3>Theme</h3>
        <p>Switch the interface and logo between light and dark modes.</p>
        <div class="theme-options">
          <button class="theme-option${state.theme === 'light' ? ' active' : ''}" type="button" data-action="set-theme" data-theme="light">
            <span class="theme-option-title">Light</span>
            <span class="theme-option-copy">Bright workspace with the light logo.</span>
          </button>
          <button class="theme-option${state.theme === 'dark' ? ' active' : ''}" type="button" data-action="set-theme" data-theme="dark">
            <span class="theme-option-title">Dark</span>
            <span class="theme-option-copy">Low-glare workspace with the dark logo.</span>
          </button>
        </div>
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
