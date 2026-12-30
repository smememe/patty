import test from 'node:test';
import assert from 'node:assert/strict';
import { inPreset, ownerOfKey, presetFields, splitPreset, usedPreset } from '../src/js/preset.js';
import { copyProfileBindings } from '../src/js/profile-source.js';

const act = keys => ({ press: { type: 'shortcut', keys } });
const used = (device, sets) => usedPreset({ actionSets: { [device]: sets } }, device);

test('an FM-1 uses Top and the others use 1, or the nearest that is on', () => {
  // The same cases as in config.rs.
  assert.equal(usedPreset(undefined, 'fm1'), null);
  assert.equal(usedPreset({}, 'smc-1'), null);
  assert.equal(used('fm1', { on: ['left', 'right'] }), null); // the first one is Top
  assert.equal(used('fm1', { on: ['top', 'right'], home: 'left' }), 'top');
  assert.equal(used('fm1', { on: ['right'], home: 'left' }), null);
  assert.equal(used('fm1', { on: ['right'], off: ['left', 'top'], home: 'left' }), 'right');
  assert.equal(used('fm1-2', { on: ['left'], off: ['top'] }), 'left');
  assert.equal(used('smc-1', { on: ['top', 'right'] }), null);
  assert.equal(used('smc-1', { on: ['top', 'right'], off: ['left'] }), 'top');
  assert.equal(used('smc-1', { on: ['right'], off: ['left', 'top'] }), 'right');
});

test('what was picked before changes nothing', () => {
  const profile = { id: 'common', actionSets: { 'smc-1': { on: ['top'] } } };
  assert.equal(usedPreset({ ...profile, setsInUse: { 'smc-1': 'top' } }, 'smc-1'), null);
});

test('a copy of a profile takes along the sets that are not used', () => {
  const source = {
    id: 'app:csp', name: 'CSP', app: 'CSP',
    bindings: { 'fm1/btn.FX': act('a'), '@left:fm1/btn.FX': act('b'), '@top:smc-1/pad.1': act('c') },
    actionSets: { fm1: { on: ['left'], names: { left: 'カラー' } }, 'smc-1': { on: [], off: ['top'] } },
  };
  assert.deepEqual(copyProfileBindings(source, 'Photoshop'), source.bindings);
  assert.deepEqual(presetFields(source), { actionSets: source.actionSets });
  assert.notEqual(presetFields(source).actionSets, source.actionSets);
  assert.deepEqual(presetFields(null), { actionSets: {} });
});

test('a key tells its device and its set', () => {
  assert.equal(inPreset('fm1', null), 'fm1');
  assert.equal(inPreset('fm1', 'left'), '@left:fm1');
  assert.deepEqual(splitPreset('@right:app:csp'), ['app:csp', 'right']);
  assert.deepEqual(splitPreset('app:csp'), ['app:csp', null]);
  assert.deepEqual(ownerOfKey('@left:fm1/btn.PLAY/STOP'), ['fm1', 'left']);
  assert.deepEqual(ownerOfKey('smc-1/pad.1'), ['smc-1', null]);
});
