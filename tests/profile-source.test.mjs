import { test } from 'node:test';
import assert from 'node:assert/strict';
import { copyProfileBindings, copySources, findProfileForApp, menuPasteRefusal, usesMenu } from '../src/js/profile-source.js';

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
      'fm1/knob.KNOB1:cw': { press: key },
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
      'fm1/knob.KNOB1:cw': { label: 'ズーム', press: menu },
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

test('a menu item is found by itself and as a step of a macro', () => {
  const menu = { type: 'menu', path: ['編集', '変形'] };
  const key = { type: 'key', key: 'KeyA', mods: [], hold: false };
  assert.equal(usesMenu(menu), true);
  assert.equal(usesMenu({ type: 'sequence', steps: [key, menu] }), true);
  assert.equal(usesMenu({ type: 'sequence', steps: [key] }), false);
  assert.equal(usesMenu(key), false);
  assert.equal(usesMenu(undefined), false);
});

test('a menu item is only pasted into a profile of the app it is from', () => {
  const menu = { type: 'menu', path: ['編集', '変形'] };
  const key = { type: 'key', key: 'KeyA', mods: [], hold: false };
  const macro = { type: 'sequence', steps: [key, menu] };
  const csp = { app: '/Applications/CLIP STUDIO PAINT.app', name: 'CLIP STUDIO PAINT' };
  const to = (app, id = 'p1') => ({ id, name: app, app });
  const other = 'は、CLIP STUDIO PAINTのプロファイルで設定してください';
  assert.equal(menuPasteRefusal([menu], csp, to('Safari')), other);
  assert.equal(menuPasteRefusal([key, macro], csp, to('Safari')), other);
  assert.equal(menuPasteRefusal([key, undefined], csp, to('Safari')), null);
  assert.equal(menuPasteRefusal([menu], csp, to('CLIP STUDIO PAINT')), null);
  assert.equal(menuPasteRefusal([menu], csp, { id: 'p1', name: 'clip studio paint' }), null, 'an old profile has only a name');
  assert.equal(menuPasteRefusal([menu], null, to('Safari')), null, 'copied in 標準: the app is not known');
  assert.equal(menuPasteRefusal([menu], csp, to(undefined, 'common')), other);
  assert.equal(menuPasteRefusal([menu], null, to(undefined, 'common')), 'は、メニューを選択したアプリケーションのプロファイルで設定してください');
});

test('another version of the same app takes them', () => {
  const menu = { type: 'menu', path: ['File'] };
  const pasted = (a, b) => menuPasteRefusal([menu], { app: a, name: a }, { id: 'p1', name: b, app: b }) === null;
  assert.equal(pasted('Adobe Photoshop 2026', 'Adobe Photoshop 2027'), true);
  assert.equal(pasted('Adobe Photoshop 2026', 'Adobe Photoshop (Beta)'), true);
  assert.equal(pasted('Ableton Live 12 Suite', 'Ableton Live 11 Suite'), true);
  assert.equal(pasted('Adobe Photoshop 2026', 'Adobe Illustrator 2026'), false);
  assert.equal(pasted('2048', '1984'), false);
  assert.equal(pasted('2048', '2048 (Beta)'), true);
});

test('a copy for another version of the same app keeps the menu items', () => {
  const bindings = { 'fm1/btn.FX': { label: '保存', press: menu, longPress: macro(key, menu) } };
  const source = { id: 'p1', name: 'Adobe Photoshop 2026', app: 'Adobe Photoshop 2026', bindings };
  assert.deepEqual(copyProfileBindings(source, 'Adobe Photoshop 2027'), bindings);
  assert.deepEqual(copyProfileBindings(source, 'Adobe Illustrator 2026'), { 'fm1/btn.FX': { longPress: macro(key) } });
});

test('a copy for another app has no menu steps still to be set, nor what was there before', () => {
  const text = { type: 'text', text: 'a' };
  const menu = { type: 'menu', path: [] };
  const macro = (...steps) => ({ type: 'sequence', steps });
  const source = { id: 'app:a', name: 'A', app: 'A', bindings: {
    menu: { press: macro(text), pressDraft: macro(text, menu) },
    unset: { press: macro(text), pressDraft: macro(text, menu, { type: 'open', target: '', was: [text] }) },
    former: { pressDraft: { type: 'open', target: '', was: [{ type: 'url', url: 'https://example.com/' }] } },
  } };
  assert.deepEqual(copyProfileBindings(source, 'B'), {
    menu: { press: macro(text) },
    unset: { press: macro(text), pressDraft: macro(text, { type: 'open', target: '' }) },
  });
});
