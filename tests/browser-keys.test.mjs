import { test } from 'node:test';
import assert from 'node:assert/strict';
import { blockBrowserKeys } from '../src/js/browser-keys.js';
import { recordShortcut } from '../src/js/keys.js';

function page() {
  const heard = {};
  globalThis.window = {
    addEventListener(type, handler) { heard[type] = handler; },
    removeEventListener(type) { delete heard[type]; },
  };
  return (type, code, held = {}) => {
    let stopped = false;
    heard[type]({ code, key: code, ...held, preventDefault() { stopped = true; }, stopPropagation() {} });
    return stopped;
  };
}

test('Windows keeps a reload away from every window, and lets undo and copying through', () => {
  const send = page();
  blockBrowserKeys(() => false);
  assert.deepEqual([send('keydown', 'F5'), send('keydown', 'KeyR', { ctrlKey: true })], [true, true]);
  assert.deepEqual([send('keydown', 'KeyZ', { ctrlKey: true }), send('keydown', 'KeyC', { ctrlKey: true }), send('keydown', 'KeyR')], [false, false, false]);
  assert.equal(send('keydown', 'KeyR', { ctrlKey: true, isComposing: true }), false);
  // Sent by other software, without the place on the keyboard.
  const sent = (key, held) => send('keydown', '', { key, ...held });
  assert.deepEqual([sent('F5'), sent('r', { ctrlKey: true }), sent('-', { ctrlKey: true })], [true, true, true]);
  assert.deepEqual([sent('z', { ctrlKey: true }), sent('r')], [false, false]);
  blockBrowserKeys(() => true);
  assert.equal(send('keydown', 'F5'), false);
});

test('a right click offers no reload on either system, and text fields keep copy and paste', () => {
  const send = page();
  for (const mac of [true, false]) {
    blockBrowserKeys(() => mac);
    assert.equal(send('contextmenu', '', { target: { tagName: 'svg' } }), true);
    assert.equal(send('contextmenu', '', { target: { tagName: 'INPUT', type: 'text' } }), false);
    assert.equal(send('contextmenu', '', { target: { tagName: 'INPUT', type: 'checkbox' } }), true);
    assert.equal(send('contextmenu', '', { target: { tagName: 'TEXTAREA' } }), false);
  }
});

test('modifiers released without another key are recorded together', async () => {
  const both = page();
  const recorded = recordShortcut();
  both('keydown', 'ControlLeft', { ctrlKey: true });
  both('keydown', 'AltLeft', { ctrlKey: true, altKey: true });
  both('keyup', 'ControlLeft', { altKey: true });
  both('keyup', 'AltLeft');
  assert.deepEqual(await recorded, { key: 'AltLeft', mods: ['ctrl'] });
  const alone = page();
  const one = recordShortcut();
  alone('keydown', 'ShiftLeft', { shiftKey: true });
  alone('keyup', 'ShiftLeft');
  assert.deepEqual(await one, { key: 'ShiftLeft', mods: [] });
});
