import { state } from './core.js';

const STORAGE_KEY = 'silo-settings';

const number = (value) => [value, String(value)];

/** Every setting, with its default and, for lists, the allowed choices. */
export const settingDefinitions = {
  fontFamily: {
    default: 'default',
    options: [
      ['default', 'Default'],
      ['sf-mono', 'SF Mono'],
      ['menlo', 'Menlo'],
      ['monaco', 'Monaco'],
      ['courier', 'Courier New'],
    ],
  },
  fontSize: { default: 14, options: [10, 11, 12, 13, 14, 15, 16, 18, 20, 24].map(number) },
  cursorStyle: {
    default: 'block',
    options: [['block', 'Block'], ['bar', 'Bar'], ['underline', 'Underline']],
  },
  cursorBlink: { default: true },
  scrollback: {
    default: 5000,
    options: [
      [1000, '1,000 lines'],
      [5000, '5,000 lines'],
      [10000, '10,000 lines'],
      [50000, '50,000 lines'],
    ],
  },
  optionIsMeta: { default: false },
  confirmClose: { default: false },
};

const fallbackFonts = "'JetBrains Mono', 'Fira Code', 'Cascadia Code', 'Consolas', monospace";
const fontFamilies = {
  default: fallbackFonts,
  'sf-mono': `ui-monospace, 'SF Mono', ${fallbackFonts}`,
  menlo: `Menlo, ${fallbackFonts}`,
  monaco: `Monaco, ${fallbackFonts}`,
  courier: `'Courier New', ${fallbackFonts}`,
};

function isValid(definition, value) {
  return definition.options
    ? definition.options.some(([option]) => option === value)
    : typeof value === 'boolean';
}

export function loadSettings() {
  let stored = {};
  try {
    stored = JSON.parse(localStorage.getItem(STORAGE_KEY)) || {};
  } catch (_) {
    // Unreadable settings fall back to the defaults.
  }
  for (const [key, definition] of Object.entries(settingDefinitions)) {
    state.settings[key] = isValid(definition, stored[key]) ? stored[key] : definition.default;
  }
}

/** `value` is a checkbox's boolean or a select's text. */
export function saveSetting(key, value) {
  const definition = settingDefinitions[key];
  if (!definition) {
    return;
  }
  const typed = definition.options
    ? definition.options.find(([option]) => String(option) === value)?.[0]
    : value;
  if (!isValid(definition, typed)) {
    return;
  }
  state.settings[key] = typed;
  localStorage.setItem(STORAGE_KEY, JSON.stringify(state.settings));
}

export function getTerminalOptions() {
  const { settings } = state;
  return {
    fontFamily: fontFamilies[settings.fontFamily],
    fontSize: settings.fontSize,
    cursorStyle: settings.cursorStyle,
    cursorBlink: settings.cursorBlink,
    scrollback: settings.scrollback,
    macOptionIsMeta: settings.optionIsMeta,
  };
}
