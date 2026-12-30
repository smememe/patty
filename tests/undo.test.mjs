import { test } from 'node:test';
import assert from 'node:assert/strict';
import { changedSlots, createUndo, dropsAction, isCopyKey, isCutKey, losesPicture, typesText, undoKey } from '../src/js/undo.js';

test('nothing to undo or redo at first', () => {
  const u = createUndo();
  assert.equal(u.state, 'empty');
  assert.equal(u.takeUndo(), null);
  assert.equal(u.takeRedo(), null);
  assert.equal(u.state, 'empty');
});

test('one change goes back and forth', () => {
  const u = createUndo();
  const entry = { before: 1, after: 2 };
  u.record(entry);
  assert.equal(u.state, 'undoable');
  assert.equal(u.takeRedo(), null);
  assert.equal(u.takeUndo(), entry);
  assert.equal(u.state, 'redoable');
  assert.equal(u.takeUndo(), null);
  assert.equal(u.takeRedo(), entry);
  assert.equal(u.state, 'undoable');
  assert.equal(u.takeUndo(), entry);
});

test('only the last change is kept', () => {
  const u = createUndo();
  const first = { n: 1 };
  const second = { n: 2 };
  u.record(first);
  u.record(second);
  assert.equal(u.takeUndo(), second);
  assert.equal(u.takeUndo(), null);
  // A new change after an undo drops what could be redone.
  u.record(first);
  assert.equal(u.takeRedo(), null);
  assert.equal(u.takeUndo(), first);
});

test('any other change empties it, from both states', () => {
  const u = createUndo();
  u.record({});
  u.clear();
  assert.equal(u.state, 'empty');
  assert.equal(u.takeUndo(), null);
  u.record({});
  u.takeUndo();
  u.clear();
  assert.equal(u.takeRedo(), null);
  assert.equal(u.state, 'empty');
});

const key = (k, mods = {}) => ({ key: k, metaKey: false, ctrlKey: false, shiftKey: false, altKey: false, repeat: false, ...mods });

test('the keys on macOS', () => {
  assert.equal(undoKey(key('z', { metaKey: true }), true), 'undo');
  assert.equal(undoKey(key('Z', { metaKey: true, shiftKey: true }), true), 'redo');
  assert.equal(undoKey(key('z', { ctrlKey: true }), true), null);
  assert.equal(undoKey(key('y', { metaKey: true }), true), null);
  assert.equal(undoKey(key('z', { metaKey: true, altKey: true }), true), null);
  assert.equal(undoKey(key('z', { metaKey: true, ctrlKey: true }), true), null);
  assert.equal(undoKey(key('z'), true), null);
});

test('the keys on Windows', () => {
  assert.equal(undoKey(key('z', { ctrlKey: true }), false), 'undo');
  assert.equal(undoKey(key('Z', { ctrlKey: true, shiftKey: true }), false), 'redo');
  assert.equal(undoKey(key('y', { ctrlKey: true }), false), 'redo');
  assert.equal(undoKey(key('y', { ctrlKey: true, shiftKey: true }), false), null);
  assert.equal(undoKey(key('z', { metaKey: true }), false), null);
  assert.equal(undoKey(key('z', { ctrlKey: true, altKey: true }), false), null);
});

test('text being typed keeps its own undo', () => {
  assert.equal(typesText({ tagName: 'INPUT', type: 'text' }), true);
  assert.equal(typesText({ tagName: 'INPUT', type: 'search' }), true);
  assert.equal(typesText({ tagName: 'INPUT', type: 'number' }), true);
  assert.equal(typesText({ tagName: 'INPUT' }), true);
  assert.equal(typesText({ tagName: 'TEXTAREA' }), true);
  assert.equal(typesText({ tagName: 'DIV', isContentEditable: true }), true);
  assert.equal(typesText({ tagName: 'INPUT', type: 'checkbox' }), false);
  assert.equal(typesText({ tagName: 'INPUT', type: 'range' }), false);
  assert.equal(typesText({ tagName: 'INPUT', type: 'text', readOnly: true }), false);
  assert.equal(typesText({ tagName: 'INPUT', type: 'text', disabled: true }), false);
  assert.equal(typesText({ tagName: 'BUTTON' }), false);
  assert.equal(typesText({ tagName: 'BODY' }), false);
  assert.equal(typesText(null), false);
});

test('taking an action away counts, editing one does not', () => {
  const k = { type: 'key', key: 'KeyZ' };
  assert.equal(dropsAction({ press: k }, null), true);
  assert.equal(dropsAction({ press: k, longPress: k }, { press: k }), true);
  assert.equal(dropsAction({ press: k, longPress: k }, { longPress: k }), true);
  assert.equal(dropsAction({ press: k, label: 'a' }, { press: k }), false);
  assert.equal(dropsAction({ press: k }, { press: { type: 'text', text: 'a' } }), false);
  assert.equal(dropsAction({ label: 'a' }, null), false);
  assert.equal(dropsAction(null, { press: k }), false);
  assert.equal(dropsAction(null, null), false);
});

test('a picture that is gone counts, one more does not', () => {
  assert.equal(losesPicture(['a', 'b'], ['a']), true);
  assert.equal(losesPicture(['a', 'b'], ['a', 'c']), true);
  assert.equal(losesPicture(['a'], ['a', 'b']), false);
  assert.equal(losesPicture(['a', 'b'], ['a', 'b']), false);
  assert.equal(losesPicture([], ['a']), false);
  // The same picture twice: one of them going still counts.
  assert.equal(losesPicture(['a', 'a'], ['a']), true);
  assert.equal(losesPicture(['a', 'a'], ['a', 'b']), true);
});

test('only the side that a change touched is named, so the other side keeps its unfinished action', () => {
  const text = { type: 'text', text: 'a' }, url = { type: 'url', url: 'https://example.com' };
  assert.deepEqual(changedSlots({ press: text }, null), ['press']);
  assert.deepEqual(changedSlots({ press: text, longPress: url }, { press: text }), ['longPress']);
  assert.deepEqual(changedSlots({ press: text, longPress: url }, null), ['press', 'longPress']);
  assert.deepEqual(changedSlots({ press: text, label: 'x' }, { press: text }), []);
  assert.deepEqual(changedSlots(null, null), []);
});

test('⌘C on macOS and Ctrl+C on Windows copy, without other modifiers', () => {
  const press = (extra, k = 'c') => ({ key: k, altKey: false, shiftKey: false, metaKey: false, ctrlKey: false, ...extra });
  assert.equal(isCopyKey(press({ metaKey: true }), true), true);
  assert.equal(isCopyKey(press({ ctrlKey: true }), true), false);
  assert.equal(isCopyKey(press({ ctrlKey: true }), false), true);
  assert.equal(isCopyKey(press({ metaKey: true }), false), false);
  assert.equal(isCopyKey(press({ metaKey: true, shiftKey: true }), true), false);
  assert.equal(isCopyKey(press({ ctrlKey: true, altKey: true }), false), false);
  assert.equal(isCopyKey(press({}), true), false);
  assert.equal(isCopyKey(press({ metaKey: true }, 'v'), true), false);
});

test('⌘X on macOS and Ctrl+X on Windows cut, without other modifiers', () => {
  const press = (extra, k = 'x') => ({ key: k, altKey: false, shiftKey: false, metaKey: false, ctrlKey: false, ...extra });
  assert.equal(isCutKey(press({ metaKey: true }), true), true);
  assert.equal(isCutKey(press({ ctrlKey: true }), true), false);
  assert.equal(isCutKey(press({ ctrlKey: true }), false), true);
  assert.equal(isCutKey(press({ metaKey: true, shiftKey: true }), true), false);
  assert.equal(isCutKey(press({}), true), false);
  assert.equal(isCutKey(press({ metaKey: true }, 'c'), true), false);
});
