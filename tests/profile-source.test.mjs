import { test } from 'node:test';
import assert from 'node:assert/strict';
import { copyProfileBindings, copySources, findProfileForApp } from '../src/js/profile-source.js';

const key = { type: 'key', key: 'KeyP', mods: ['cmd'], hold: false };
const menu = { type: 'menu', path: ['ファイル', '保存'] };
const macro = (...steps) => ({ type: 'sequence', steps });

test('matches the target app, using the profile name only for profiles without an app', () => {
  const common = { id: 'common', name: '標準' };
  const explicit = { id: 'app:paint', name: 'Preview', app: 'C:\\Apps\\Paint.EXE' };
  const legacy = { id: 'app:notes', name: 'Notes' };
  const profiles = [common, explicit, legacy];
  assert.equal(findProfileForApp(profiles, 'paint'), explicit);
  assert.equal(findProfileForApp(profiles, 'Preview'), undefined);
  assert.equal(findProfileForApp(profiles, '/Applications/Notes.app/'), legacy);
  assert.equal(findProfileForApp(profiles, 'Notes.App'), undefined);
  assert.equal(findProfileForApp(profiles, '標準'), undefined);
  assert.equal(findProfileForApp(profiles, '/'), undefined);
});

test('offers the common profile as a source only once it has something', () => {
  const app = { id: 'app:finder', name: 'Finder', bindings: {} };
  const common = bindings => ({ id: 'common', name: '標準', bindings });
  const filled = common({ 'fm1/btn.HOME': { press: key } });
  assert.deepEqual(copySources([app, filled]), [app, filled]);
  assert.deepEqual(copySources([filled]), [filled]);
  assert.deepEqual(copySources([common({})]), []);
  assert.deepEqual(copySources([common({ 'fm1/btn.HOME': {} })]), []);
  assert.deepEqual(copySources([app, { id: 'common', name: '標準' }]), [app]);
});

test('a blank profile starts without bindings', () => {
  assert.deepEqual(copyProfileBindings(null, 'Preview'), {});
});

test('copies all device bindings and their settings independently', () => {
  const source = {
    id: 'common',
    bindings: {
      'fm1/btn.HOME': {
        label: 'ペン', icon: 'pen', highlight: '#FF0000', highlightStart: 0, highlightEnd: 1, press: key,
        longLabel: '鉛筆', longIconImage: 'a'.repeat(32), longHighlight: '#00FF00',
        longHighlightStart: 0, longHighlightEnd: 1, longPress: macro({ type: 'wait', ms: 50 }, key),
      },
      'fm1/knob.KNOB1:cw': { press: key, repeat: 4 },
      'smc-1/pad.1': { press: { ...key, hold: true } },
      'smc-2/pad.1': { label: 'ラベル' },
    },
  };
  const before = structuredClone(source.bindings);
  const copy = copyProfileBindings(source, 'Preview');
  assert.deepEqual(copy, before);
  copy['fm1/btn.HOME'].longPress.steps[1].mods.push('shift');
  copy['smc-2/pad.1'].label = '変更';
  assert.deepEqual(source.bindings, before);
});

test('clears menu slots and their decoration, leaving the other slot intact', () => {
  const source = {
    id: 'app:finder', name: 'Finder',
    bindings: {
      'fm1/btn.FX': { label: '保存', icon: 'save', press: menu },
      'fm1/knob.KNOB1:cw': { label: 'ズーム', press: menu, repeat: 4 },
      'fm1/btn.HOME': {
        label: '保存', iconImage: 'b'.repeat(32), highlight: '#FF0000', highlightStart: 0, highlightEnd: 2, press: menu,
        longLabel: 'ペン', longIcon: 'pen', longPress: key,
      },
      'smc-1/pad.1': {
        label: 'ペン', icon: 'pen', press: key,
        longLabel: '保存', longIconImage: 'c'.repeat(32), longHighlight: '#FF0000',
        longHighlightStart: 0, longHighlightEnd: 2, longPress: macro(menu),
      },
    },
  };
  const before = structuredClone(source);
  assert.deepEqual(copyProfileBindings(source, 'Preview'), {
    'fm1/btn.HOME': { longLabel: 'ペン', longIcon: 'pen', longPress: key },
    'smc-1/pad.1': { label: 'ペン', icon: 'pen', press: key },
  });
  assert.deepEqual(source, before);
});

test('drops menu steps in both slots and keeps the remaining macro order and labels', () => {
  const wait = { type: 'wait', ms: 20 };
  const text = { type: 'text', text: 'Patty' };
  const source = {
    id: 'app:finder', app: 'Finder',
    bindings: {
      'fm1/btn.HOME': {
        label: 'タップ', press: macro(menu, key, wait, menu, text),
        longLabel: '長押し', longPress: macro(text, menu, key),
      },
    },
  };
  assert.deepEqual(copyProfileBindings(source, 'Preview'), {
    'fm1/btn.HOME': { label: 'タップ', press: macro(key, wait, text), longLabel: '長押し', longPress: macro(text, key) },
  });
  assert.deepEqual(copyProfileBindings(source, '/System/Applications/Finder.app'), source.bindings);
});
