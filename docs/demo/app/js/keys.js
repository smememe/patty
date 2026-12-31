// Key names (KeyboardEvent.code) Patty can send, and how shortcuts are written on screen.
// The set must match src-tauri/src/keymap.rs (tests/keys.test.mjs checks it).

import { tr } from './i18n.js?v=bdb72029';

const LETTERS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ'.split('').map(c => ['Key' + c, c]);
const DIGITS = '0123456789'.split('').map(d => ['Digit' + d, d]);
const FKEYS = Array.from({ length: 20 }, (_, i) => ['F' + (i + 1), 'F' + (i + 1)]);
const NUMPAD = '0123456789'.split('').map(d => ['Numpad' + d, tr('テンキー') + d]);

/** code -> label shown on screen (macOS default; Windows overrides applied via keyLabel) */
export const KEY_LABELS = Object.freeze(Object.fromEntries([
  ...LETTERS, ...DIGITS, ...FKEYS, ...NUMPAD,
  ['Space', 'Space'], ['Enter', '↩'], ['Tab', '⇥'], ['Escape', 'esc'], ['Backspace', '⌫'], ['Delete', '⌦'],
  ['ArrowLeft', '←'], ['ArrowRight', '→'], ['ArrowUp', '↑'], ['ArrowDown', '↓'],
  ['Home', 'Home'], ['End', 'End'], ['PageUp', 'PgUp'], ['PageDown', 'PgDn'],
  ['Minus', '-'], ['Equal', '='], ['BracketLeft', '['], ['BracketRight', ']'], ['Backslash', '\\'],
  ['Semicolon', ';'], ['Quote', "'"], ['Backquote', '`'], ['Comma', ','], ['Period', '.'], ['Slash', '/'],
  ['IntlYen', '¥'], ['IntlRo', tr('ろ')], ['Lang1', tr('かな')], ['Lang2', tr('英数')],
  ['NumpadAdd', tr('テンキー+')], ['NumpadSubtract', tr('テンキー-')], ['NumpadMultiply', tr('テンキー*')],
  ['NumpadDivide', tr('テンキー/')], ['NumpadDecimal', tr('テンキー.')], ['NumpadEnter', tr('テンキー↩')], ['NumpadEqual', tr('テンキー=')], ['NumLock', tr('テンキーClear')],
  ['ShiftLeft', '⇧'], ['ControlLeft', '⌃'], ['AltLeft', '⌥'], ['MetaLeft', '⌘'],
]));

/**
 * Keys are stored by position, named after the US layout. These positions carry other characters
 * on a Japanese (JIS) keyboard, so the screen shows what is printed on the key.
 */
const JIS_KEY_LABELS = Object.freeze({
  Equal: '^', BracketLeft: '@', BracketRight: '[', Backslash: ']', Quote: ':',
});
const WIN_JIS_KEY_LABELS = Object.freeze({ ...JIS_KEY_LABELS, Backquote: tr('半角/全角') });

const WIN_KEY_LABELS = Object.freeze({
  Enter: 'Enter',
  Tab: 'Tab',
  Escape: 'Esc',
  Backspace: 'Backspace',
  Delete: 'Delete',
  NumpadEnter: tr('テンキーEnter'),
  NumLock: 'Num Lock',
  ShiftLeft: 'Shift',
  ControlLeft: 'Ctrl',
  AltLeft: 'Alt',
  MetaLeft: 'Win',
});

export const MODIFIERS = Object.freeze([
  { id: 'ctrl', symbol: '⌃', name: 'control' },
  { id: 'alt', symbol: '⌥', name: 'option' },
  { id: 'shift', symbol: '⇧', name: 'shift' },
  { id: 'cmd', symbol: '⌘', name: 'command' },
]);

const WIN_MODIFIERS = Object.freeze([
  { id: 'ctrl', symbol: 'Ctrl', name: 'Ctrl' },
  { id: 'alt', symbol: 'Alt', name: 'Alt' },
  { id: 'shift', symbol: 'Shift', name: 'Shift' },
  { id: 'cmd', symbol: 'Win', name: 'Win' },
]);

function detectIsMacos() {
  if (typeof navigator === 'undefined') return true;
  const plat = String(navigator.userAgentData?.platform ?? navigator.platform ?? navigator.userAgent ?? '');
  if (!plat) return true;
  return !/win/i.test(plat);
}

let currentIsMacos = detectIsMacos();

export function isMacosPlatform() {
  return currentIsMacos;
}

export function setIsMacos(value) {
  currentIsMacos = Boolean(value);
}

let currentIsJis = false;

export function isJisKeyboard() {
  return currentIsJis;
}

export function setIsJisKeyboard(value) {
  currentIsJis = Boolean(value);
}

const MAC_CHIP_ORDER = ['cmd', 'shift', 'alt', 'ctrl'];

/** Modifiers in the order of the editor's buttons. Shortcut text keeps the system's own order (⌃⌥⇧⌘). */
export function modifierChips(isMacos = currentIsMacos) {
  return isMacos ? MAC_CHIP_ORDER.map(id => MODIFIERS.find(m => m.id === id)) : MODIFIERS;
}

export function modifierChipLabel(mod, isMacos = currentIsMacos) {
  if (isMacos) return `${mod.symbol} ${mod.name}`;
  const wm = WIN_MODIFIERS.find(m => m.id === mod.id);
  return wm ? wm.name : mod.name;
}

/** Right-hand modifier keys are stored as the left ones. */
const MODIFIER_CODES = {
  ShiftLeft: 'ShiftLeft', ShiftRight: 'ShiftLeft', ControlLeft: 'ControlLeft', ControlRight: 'ControlLeft',
  AltLeft: 'AltLeft', AltRight: 'AltLeft', MetaLeft: 'MetaLeft', MetaRight: 'MetaLeft',
};
const MODIFIER_OF_KEY = { ShiftLeft: 'shift', ControlLeft: 'ctrl', AltLeft: 'alt', MetaLeft: 'cmd' };

export function isKnownKey(code) {
  return Object.hasOwn(KEY_LABELS, code);
}

/** "⌘⇧Z" style text on macOS, "Ctrl+Shift+Z" style text on Windows. */
export function shortcutText(action, isMacos = currentIsMacos, isJis = currentIsJis) {
  if (!action) return '';
  if (isMacos) {
    const mods = MODIFIERS.filter(m => action.mods?.includes(m.id) && MODIFIER_OF_KEY[action.key] !== m.id)
      .map(m => m.symbol).join('');
    return mods + ((isJis && JIS_KEY_LABELS[action.key]) || (KEY_LABELS[action.key] ?? action.key));
  }
  const mods = WIN_MODIFIERS.filter(m => action.mods?.includes(m.id) && MODIFIER_OF_KEY[action.key] !== m.id)
    .map(m => m.symbol);
  const key = (isJis && WIN_JIS_KEY_LABELS[action.key]) || (WIN_KEY_LABELS[action.key] ?? KEY_LABELS[action.key] ?? action.key);
  return [...mods, key].join('+');
}

function modsOf(e) {
  return MODIFIERS.filter(m => ({ ctrl: e.ctrlKey, alt: e.altKey, shift: e.shiftKey, cmd: e.metaKey })[m.id]).map(m => m.id);
}

/**
 * Records one shortcut from the keyboard. Modifiers pressed and released without another key are
 * recorded as they are: the last one as the key, with those held before it. Resolves with {key, mods} or null when cancelled.
 */
export function recordShortcut(signal) {
  return new Promise((resolve, reject) => {
    let lastModifier = null;
    let heldBefore = [];
    const done = v => { cleanup(); resolve(v); };
    let soft = matchMedia('(pointer: coarse)').matches ? document.createElement('input') : null;
    if (soft) {
      const at = document.querySelector('.shortcut.recording')?.getBoundingClientRect();
      Object.assign(soft, { type: 'email', autocomplete: 'off', autocapitalize: 'off', spellcheck: false });
      soft.setAttribute('aria-hidden', 'true');
      soft.style.cssText = `position:fixed;left:${at?.left ?? 0}px;top:${at?.top ?? 0}px;width:${at?.width ?? 40}px;height:${at?.height ?? 24}px;opacity:0;font-size:16px;pointer-events:none`;
      soft.addEventListener('input', () => {
        const c = soft.value.normalize('NFKC').slice(-1).toUpperCase();
        soft.value = '';
        if (/[A-Z]/.test(c)) done({ key: `Key${c}`, mods: [] });
        else if (/[0-9]/.test(c)) done({ key: `Digit${c}`, mods: [] });
      });
      soft.addEventListener('focusin', e => e.stopPropagation()); // main.js は文字の欄に移ると記録をやめる
      soft.addEventListener('blur', () => { if (soft) done(null); }); // 文字を受け取って片づけたときの blur は数えない
      document.body.append(soft);
      soft.focus({ preventScroll: true });
    }
    const onDown = e => {
      if (soft && !MODIFIER_CODES[e.code] && !isKnownKey(e.code)) return; // 画面のキーボードは input で受け取る
      e.preventDefault();
      e.stopPropagation();
      if (MODIFIER_CODES[e.code]) {
        if (e.repeat) return;
        lastModifier = MODIFIER_CODES[e.code];
        heldBefore = modsOf(e).filter(m => m !== MODIFIER_OF_KEY[lastModifier]);
        return;
      }
      lastModifier = null;
      if (!currentIsMacos && (e.code === 'NumpadEqual' || e.code === 'NumLock')) {
        cleanup();
        reject(new Error(tr`このキーはWindowsでは使用できません (${shortcutText({ key: e.code })})`));
        return;
      }
      if (!isKnownKey(e.code)) { cleanup(); reject(new Error(tr`このキーは使用できません (${e.code || e.key})`)); return; }
      done({ key: e.code, mods: modsOf(e) });
    };
    const onUp = e => {
      e.preventDefault();
      if (lastModifier && MODIFIER_CODES[e.code] === lastModifier) done({ key: lastModifier, mods: heldBefore });
    };
    const cleanup = () => {
      const s = soft; soft = null; s?.remove();
      window.removeEventListener('keydown', onDown, true);
      window.removeEventListener('keyup', onUp, true);
    };
    window.addEventListener('keydown', onDown, true);
    window.addEventListener('keyup', onUp, true);
    signal?.addEventListener('abort', () => done(null));
  });
}

/** True while an IME (e.g. Japanese input) is composing: Enter/Escape then belong to the IME. */
export function isImeKey(e) {
  return Boolean(e && (e.isComposing || e.keyCode === 229));
}
