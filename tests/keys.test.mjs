import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { KEY_LABELS, modifierChips, modifierChipLabel, shortcutText } from '../src/js/keys.js';

test('the key set matches the Rust key map', () => {
  const rust = readFileSync(new URL('../src-tauri/src/keymap.rs', import.meta.url), 'utf8');
  const start = rust.indexOf('const MAC_CODES');
  const table = rust.slice(start, rust.indexOf('];', start));
  const rustKeys = [...table.matchAll(/\("([A-Za-z0-9]+)", 0x/g)].map(m => m[1]).sort();
  assert.deepEqual(Object.keys(KEY_LABELS).sort(), rustKeys);
});

test('shortcut text', () => {
  assert.equal(shortcutText({ key: 'KeyZ', mods: ['cmd', 'shift'] }, true), '⇧⌘Z');
  assert.equal(shortcutText({ key: 'AltLeft', mods: [] }, true), '⌥');
  assert.equal(shortcutText({ key: 'AltLeft', mods: ['alt', 'cmd'] }, true), '⌘⌥');
  assert.equal(shortcutText(null, true), '');
});

test('Windows shortcut text and modifier labels', () => {
  assert.equal(shortcutText({ key: 'KeyZ', mods: ['ctrl', 'shift'] }, false), 'Ctrl+Shift+Z');
  assert.equal(shortcutText({ key: 'F4', mods: ['alt'] }, false), 'Alt+F4');
  assert.equal(shortcutText({ key: 'KeyD', mods: ['cmd'] }, false), 'Win+D');
  assert.equal(shortcutText({ key: 'ControlLeft', mods: [] }, false), 'Ctrl');
  assert.equal(shortcutText({ key: 'AltLeft', mods: ['alt', 'cmd'] }, false), 'Win+Alt');
  assert.equal(shortcutText({ key: 'Enter', mods: ['ctrl'] }, false), 'Ctrl+Enter');
  assert.equal(shortcutText({ key: 'Backspace', mods: [] }, false), 'Backspace');
  assert.equal(shortcutText({ key: 'Delete', mods: [] }, false), 'Delete');
  assert.equal(shortcutText({ key: 'Tab', mods: ['alt'] }, false), 'Alt+Tab');
  assert.equal(shortcutText({ key: 'Escape', mods: [] }, false), 'Esc');
  assert.equal(shortcutText({ key: 'NumLock', mods: [] }, false), 'Num Lock');
  assert.deepEqual(
    modifierChips(false).map(m => modifierChipLabel(m, false)),
    ['Ctrl', 'Alt', 'Shift', 'Win'],
  );
  assert.deepEqual(
    modifierChips(true).map(m => modifierChipLabel(m, true)),
    ['⌘ command', '⇧ shift', '⌥ option', '⌃ control'],
  );
});

test('isImeKey: Enter/Escape during IME composition belong to the IME', async () => {
  const { isImeKey } = await import('../src/js/keys.js');
  assert.equal(isImeKey({ key: 'Enter', isComposing: true }), true);
  assert.equal(isImeKey({ key: 'Enter', keyCode: 229 }), true);
  assert.equal(isImeKey({ key: 'Enter', isComposing: false, keyCode: 13 }), false);
});

test('a JIS keyboard shows what is printed on the key', () => {
  const text = (key, mac) => shortcutText({ key, mods: ['cmd'] }, mac, true);
  assert.deepEqual(['Equal', 'BracketLeft', 'BracketRight', 'Backslash', 'Quote', 'Minus', 'KeyZ'].map(k => text(k, true)),
    ['⌘^', '⌘@', '⌘[', '⌘]', '⌘:', '⌘-', '⌘Z']);
  assert.equal(text('Backslash', false), 'Win+]');
  assert.equal(text('Backquote', false), 'Win+半角/全角');
  assert.equal(shortcutText({ key: 'Backslash', mods: ['cmd'] }, true, false), '⌘\\');
});
