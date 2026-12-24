// node --test tests/tutorial.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { placeCard, placeMoved, sizeIn, tutorialSteps } from '../src/js/tutorial.js';
import { OFFSETS } from '../src/js/tutorial-layout.js';

test('the permission has a step only where it is needed', () => {
  const ids = needsPermission => tutorialSteps({ needsPermission }).map(s => s.id);
  assert.deepEqual(ids(true), ['connect', 'permission', 'profile', 'color']);
  assert.deepEqual(ids(false), ['connect', 'profile', 'color']);
});

test('the card stays in the window and off the frames', () => {
  const area = { w: 960, h: 600 }, card = { w: 340, h: 160 };
  const cases = {
    button: [{ x: 560, y: 270, w: 50, h: 50 }],
    profile: [{ x: 440, y: 4, w: 110, h: 36 }],
    inspector: [{ x: 670, y: 44, w: 280, h: 540 }, { x: 430, y: 270, w: 50, h: 50 }],
    corner: [{ x: 900, y: 540, w: 50, h: 50 }],
  };
  for (const [name, holes] of Object.entries(cases)) {
    const p = placeCard(holes, card, area);
    assert.ok(p.x >= 0 && p.y >= 0 && p.x + card.w <= area.w && p.y + card.h <= area.h, `${name}: in the window`);
    for (const h of holes) {
      assert.ok(p.x >= h.x + h.w || p.x + card.w <= h.x || p.y >= h.y + h.h || p.y + card.h <= h.y, `${name}: off the frame`);
    }
  }
});

test('only pieces that are there are moved', () => {
  const pieces = ['hello', 'bye', ...tutorialSteps({ needsPermission: true })
    .flatMap(s => s.lines.flatMap((_, i) => [`${s.id}.${i}.art`, `${s.id}.${i}.bubble`]))];
  assert.deepEqual(Object.keys(OFFSETS).filter(k => !pieces.includes(k)), []);
});

test('what was moved by hand stays with what it points at', () => {
  const box = { x: -100, y: 158, w: 456, h: 195 }, area = { w: 1280, h: 800 };
  const menu = x => ({ x, y: 47, w: 200, h: 70 }), music = { x: 1056, y: 205, w: 80, h: 34 };
  const a = placeMoved([menu(135), music], box, area), b = placeMoved([menu(389), music], box, area);
  assert.equal(b.x - a.x, 389 - 135);
  assert.equal(b.y, a.y);
  const small = placeMoved([menu(389)], box, { w: 800, h: 600 });
  assert.ok(small.x + box.w <= 800);
  // Not over another frame.
  const p = placeMoved([menu(135), { x: 260, y: 230, w: 60, h: 30 }], box, area);
  assert.ok(p.x >= 320 || p.x + box.w <= 260 || p.y >= 260 || p.y + box.h <= 230);
});

test('what is empty between the pieces may lie over a frame', () => {
  const box = { x: 0, y: 0, w: 400, h: 200 }, area = { w: 1280, h: 800 }, hole = { x: 100, y: 100, w: 100, h: 40 };
  const other = { x: 560, y: 260, w: 40, h: 30 }; // the lower right corner of the box
  const parts = [{ x: 0, y: 0, w: 150, h: 200 }, { x: 150, y: 0, w: 250, h: 100 }];
  assert.deepEqual(placeMoved([hole, other], box, area, parts), { x: 214, y: 100 });
  assert.notDeepEqual(placeMoved([hole, other], box, area), { x: 214, y: 100 });
});

test('the empty corner of a piece may lie over a frame', () => {
  const box = { x: -20, y: 0, w: 400, h: 200 }, area = { w: 1280, h: 800 }, hole = { x: 100, y: 100, w: 100, h: 40 };
  assert.deepEqual(placeMoved([hole], box, area), { x: 194, y: 100 });
  assert.notDeepEqual(placeMoved([hole], { ...box, x: -120 }, area), { x: 94, y: 100 });
});

test('it is larger where the window has room, and never smaller than drawn', () => {
  assert.equal(sizeIn(500), 1);
  assert.equal(sizeIn(600), 1);
  assert.ok(sizeIn(700) > 1 && sizeIn(700) < 1.3);
  assert.equal(sizeIn(800), 1.3);
  assert.equal(sizeIn(1400), 1.3);
});
