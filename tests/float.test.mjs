// node --test tests/float.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createFloatSync, floatBinding, floatEdge, floatHits, floatIconIds, floatSheet, floatSheets, floatShows } from '../src/js/float.js';
import { knobOnSheet } from '../src/js/preset.js';
import { DEVICE_THEMES } from '../src/js/device-themes.js';
import { printDisplayEntry } from '../src/js/cheatsheet.js';
import { actionText, availableActionTypes, availableStepTypes, blankAction, isComplete, isKnobKey, knobVolume } from '../src/js/actions-ui.js';

const make = () => ({
  devices: [{ id: 'fm1', name: 'FM-1' }, { id: 'smc-1', name: '' }],
  profiles: [
    { id: 'common', bindings: { 'fm1/a': { label: '共通', iconImage: 'i1' }, 'fm1/b': { label: 'B' } } },
    { id: 'app:x', bindings: { 'fm1/a': { label: 'X', longIconImage: 'i2' } } },
  ],
});
const tick = ms => new Promise(r => setTimeout(r, ms));

test('floatBinding reads only the chosen profile', () => {
  const c = make();
  assert.deepEqual(floatBinding(c, 'app:x', 'fm1/a'), c.profiles[1].bindings['fm1/a']);
  assert.equal(floatBinding(c, 'app:x', 'fm1/b'), null);
  assert.deepEqual(floatBinding(c, 'common', 'fm1/b'), { label: 'B' });
  assert.equal(floatBinding(c, 'app:x', 'fm1/z'), null);
  assert.deepEqual(floatIconIds(c), ['i1', 'i2']);
});

test('where the knob is on a side without a set, there is a sheet with the knob there and the set in use', () => {
  const c = make();
  c.profiles[0].actionSets = { fm1: { on: ['top', 'right'], off: ['left'], names: {}, home: 'left' } };
  c.profiles[0].bindings['@top:fm1/a'] = { label: 'T' };
  assert.deepEqual(floatSheets(c, 'fm1'), ['common', '@top:common', '@right:common', '@left:common', 'app:x']);
  const { preset, at } = floatSheet(c, '@left:common', 'fm1');
  assert.deepEqual([preset, at], ['top', 'left']);
  assert.deepEqual(floatBinding(c, '@left:common', 'fm1/a'), { label: 'T' });
  assert.deepEqual(knobOnSheet(floatSheet(c, '@left:common', 'fm1').sets, preset, at), { used: 'top', title: 'Top', at: 'left' });
  // On again it is a sheet of its own, and nothing is missing.
  c.profiles[0].actionSets.fm1.off = [];
  assert.deepEqual(floatSheets(c, 'fm1'), ['common', '@top:common', '@right:common', 'app:x']);
  // With one that can be used there is nothing to show.
  c.profiles[0].actionSets.fm1 = { on: ['top'], off: ['left'], names: {}, home: 'left' };
  assert.deepEqual(floatSheets(c, 'fm1'), ['common', '@top:common', 'app:x']);
});

test('each device has a sheet for each of its own action sets', async () => {
  const c = make();
  c.profiles[0].actionSets = { 'smc-1': { on: ['top'], off: ['right'], names: {} } };
  c.profiles[0].bindings['@top:smc-1/a'] = { label: '2' };
  assert.deepEqual(floatSheets(c, 'fm1'), ['common', 'app:x']);
  assert.deepEqual(floatSheets(c, 'smc-1'), ['common', '@top:common', 'app:x']);
  assert.deepEqual(floatBinding(c, '@top:common', 'smc-1/a'), { label: '2' });
  const sent = [], told = [];
  const sync = createFloatSync({
    getConfig: () => c,
    delayMs: 1,
    loadIcons: async () => ({}),
    sendDevices: async (_, sheets) => { told.push(sheets); },
    sendImage: async (d, p) => { sent.push(`${d} ${p}`); },
    picture: (cfg, d, p) => ({ key: JSON.stringify(floatBinding(cfg, p, `${d.id}/a`)), render: async () => 'png' }),
  });
  sync.setOn(true);
  await tick(30);
  assert.deepEqual(told[0], ['common', 'app:x', 'smc-1/@top:common']);
  assert.deepEqual(sent.sort(), ['fm1 app:x', 'fm1 common', 'smc-1 @top:common', 'smc-1 app:x', 'smc-1 common']);
});

test('pictures are made while off too, and only the changed ones again', async () => {
  const c = make();
  const sent = [];
  let fail = false;
  const errors = [];
  const sync = createFloatSync({
    getConfig: () => c,
    delayMs: 5,
    loadIcons: async () => ({}),
    sendDevices: async () => {},
    sendImage: async (d, p) => { if (fail) throw new Error('x'); sent.push(`${d} ${p}`); },
    picture: (cfg, d, p) => ({ key: JSON.stringify(floatBinding(cfg, p, `${d.id}/a`)), render: async () => 'png' }),
    onError: e => errors.push(e),
  });
  sync.setOn(false);
  await tick(20);
  assert.deepEqual(sent, [], 'off: not right away');
  sync.changed();
  await tick(20);
  assert.equal(sent.length, 4, 'the tray can turn it on when there is no page');

  sync.setOn(true);
  await tick(20);
  assert.equal(sent.length, 4, 'they are there already');

  sent.length = 0;
  c.profiles[1].bindings['fm1/a'] = { label: '変更' };
  fail = true;
  sync.changed();
  await tick(20);
  assert.equal(errors.length, 1);
  fail = false;
  sync.changed();
  await tick(20);
  assert.deepEqual(sent, ['fm1 app:x'], 'a failed picture is tried again, the others are kept');
});

test('closing while off waits for the edited pictures only', async () => {
  const c = make();
  const sent = [];
  const sync = createFloatSync({
    getConfig: () => c,
    delayMs: 1,
    flushMs: -1,
    loadIcons: async () => ({}),
    sendDevices: async () => {},
    sendImage: async (d, p) => { sent.push(`${d} ${p}`); },
    picture: (cfg, d, p) => ({ key: JSON.stringify(floatBinding(cfg, p, `${d.id}/a`)), render: async () => 'png' }),
  });
  sync.setOn(false);
  await sync.flush();
  assert.deepEqual(sent, [], 'nothing was edited');
  sync.changed();
  await tick(20);
  assert.equal(sent.length, 4);
  sent.length = 0;
  c.profiles[1].bindings['fm1/a'] = { label: '変更' };
  await sync.flush();
  assert.deepEqual(sent, ['fm1 app:x']);
});

test('an edit before the first pictures are done is still drawn on closing', async () => {
  const c = make();
  const sent = [];
  const sync = createFloatSync({
    getConfig: () => c,
    flushMs: -1,
    loadIcons: async () => ({}),
    sendDevices: async () => {},
    sendImage: async (d, p) => { sent.push(`${d} ${p}`); },
    picture: (cfg, d, p) => ({ key: JSON.stringify(floatBinding(cfg, p, `${d.id}/a`)), render: async () => 'png' }),
  });
  sync.setOn(false);
  c.profiles[1].bindings['fm1/a'] = { label: '変更' };
  sync.changed();
  await sync.flush();
  assert.deepEqual(sent, ['fm1 app:x']);
});

test('nothing is drawn after it is stopped, until it goes on', async () => {
  const c = make();
  const sent = [];
  let release;
  const sync = createFloatSync({
    getConfig: () => c,
    delayMs: 1,
    loadIcons: async () => ({}),
    sendDevices: async () => {},
    sendImage: async (d, p) => { sent.push(`${d} ${p}`); },
    picture: (cfg, d, p) => ({ key: `${d.id} ${p}`, render: () => new Promise(done => { release = () => done('png'); }) }),
  });
  sync.setOn(false);
  sync.changed();
  await tick(20);
  const stopping = sync.stop();
  release();
  await stopping;
  assert.equal(sent.length, 1, 'only the one on its way');
  await sync.flush();
  sync.changed();
  await tick(20);
  assert.equal(sent.length, 1);
  sync.resume();
  await tick(20);
  release();
  await tick(5);
  assert.equal(sent.length, 2);
});

test('a failed picture is sent once more by itself', async () => {
  const c = make();
  let tries = 0;
  const errors = [];
  const sync = createFloatSync({
    getConfig: () => c,
    delayMs: 1,
    retryMs: 5,
    loadIcons: async () => { tries += 1; throw new Error('x'); },
    sendDevices: async () => {},
    sendImage: async () => {},
    picture: () => null,
    onError: e => errors.push(e),
  });
  sync.setOn(true);
  await tick(60);
  assert.equal(tries, 2);
  assert.equal(errors.length, 1);
});

test('memo action is macOS only, complete at once, and not offered in macros', () => {
  assert.equal(availableActionTypes({ allowFloat: true }).some(t => t.id === 'memo'), true);
  assert.equal(availableActionTypes({}).some(t => t.id === 'memo'), false);
  assert.equal(availableStepTypes({}).some(t => t.id === 'memo'), false);
  assert.deepEqual(blankAction('memo'), { type: 'memo' });
  assert.equal(isComplete(blankAction('memo')), true);
  assert.equal(actionText(blankAction('memo')), 'ウィンドウ');
});

test('WIP picture action is offered behind the more button, complete at once, and not in macros', () => {
  const offered = availableActionTypes({ allowFloat: true }).find(t => t.id === 'wip');
  assert.equal(offered.name, 'WIP画像');
  assert.ok(offered.icon);
  assert.equal(availableActionTypes({ allowFloat: true, knob: true }).some(t => t.id === 'wip'), false);
  assert.equal(availableStepTypes({}).some(t => t.id === 'wip'), false);
  assert.equal(isComplete(blankAction('wip')), true);
  assert.equal(actionText(blankAction('wip')), 'WIP画像');
});

test('an untitled floating window shows its icon instead of its name, on paper as on screen', () => {
  const memo = blankAction('memo');
  const text = a => actionText(a);
  const plain = printDisplayEntry({ press: memo, longPress: memo }, text);
  assert.deepEqual([plain.tap, plain.icon, plain.long, plain.longIcon], [null, 'floating-window', null, 'floating-window']);
  const knob = printDisplayEntry({ press: memo }, text, null, { textOnly: isKnobKey('fm1/knob.1:cw') });
  assert.deepEqual([knob.tap, knob.icon], ['ウィンドウ', null]);
  const titled = printDisplayEntry({ press: memo, label: '漢字' }, text);
  assert.deepEqual([titled.tap, titled.icon], ['漢字', null]);
  const key = printDisplayEntry({ press: { type: 'key', key: 'KeyP', mods: [] } }, text);
  assert.equal(key.icon, null);
});

test('music is the last kind of action offered', () => {
  const ids = availableActionTypes({ allowMenu: true, allowMusic: true, allowFloat: true }).map(t => t.id);
  assert.equal(ids.at(-1), 'music');
});

test('a knob only offers shortcuts, menus and the volume', () => {
  const all = { allowMusic: true, allowFloat: true, knob: true };
  assert.deepEqual(availableActionTypes({ ...all, allowMenu: true }).map(t => t.id), ['key', 'menu', 'music']);
  assert.deepEqual(availableActionTypes({ ...all, allowMenu: false }).map(t => t.name), ['ショートカット', '音量']);
  assert.deepEqual([knobVolume('fm1/knob.KNOB1:cw').key, knobVolume('fm1/knob.KNOB1:ccw').key], ['volumeUp', 'volumeDown']);
});

test('floatHits finds the assigned controls, both titles of a knob, and the buttons of the action sets', () => {
  const face = (tagName, attrs) => ({ tagName, getAttribute: n => attrs[n] });
  const control = (id, f) => ({ getAttribute: () => id, querySelector: () => f });
  const svg = {
    getAttribute: () => '10 20 100 200',
    querySelectorAll: selector => (selector === '[data-set]' ? [face('rect', { 'data-set': 'top', x: 20, y: 30, width: 20, height: 10 })] : [
      control('key.1', face('rect', { x: 20, y: 40, width: 30, height: 50, rx: 5 })),
      control('key.2', face('rect', { x: 60, y: 40, width: 30, height: 50, rx: 5 })),
      control('knob.A', face('circle', { cx: 60, cy: 100, r: 20 })),
    ]),
  };
  const titles = { 'key.1': { tap: null, icon: 'x' }, 'knob.A:ccw': { tap: 'A' } };
  const hits = floatHits(svg, 'fm1', k => titles[k] ?? null);
  assert.deepEqual(hits.map(h => h.key), ['fm1/key.1', 'fm1/knob.A:ccw', 'fm1/set:top']);
  assert.deepEqual(hits[2], { key: 'fm1/set:top', x: 0.1, y: 0.025, w: 0.2, h: 0.1, r: 0.05 });
  assert.deepEqual(hits[0], { key: 'fm1/key.1', x: 0.1, y: 0.1, w: 0.3, h: 0.25, r: 0.05 });
  // Below the knob, centred on it.
  assert.ok(Math.abs(hits[1].x + hits[1].w / 2 - 0.5) < 1e-9);
  assert.ok(hits[1].y * 200 + 20 > 120);
});

test('floatShows follows the chosen devices, or the first one when none is there', () => {
  const devices = [{ id: 'fm1' }, { id: 'smc-1' }];
  const up = view => devices.map(d => floatShows(view, devices, d.id));
  assert.deepEqual(up({ on: false, devices: ['fm1'] }), [false, false]);
  assert.deepEqual(up({ on: true, devices: [] }), [true, false]);
  assert.deepEqual(up({ on: true, devices: ['smc-1'] }), [false, true]);
  assert.deepEqual(up({ on: true, devices: ['fm1', 'smc-1'] }), [true, true]);
  assert.deepEqual(up({ on: true, devices: ['gone'] }), [true, false]);
  assert.equal(floatShows({ on: true, devices: ['gone'] }, devices, 'gone'), false);
  assert.equal(floatShows({ on: true, devices: [] }, [], 'fm1'), false);
});

test('floatEdge follows the body, and every colour of a device has an edge', () => {
  const layout = { shapes: [{ type: 'rect', style: 'body', x: 20, y: 20, w: 96, h: 76, r: 10 }] };
  const edge = floatEdge(layout, { bodyDepth: 20, pressableEdge: '#FF6A2B' });
  assert.deepEqual(edge, { color: 0xFF6A2B, x: 0.02, y: 0.02, w: 0.96, h: 0.96, r: 0.1 });
  assert.equal(floatEdge({ shapes: [] }, { pressableEdge: '#FF6A2B' }), null);
  for (const t of Object.values(DEVICE_THEMES).flat()) assert.match(t.pressableEdge, /^#[0-9A-F]{6}$/);
});

test('what the backend refuses stays a draft instead of being sent', () => {
  const text = n => ({ type: 'text', text: '😀'.repeat(n) });
  assert.equal(isComplete(text(100)), true);
  assert.equal(isComplete(text(101)), false);
  const macro = n => ({ type: 'sequence', steps: Array.from({ length: n }, () => text(1)) });
  assert.equal(isComplete(macro(10)), true);
  assert.equal(isComplete(macro(11)), false);
  const open = target => isComplete({ type: 'open', target });
  for (const ok of ['/Applications/Patty.app', 'C:\\a.exe', 'C:/a.exe', '\\\\server\\share']) assert.equal(open(ok), true, ok);
  for (const bad of ['~/Documents', 'Patty.app', 'C:a.exe', '/a\nb', '/' + 'a'.repeat(1024)]) assert.equal(open(bad), false, bad);
});

test('closing flushes pending pictures and prunes even when switched off', async () => {
  let devices = [{ id: 'a', name: 'A' }];
  const calls = [];
  const sync = createFloatSync({
    getConfig: () => ({ devices, profiles: [{ id: 'common' }] }),
    picture: () => ({ key: 'one', render: async () => 'png' }),
    loadIcons: async () => ({}),
    sendDevices: async rows => calls.push(rows.map(d => d.id)),
    sendImage: async id => calls.push(id),
  });
  sync.setOn(true);
  await sync.flush();
  sync.setOn(false);
  devices = [];
  sync.changed();
  await sync.flush();
  assert.deepEqual(calls, [['a'], 'a', []]);
});
