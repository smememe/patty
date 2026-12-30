import test from 'node:test';
import assert from 'node:assert/strict';
import { fitsLongPress, hasLongPress, hasSide, sideRefusal, sideToTake, swapSides, withLongPress } from '../src/js/long-drop.js';

const key = (k, hold = false) => ({ type: 'key', key: k, mods: [], hold });
const A = { label: '保存', icon: 'save', highlight: '#FF0000', highlightStart: 0, highlightEnd: 1, press: key('KeyS') };
const B = { label: '戻す', press: key('KeyZ') };
const B_LONG = { ...B, longLabel: 'やり直す', longIconImage: 'f'.repeat(32), longPress: key('KeyY') };
const HELD = { label: '手のひら', press: key('Space', true) };

test('a tap goes into an empty long press with its name and icon, and leaves nothing', () => {
  assert.deepEqual(swapSides(A, 'tap', B, 'long'), {
    from: null,
    to: { ...B, longLabel: '保存', longIcon: 'save', longHighlight: '#FF0000', longHighlightStart: 0, longHighlightEnd: 1, longPress: key('KeyS') },
  });
});

test('what was there goes where the other came from', () => {
  const { from, to } = swapSides(A, 'tap', B_LONG, 'long');
  assert.deepEqual(from, { label: 'やり直す', iconImage: 'f'.repeat(32), press: key('KeyY') });
  assert.equal('longIconImage' in to, false, 'an icon and an image together would not be saved');
  assert.equal(to.longIcon, 'save');
  assert.deepEqual([to.label, to.press], [B.label, B.press]);
});

test('the other side of both buttons stays', () => {
  assert.deepEqual(swapSides(B_LONG, 'tap', A, 'tap'), {
    from: { ...A, longLabel: B_LONG.longLabel, longIconImage: B_LONG.longIconImage, longPress: B_LONG.longPress },
    to: B,
  });
  assert.deepEqual(swapSides(B_LONG, 'long', A, 'tap'), {
    from: { ...B, longLabel: '保存', longIcon: 'save', longHighlight: '#FF0000', longHighlightStart: 0, longHighlightEnd: 1, longPress: key('KeyS') },
    to: { label: 'やり直す', iconImage: 'f'.repeat(32), press: key('KeyY') },
  });
  assert.deepEqual(swapSides(B_LONG, 'long', A, 'long'), {
    from: B,
    to: { ...A, longLabel: B_LONG.longLabel, longIconImage: B_LONG.longIconImage, longPress: B_LONG.longPress },
  });
});

test('an empty button takes either side', () => {
  assert.deepEqual(swapSides(B_LONG, 'long', null, 'tap'), { from: B, to: { label: 'やり直す', iconImage: 'f'.repeat(32), press: key('KeyY') } });
  assert.deepEqual(swapSides(B_LONG, 'tap', null, 'tap'), { from: { longLabel: B_LONG.longLabel, longIconImage: B_LONG.longIconImage, longPress: B_LONG.longPress }, to: B });
  assert.deepEqual(swapSides(B, 'tap', null, 'long'), { from: null, to: { longLabel: '戻す', longPress: key('KeyZ') } });
});

test('a held key is never a long press, nor beside one', () => {
  assert.equal(swapSides(HELD, 'tap', B, 'long'), null);
  assert.equal(swapSides(HELD, 'tap', B_LONG, 'tap'), null);
  assert.deepEqual(swapSides(HELD, 'tap', B, 'tap'), { from: B, to: HELD });
  assert.equal(swapSides(A, 'tap', HELD, 'long'), null);
  assert.deepEqual(swapSides(A, 'tap', HELD, 'tap'), { from: HELD, to: A });
  assert.equal(swapSides(B_LONG, 'tap', HELD, 'tap'), null);
  assert.equal(swapSides(B_LONG, 'long', HELD, 'tap'), null);
});

test('the side that is taken has something on it', () => {
  assert.equal(sideToTake(B_LONG, 'tap'), 'tap');
  assert.equal(sideToTake(B_LONG, 'long'), 'long');
  assert.equal(sideToTake(A, 'long'), 'tap');
  assert.equal(sideToTake({ longLabel: 'メモ' }, 'tap'), 'long');
  assert.equal(sideToTake(null, 'tap'), null);
  assert.equal(hasSide(A, 'tap'), true);
  assert.equal(hasSide(A, 'long'), false);
});

test('what was given is not changed', () => {
  const a = structuredClone(A), b = structuredClone(B_LONG);
  swapSides(a, 'tap', b, 'long');
  withLongPress(b, a);
  assert.deepEqual([a, b], [A, B_LONG]);
});

test('only a tap that is not held is pasted, and never beside a held one', () => {
  assert.equal(fitsLongPress(A, B), true);
  assert.equal(fitsLongPress(B_LONG, A), true);
  assert.equal(fitsLongPress(A, null), true);
  assert.equal(fitsLongPress(null, B), false);
  assert.equal(fitsLongPress(A, { label: '名前だけ' }), true);
  assert.deepEqual(withLongPress(null, A), swapSides(A, 'tap', null, 'long').to);
  assert.equal(fitsLongPress({ label: '名前だけ' }, B), false);
  assert.equal(fitsLongPress(A, HELD), false);
  assert.equal(fitsLongPress(HELD, B), false);
  assert.deepEqual(withLongPress(B, A), swapSides(A, 'tap', B, 'long').to);
  assert.equal(hasLongPress(B_LONG), true);
  assert.equal(hasLongPress(A), false);
  assert.equal(hasLongPress(null), false);
});

test('a refusal names the button with the held key and says what is in the way', () => {
  const button = { button: HELD, text: 'は、押している間入力し続ける設定がオンになっています。設定をオフにすると、長押しにアクションを設定できます' };
  const long = { button: HELD, text: 'は、押している間入力し続ける設定がオンになっています。設定をオフにすると、ほかのボタンの長押しに設定できます' };
  const beside = { button: HELD, text: 'は、押している間入力し続ける設定がオンになっています。設定をオフにすると、長押しのあるボタンに設定できます' };
  assert.deepEqual(sideRefusal(B_LONG, 'long', HELD, 'long'), button);
  assert.deepEqual(sideRefusal(A, 'tap', HELD, 'long'), button);
  assert.deepEqual(sideRefusal(HELD, 'tap', B, 'long'), long);
  assert.deepEqual(sideRefusal(B_LONG, 'long', HELD, 'tap'), long);
  assert.deepEqual(sideRefusal(HELD, 'tap', B_LONG, 'tap'), beside);
  assert.deepEqual(sideRefusal(B_LONG, 'tap', HELD, 'tap'), beside);
  assert.equal(sideRefusal(A, 'tap', HELD, 'tap'), null);
  assert.equal(sideRefusal(B_LONG, 'long', null, 'long'), null);
});

test('a name without an action, taken from beside a held key, is refused for what would come back', () => {
  const from = { ...HELD, longLabel: 'メモ' };
  const why = sideRefusal(from, 'long', B_LONG, 'long');
  assert.deepEqual(why, { button: from, text: 'は、押している間入力し続ける設定がオンになっています。設定をオフにすると、長押しにアクションを設定できます' });
});

test('when the same side cannot take it, neither can the other', () => {
  const all = [A, B, B_LONG, HELD, null, { longLabel: 'メモ' }];
  for (const from of all) for (const to of all) for (const side of ['tap', 'long']) {
    if (!hasSide(from, side) || swapSides(from, side, to, side)) continue;
    assert.equal(swapSides(from, side, to, side === 'tap' ? 'long' : 'tap'), null);
  }
});
