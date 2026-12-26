import test from 'node:test';
import assert from 'node:assert/strict';
import { givenName, hasActions, hasPresets, inPreset, knobOnSheet, madePresets, makePreset, ownerOfKey, presetAt, presetFields, presetInUse, presetName, presetSources, presetState, renamePreset, setsOf, setsOnSheet, sideOf, splitPreset, usePreset } from '../src/js/preset.js';

const act = keys => ({ press: { type: 'shortcut', keys } });
const base = { id: 'app:csp', name: 'CSP', bindings: { 'fm1/btn.PLAY/STOP': act('a'), 'smc-1/pad.1': act('b') } };
const fm1 = p => setsOf(p, 'fm1'), smc = p => setsOf(p, 'smc-1');

test('a preset starts as a copy of the first one, on its own device only', () => {
  const p = makePreset(base, 'fm1', 'left', null, 'top');
  assert.deepEqual(p.bindings, { ...base.bindings, '@left:fm1/btn.PLAY/STOP': act('a') });
  assert.equal(presetState(fm1(p), 'left'), 'on');
  assert.equal(presetState(fm1(p), 'right'), 'none');
  assert.equal(presetState(smc(p), 'left'), 'none');
  assert.ok(!hasPresets(smc(p)));
  assert.deepEqual(makePreset(base, 'fm1', 'right').bindings, base.bindings);
  assert.equal(base.actionSets, undefined);

  // The other device gets its own, and neither touches the other.
  const both = makePreset(p, 'smc-1', 'top', null);
  assert.deepEqual(both.actionSets.fm1, p.actionSets.fm1);
  assert.deepEqual(both.bindings, { ...p.bindings, '@top:smc-1/pad.1': act('b') });
  assert.deepEqual(both.actionSets['smc-1'], { on: ['top'], off: [], names: {} });
});

test('one side can be turned off by itself, and keeps its actions', () => {
  const p = makePreset(makePreset(base, 'fm1', 'left', null), 'fm1', 'right', null), off = usePreset(p, 'fm1', 'left', false);
  assert.deepEqual(off.bindings, p.bindings);
  assert.equal(presetState(fm1(off), 'left'), 'off');
  assert.ok(madePresets(fm1(usePreset(makePreset(base, 'fm1', 'left'), 'fm1', 'left', false))));
  assert.ok(!madePresets(fm1(base)));
  assert.equal(presetInUse(fm1(off), 'left'), null);
  assert.equal(presetInUse(fm1(off), 'right'), 'right');
  assert.equal(presetInUse(fm1(usePreset(off, 'fm1', 'left', true)), 'left'), 'left');
});

test('the knob on a sheet stays as it was where there is nothing to switch to', () => {
  const p = makePreset(base, 'fm1', 'left', null);
  assert.deepEqual(knobOnSheet(fm1(p), 'left'), { used: 'left', title: 'Left' });
  assert.equal(knobOnSheet(fm1(base), null), null);
  assert.equal(knobOnSheet(fm1(usePreset(p, 'fm1', 'left', false)), null), null);
  assert.equal(setsOnSheet(fm1(p), 'left'), null);
});

test('making one again replaces only its own actions, and keeps its name', () => {
  const made = ['left', 'right'].reduce((p, side) => makePreset(p, 'fm1', side, null), makePreset(base, 'smc-1', 'top', null));
  const p = usePreset(renamePreset(made, 'fm1', 'left', 'モノクロ'), 'fm1', 'left', false);
  assert.ok(hasActions(p, 'fm1', 'left'));
  const next = makePreset(p, 'fm1', 'left');
  assert.ok(!hasActions(next, 'fm1', 'left'));
  assert.equal(Object.keys(next.bindings).length, 4);
  assert.ok(hasActions(next, 'smc-1', 'top'));
  assert.equal(presetName(fm1(next), 'left'), 'モノクロ');
  assert.deepEqual([presetState(fm1(next), 'left'), presetState(fm1(next), 'right')], ['on', 'on']);
});

test('every preset can be named, and empty gives its own name back', () => {
  const p = renamePreset(renamePreset(base, 'fm1', null, 'カラー'), 'fm1', 'left', ' モノクロ ');
  assert.deepEqual([null, 'left', 'right'].map(x => presetName(fm1(p), x)), ['カラー', 'モノクロ', 'Right']);
  assert.equal(presetName(fm1(renamePreset(p, 'fm1', null, '')), null), 'Top');
  assert.equal(presetName(smc(p), null), '1');
});

test('names of sheets and keys come apart again', () => {
  for (const preset of [null, 'left', 'top', 'right']) assert.deepEqual(splitPreset(inPreset('app:a@b', preset)), ['app:a@b', preset]);
  assert.deepEqual(ownerOfKey('@right:fm1/btn.PLAY/STOP'), ['fm1', 'right']);
  assert.deepEqual(ownerOfKey('fm1/btn.PLAY/STOP'), ['fm1', null]);
});

test('version 1.1.0 does not take a key in a preset for another unit', () => {
  // `isUnitOf` there reads the id before the slash.
  assert.ok(!inPreset('smc-pad-pocket-abc', 'left').startsWith('smc-pad-pocket'));
});

test('a preset can be copied from any other one that has an action', () => {
  const p = makePreset(base, 'fm1', 'left');
  assert.deepEqual(presetSources(p, 'fm1', 'right'), [null]);
  p.bindings['@left:fm1/btn.FX'] = act('m');
  assert.deepEqual(presetSources(usePreset(p, 'fm1', 'left', false), 'fm1', 'right'), ['left', null]);
  const copied = makePreset(p, 'fm1', 'right', 'left');
  assert.deepEqual(copied.bindings['@right:fm1/btn.FX'], act('m'));
  assert.equal(copied.bindings['@right:fm1/btn.PLAY/STOP'], undefined);
  assert.deepEqual(presetSources({ id: 'x', bindings: {} }, 'fm1', 'left'), []);
});

test('the only preset goes with the knob, and takes its name from the side', () => {
  const sets = fm1(base);
  for (const [side, name] of [['left', 'Left'], ['top', 'Top'], ['right', 'Right']]) {
    assert.equal(sideOf(sets, null, side), side);
    assert.equal(presetAt(sets, side, side), null);
    assert.equal(presetName(sets, null, side), name);
    assert.equal(presetInUse(sets, side), null);
  }
  assert.equal(presetName(fm1(renamePreset(base, 'fm1', null, 'カラー', 'left')), null, 'right'), 'カラー');
  assert.equal(sideOf(sets, null, null), 'top'); // not known
});

test('any one can be turned off but the last, and the nearest is used in its place', () => {
  const all = makePreset(makePreset(base, 'fm1', 'top', null, 'left'), 'fm1', 'right', null, 'left'); // the first one is on the left
  const used = p => ['left', 'top', 'right', null].map(side => sideOf(fm1(p), presetInUse(fm1(p), side)));
  const off = (p, ...presets) => presets.reduce((q, preset) => usePreset(q, 'fm1', preset, false), p);
  assert.deepEqual(used(all), ['left', 'top', 'right', 'top']);
  assert.deepEqual(used(off(all, null)), ['top', 'top', 'right', 'top']);
  assert.deepEqual(used(off(all, 'top')), ['left', 'left', 'right', 'left']);
  assert.deepEqual(used(off(all, null, 'top')), ['right', 'right', 'right', 'right']);
  assert.deepEqual(off(all, null, 'top', 'right'), off(all, null, 'top'));
  assert.equal(usePreset(base, 'fm1', null, false), base);
  assert.ok(!hasPresets(fm1(off(all, null, 'top'))));
  // Nothing is moved, and it comes back as it was.
  assert.deepEqual(off(all, null).bindings, all.bindings);
  assert.equal(presetState(fm1(off(all, null)), null), 'off');
  assert.deepEqual(used(usePreset(off(all, null), 'fm1', null, true)), used(all));
  // Made again it is on, and has no mark of its own.
  const again = makePreset(off(all, null), 'fm1', null, 'top', 'left');
  assert.deepEqual([again.actionSets.fm1.on, again.actionSets.fm1.off, again.actionSets.fm1.home], [['top', 'right'], [], 'left']);
  assert.deepEqual(again.bindings['fm1/btn.PLAY/STOP'], act('a'));

  const two = usePreset(makePreset(base, 'smc-1', 'right', null), 'smc-1', null, false);
  assert.equal(presetInUse(smc(two), undefined), 'right');
  assert.equal(setsOnSheet(smc(two), 'right'), null);
  assert.deepEqual(setsOnSheet(smc(makePreset(two, 'smc-1', 'top')), 'top').map(s => s.number), ['2', '3']);
});

test('with a second one, the first stays where the knob was', () => {
  const p = makePreset(base, 'fm1', 'top', null, 'left'), sets = fm1(p);
  assert.equal(sets.home, 'left');
  assert.deepEqual(p.bindings['@top:fm1/btn.PLAY/STOP'], act('a'));
  for (const turned of ['left', 'top', 'right']) assert.equal(sideOf(sets, null, turned), 'left');
  assert.deepEqual(['left', 'top', 'right', null].map(side => presetInUse(sets, side)), [null, 'top', 'top', 'top']); // the nearest
  assert.deepEqual(knobOnSheet(sets, null), { used: 'left', title: 'Left' });
  // A third one leaves it there, and so does turning the others off.
  assert.equal(fm1(makePreset(p, 'fm1', 'right', undefined, 'right')).home, 'left');
  assert.equal(sideOf(fm1(usePreset(p, 'fm1', 'top', false)), null, 'right'), 'left');
  assert.equal(presetFields(p).actionSets.fm1.home, 'left');
  assert.deepEqual(presetSources(p, 'fm1', 'right', 'right'), [null, 'top']);
});

test('without the knob they are 1, 2 and 3, and the first one is always 1', () => {
  const p = renamePreset(makePreset(base, 'smc-1', 'right', null, 'left'), 'smc-1', null, 'カラー'), sets = smc(p);
  assert.equal(sets.home, undefined);
  for (const turned of ['left', 'top', 'right', null]) assert.equal(sideOf(sets, null, turned), 'left');
  assert.deepEqual([null, 'top', 'right'].map(x => presetName(sets, x)), ['1 カラー', '2', '3']);
  assert.equal(givenName(sets, null), 'カラー');
  assert.equal(presetInUse(sets, undefined), null);
  assert.equal(knobOnSheet(sets, 'right'), null);
  // On the cheat sheet, those that can be picked.
  assert.deepEqual(setsOnSheet(sets, 'right'), [{ side: 'left', number: '1', used: false }, { side: 'right', number: '3', used: true }]);
  assert.equal(setsOnSheet(smc(base), null), null);
});
