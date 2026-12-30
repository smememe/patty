import { readFileSync } from 'node:fs';
// node --test tests/float.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { SCREEN_RIM } from '../src/js/render.js';
import { createFloatSync, floatBinding, floatHits, floatIconIds, floatScreen, floatShows } from '../src/js/float.js';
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

test('each device has one sheet for a profile, with the set it uses', async () => {
  const c = make();
  c.profiles[0].actionSets = { 'smc-1': { on: ['top'], off: ['left'], names: {} } };
  c.profiles[0].bindings['@top:smc-1/a'] = { label: '2' };
  assert.deepEqual(floatBinding(c, 'common', 'smc-1/a'), { label: '2' });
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
  assert.deepEqual(told[0], ['common', 'app:x']);
  assert.deepEqual(sent.sort(), ['fm1 app:x', 'fm1 common', 'smc-1 app:x', 'smc-1 common']);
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
  assert.equal(actionText(blankAction('memo')), 'フロートメモ');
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
  assert.deepEqual([knob.tap, knob.icon], ['フロートメモ', null]);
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
  assert.deepEqual(availableActionTypes({ ...all, allowMenu: true }).map(t => t.id), ['key', 'menu', 'mouse', 'music']);
  assert.deepEqual(availableActionTypes({ ...all, allowMenu: false }).map(t => t.name), ['ショートカット', 'マウス', '音量']);
  assert.deepEqual([knobVolume('fm1/knob.KNOB1:cw').key, knobVolume('fm1/knob.KNOB1:ccw').key], ['volumeUp', 'volumeDown']);
});

test('floatScreen is the inside of the rim of the screen, and only for a device with one', () => {
  const svg = { getAttribute: () => '10 20 400 200' };
  const rim = SCREEN_RIM / 2;
  const layout = { shapes: [{ style: 'body', x: 0, y: 0, w: 400, h: 200 }, { style: 'dashed', x: 110 - rim, y: 70 - rim, w: 100 + 2 * rim, h: 100 + 2 * rim }] };
  assert.deepEqual(floatScreen(svg, layout), { x: 0.25, y: 0.25, w: 0.25, h: 0.5 });
  assert.equal(floatScreen(svg, { shapes: [layout.shapes[0]] }), null);
});

test('floatHits finds the assigned controls, and both titles of a knob', () => {
  const face = (tagName, attrs) => ({ tagName, getAttribute: n => attrs[n] });
  const split = ['key.2'];
  const control = (id, f) => ({ getAttribute: () => id, querySelector: s => (s === '.face-long' ? (split.includes(id) ? f : null) : f) });
  const svg = {
    getAttribute: () => '10 20 100 200',
    querySelectorAll: () => [
      control('key.1', face('rect', { x: 20, y: 40, width: 30, height: 50, rx: 5 })),
      control('key.2', face('rect', { x: 60, y: 40, width: 30, height: 50, rx: 5 })),
      control('knob.A', face('circle', { cx: 60, cy: 100, r: 20 })),
    ],
  };
  const titles = { 'key.1': { tap: null, icon: 'x' }, 'knob.A:ccw': { tap: 'A' } };
  const hits = floatHits(svg, 'fm1', k => titles[k] ?? null);
  assert.deepEqual(hits.map(h => h.key), ['fm1/key.1', 'fm1/knob.A:ccw', 'fm1/knob.A:ccw']);
  // A name without an action cannot be pressed; the other half of the button still can.
  const grey = { 'key.1': { tap: 'A', tapNoAction: true }, 'key.2': { tap: 'A', tapNoAction: true, long: 'B' }, 'knob.A:cw': { tap: 'A', tapNoAction: true } };
  assert.deepEqual(floatHits(svg, 'fm1', k => grey[k] ?? null).map(h => h.key), ['fm1/key.2']);
  // Drawn in two halves, each runs its own; on a dark control the shade is light.
  const both = floatHits(svg, 'fm1', k => (k === 'key.2' ? { tap: 'A', long: 'B' } : null), { key: '#3A3533' });
  const half = { key: 'fm1/key.2', x: 0.5, w: 0.3, h: 0.125, r: 0.05, light: true };
  assert.deepEqual(both.slice(0, 2), [{ ...half, y: 0.1, half: 'top' }, { ...half, y: 0.225, half: 'bottom' }]);
  const only = long => floatHits(svg, 'fm1', k => (k === 'key.2' ? { tap: 'A', long: 'B', longNoAction: !long, tapNoAction: long } : null)).map(h => h.half);
  assert.deepEqual([only(true), only(false)], [['bottom'], ['top']]);
  assert.deepEqual(hits[0], { key: 'fm1/key.1', x: 0.1, y: 0.1, w: 0.3, h: 0.25, r: 0.05 });
  // Below the knob, centred on it.
  assert.ok(Math.abs(hits[1].x + hits[1].w / 2 - 0.5) < 1e-9);
  assert.ok(hits[1].y * 200 + 20 > 120);
});

test('the sides of a knob run its directions, with a gap to the next knob', () => {
  const layout = JSON.parse(readFileSync(new URL('../src/layouts/fm1.json', import.meta.url)));
  const at = (knobs, assigned, theme) => {
    const svg = {
      getAttribute: () => '0 0 1000 1000',
      querySelectorAll: s => (s === '[data-set]' ? [] : knobs.map(k => ({
        getAttribute: () => k.id,
        querySelector: q => (q === '.face' ? { tagName: 'circle', getAttribute: a => ({ cx: k.x, cy: k.y, r: k.r })[a] } : null),
      }))),
    };
    const hits = floatHits(svg, 'fm1', assigned, theme);
    const find = (x, y) => hits.find(h => x / 1000 >= h.x && x / 1000 < h.x + h.w && y / 1000 >= h.y && y / 1000 < h.y + h.h)?.key.replace('fm1/knob.', '') ?? null;
    return { hits, find };
  };
  const knobs = layout.controls.filter(c => c.kind === 'knob');
  const { hits, find } = at(knobs, id => (id.startsWith('knob.MASTER') ? null : { tap: 'とても長い名前のアクション' }));
  for (const { id, x, y, inactive } of knobs) {
    const name = id.replace('knob.', '');
    const [cw, ccw] = inactive ? [null, null] : [`${name}:cw`, `${name}:ccw`];
    // As far out as the knob is wide, and no further.
    assert.deepEqual([1, 39, 41].map(d => find(x + d, y)), [cw, cw, null], name);
    assert.deepEqual([1, 39, 41].map(d => find(x - d, y)), [ccw, ccw, null], name);
    // A title runs what it says on both sides.
    assert.deepEqual([find(x - 20, y + 33), find(x + 20, y + 33)], [cw, cw], name);
    assert.deepEqual([find(x - 20, y + 48), find(x + 20, y + 48)], [ccw, ccw], name);
  }
  const overlap = (a, b) => Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x) > 1e-9 && Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y) > 1e-9;
  assert.ok(hits.every((a, i) => hits.slice(i + 1).every(b => !overlap(a, b))));
  // Knobs close together reach less far, and a direction without an action does not react.
  const close = at([{ id: 'knob.A', x: 100, y: 100, r: 20 }, { id: 'knob.B', x: 160, y: 100, r: 20 }], id => (id === 'knob.A:ccw' ? { tap: 'A', tapNoAction: true } : { tap: 'A' }), { body: '#222222' });
  assert.deepEqual([90, 110, 130, 150, 170].map(x => close.find(x, 100)), [null, 'A:cw', null, 'B:ccw', 'B:cw']);
  // MASTER runs nothing, whatever is left in the settings for it.
  assert.deepEqual(at(knobs.filter(k => k.id === 'knob.MASTER'), () => ({ tap: 'A' })).hits, []);
  // An icon before the name can be pressed as well.
  const wide = more => at([{ id: 'knob.A', x: 100, y: 100, r: 20 }], () => ({ tap: 'コピー', ...more })).hits[0].w * 1000;
  assert.equal(Math.round(wide({ icon: 'copy' }) - wide({})), 17);
  // The title of a knob comes first, then its side.
  assert.deepEqual(close.hits.slice(0, 2).map(h => Boolean(h.overKnob)), [false, true]);
  // On a dark body, darkening would not show.
  assert.ok(close.hits.every(h => h.light));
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
