import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { MASTER_FIRST, MASTER_SECTIONS, MASTER_STEPS, MIDDLE, masterEditor, masterSets, masterStep } from '../src/js/master.js';

class FakeEl {
  constructor(tag) { Object.assign(this, { tag, children: [], attributes: {}, listeners: {}, className: '' }); }
  append(...c) { this.children.push(...c); }
  setAttribute(k, v) { this.attributes[k] = v; }
  addEventListener(k, f) { this.listeners[k] = f; }
}
const buttons = e => [...(e.tag === 'button' ? [e] : []), ...e.children.flatMap(buttons)];
const inputs = e => [...(e.tag === 'input' ? [e] : []), ...e.children.flatMap(inputs)];
const drawAll = (chosen, onChange = () => {}, kept = null) => {
  globalThis.document = { createElement: tag => new FakeEl(tag) };
  try { return masterEditor(chosen, onChange, undefined, kept); } finally { delete globalThis.document; }
};
const draw = (...args) => buttons(drawAll(...args));
const none = (...args) => inputs(drawAll(...args))[0];
const on = list => list.filter(b => b.attributes['aria-checked'] === 'true').map(b => b.attributes['aria-label']);

const rust = readFileSync(new URL('../src-tauri/src/master.rs', import.meta.url), 'utf8');

test('one thing is chosen for the MASTER knob, the strips until then', () => {
  assert.deepEqual(draw().map(b => b.attributes['aria-label']), ['ディスプレイ: 明るさ', 'ディスプレイ: 表示内容', 'ディスプレイ: バー表示', 'チートシート: 大きさ', 'チートシート: 不透明度']);
  assert.deepEqual([on(draw()), none().checked], [['ディスプレイ: バー表示'], false]);
  assert.deepEqual(on(draw('light')), ['ディスプレイ: 明るさ']);
  assert.deepEqual(on(draw('size')), ['チートシート: 大きさ']);
  assert.deepEqual([on(draw('none')), none('none').checked, none('size').checked], [[], true, false]);
});

test('only another choice is saved', () => {
  const picked = [], list = draw('strips', id => picked.push(id));
  for (const b of list) b.listeners.click();
  assert.deepEqual(picked, ['light', 'main', 'size', 'opacity']);
});

test('what was chosen before nothing comes back, and any can be pressed meanwhile', () => {
  const after = (chosen, kept, checked) => {
    const picked = [], tick = none(chosen, id => picked.push(id), kept);
    tick.checked = checked;
    tick.listeners.change();
    return picked;
  };
  assert.deepEqual(after('size', null, true), ['none']);
  assert.deepEqual(after('none', 'size', false), ['size']);
  assert.deepEqual([after('none', null, false), after('none', 'other', false)], [['strips'], ['strips']]);
  const picked = [];
  for (const b of draw('none', id => picked.push(id), 'size')) b.listeners.click();
  assert.deepEqual(picked, ['light', 'main', 'strips', 'size', 'opacity']);
});

test('the pictures of the strips are those in use', () => {
  const strips = MASTER_SECTIONS[0].rows.find(([id]) => id === 'strips')[2];
  const shown = used => strips('', used).map(p => ['5.6', '16.4'].map(y => p.includes(`y="${y}" width="14.8"`)));
  assert.deepEqual(shown([true, true]), [[false, false], [true, false], [true, true]]);
  assert.deepEqual(shown([true, false]), [[false, false], [true, false]]);
  assert.deepEqual(shown([false, true]), [[false, false], [false, true]]);
});

test('the brightness and the middle have a picture for each of their four steps, the others three, and those of the cheat sheet have the colour of the device', () => {
  for (const { name, rows } of MASTER_SECTIONS) {
    for (const [id, , pictures] of rows) {
      const list = pictures('#F0E8DD', [true, true]), count = ['light', 'main'].includes(id) ? 4 : 3;
      assert.equal(list.length, count);
      assert.equal(new Set(list).size, count);
      assert.equal(list.every(p => p.includes('#F0E8DD')), name === 'チートシート');
    }
  }
});

test('the names saved are those the app knows', () => {
  const known = rust.match(/pub enum MasterSwitch \{([\s\S]*?)\n\}/)[1].match(/^ {4}[A-Z]\w+/gm).map(n => n.trim()).map(n => n[0].toLowerCase() + n.slice(1));
  assert.deepEqual([...MASTER_SECTIONS.flatMap(s => s.rows.map(([id]) => id)), 'none'], known);
  assert.equal(MASTER_FIRST, rust.match(/const FIRST: Self = Self::(\w+);/)[1].toLowerCase());
  assert.match(rust, /#\[default\]\s+#\[serde\(other\)\]\s+None,/);
});

test('the icons of the middle have their orange parts, and nothing is lost', async () => {
  const { ACCENT, accented } = await import('../src/js/accent.js'), { ICONS } = await import('../src/js/icon-data.js');
  for (const [name, orange] of Object.entries(ACCENT)) {
    const drawn = accented(name);
    assert.equal(drawn.match(/class="accent"/g).length, orange.length, name);
    const parts = svg => svg.replaceAll(' class="accent"', '').match(/<\w[^>]*>/g).sort();
    assert.deepEqual(parts(drawn), parts(ICONS[name]), name);
  }
});

test('the middle of the screen goes through the same things as in the app', () => {
  const lcd = readFileSync(new URL('../src-tauri/src/lcd.rs', import.meta.url), 'utf8');
  assert.deepEqual(MIDDLE, JSON.parse(lcd.match(/const MIDDLE: \[&str; 4\] = (\[.*?\]);/)[1]));
});

test('the four steps are those of the app', () => {
  assert.deepEqual(MASTER_STEPS, JSON.parse(rust.match(/const STEPS: \[u8; 3\] = (\[.*?\]);/)[1]));
  assert.deepEqual([null, undefined, 0, 21, 22, 63, 64, 107, 108, 127].map(masterStep), [null, null, 0, 0, 1, 1, 2, 2, 3, 3]);
});

test('the device stands on the same ground in every size', () => {
  const size = MASTER_SECTIONS[1].rows.find(([id]) => id === 'size')[2];
  const feet = size('#F0E8DD', [true, true]).map(p => {
    const [, y, scale] = p.match(/class="sheet-side" transform="translate\(\S+ (\S+)\) scale\((\S+)\)/);
    return +(Number(y) + 26 * scale).toFixed(6);
  });
  assert.deepEqual(feet, [22, 22, 22]);
});

test('the lines under the knob are the section and the item chosen', () => {
  const [screen, sheets] = MASTER_SECTIONS.map(s => s.name);
  assert.deepEqual(['light', 'size', 'none', undefined].map(id => masterSets(id)), [[screen, '明るさ'], [sheets, '大きさ'], null, [screen, 'バー表示']]);
});

test('only the opacity has a line around its pictures, the same in all of them', () => {
  const lines = id => MASTER_SECTIONS[1].rows.find(([known]) => known === id)[2]('#F0E8DD', [true, true]).map(p => p.match(/<\/g>(<rect class="sheet-line".*?\/>)/)?.[1]);
  assert.deepEqual(lines('size'), [undefined, undefined, undefined]);
  const [first, ...rest] = lines('opacity');
  assert.ok(first);
  assert.deepEqual(rest, [first, first]);
});
