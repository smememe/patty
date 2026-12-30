import test from 'node:test';
import assert from 'node:assert/strict';
import { searchIcons, unknownIconWords } from '../src/js/icon-search.js';
import { ICON_GROUPS, ICONS } from '../src/js/icon-data.js';

test('icons are found by Japanese names, readings and other words', () => {
  const cases = {
    'メール': 'mail', 'めーる': 'mail', 'ﾒｰﾙ': 'mail', '手紙': 'mail', 'ほぞん': 'save', 'ゴミ箱': 'trash-2',
    'ユーチューブ': 'video-play', 'youtube': 'video-play', 'ひづけ': 'calendar', '右クリック': 'mouse-click-right',
    'タスク': 'list-checks', 'チェックボックス': 'square-check', 'ほし': 'star-filled', 'calendar': 'calendar', '歯車': 'settings',
    'でぃすこーど': 'service-discord', 'Twitter': 'service-bird', 'インスタ': 'service-instagram', 'くりすた': 'service-clipstudio', 'エバーノート': 'letter-square-e', 'ノーション': 'letter-square-n', 'ピクシブ': 'letter-square-p', 'ブレンダー': 'letter-square-b',
  };
  for (const [query, name] of Object.entries(cases)) assert.ok(searchIcons(query).has(name), `${query} -> ${name}`);
});

test('every word must match, and an empty query shows all', () => {
  assert.deepEqual([...searchIcons('マウス　みぎ')], ['mouse-click-right']);
  assert.equal(searchIcons('  '), null);
  assert.equal(searchIcons('ぬるぽ').size, 0);
});

test('unfinished Japanese input keeps matching', () => {
  assert.ok(searchIcons('めーr').has('mail'));
  assert.deepEqual(searchIcons('音楽s'), searchIcons('音楽'));
  assert.ok(searchIcons('音楽').size > 0);
});

test('the word list names only existing icons', () => {
  assert.deepEqual(unknownIconWords(), []);
});

test('a gray shape without a border is as large as the one with it', () => {
  const grays = Object.keys(ICONS).filter(name => name.endsWith('-half-noborder'));
  assert.equal(grays.length, 13);
  for (const name of grays) {
    const bordered = ICONS[name.replace('-noborder', '')];
    assert.equal(ICONS[name], bordered.replaceAll('fill-opacity', 'opacity'), name);
  }
});

test('An icon taken out of the picker still draws on buttons that use it', () => {
  assert.ok(ICONS.mountain);
  assert.ok(!ICON_GROUPS.some(g => g.items.some(i => i.name === 'mountain')));
});
