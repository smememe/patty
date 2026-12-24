import test from 'node:test';
import assert from 'node:assert/strict';
import { WIP_BORDER, WIP_SHAPES } from '../src/js/wip.js';
import { carrySpot, clampSpot, hitsInk, hitsSpot, inkMap, keepStart, snapAngle, snapPlace, snapReach, spotBounds, turnSpot, usableParts, wipStampBox, wipDay, withToday } from '../src/js/wip-parts.js';

const [square, tall] = WIP_SHAPES;
const spot = { x: 0, y: 0, size: 0.1, angle: 0 };
const near = (a, b) => assert.ok(Math.abs(a - b) < 1e-9, `${a} is not ${b}`);

test('angles close to a multiple of 45 snap', () => {
  assert.equal(snapAngle(2), 0);
  assert.equal(snapAngle(-2.9), 0);
  assert.equal(snapAngle(5), 0);
  assert.equal(snapAngle(10), 10);
  assert.equal(snapAngle(41), 45);
  assert.equal(snapAngle(-50), -45);
  assert.equal(snapAngle(91), 90);
  assert.equal(snapAngle(358), 0);
  assert.equal(snapAngle(200), -160);
  assert.equal(snapAngle(-179), -180);
});

test('dragging the corner outwards resizes and around turns', () => {
  const big = turnSpot(square, spot, { x: 0.1, y: 0 }, { x: 0.2, y: 0 });
  near(big.size, 0.2);
  assert.equal(big.angle, 0);
  const turned = turnSpot(square, spot, { x: 0.1, y: 0 }, { x: 0.1 * Math.cos(0.5), y: 0.1 * Math.sin(0.5) });
  near(turned.size, 0.1);
  near(turned.angle, 0.5 * 180 / Math.PI);
});

test('a part stays reachable and keeps a usable size', () => {
  const s = clampSpot(tall, { x: 3, y: -3, size: 9, angle: 10 });
  near(s.x, 0.5);
  near(s.y, -8 / 9);
  assert.equal(s.size, 1);
  assert.ok(clampSpot(tall, { ...spot, size: 0 }).size > 0);
});

test('hits follow the angle', () => {
  const box = { w: 4, h: 1 };
  assert.equal(hitsSpot(spot, box, { x: 0.19, y: 0 }, 0), true);
  assert.equal(hitsSpot(spot, box, { x: 0, y: 0.19 }, 0), false);
  assert.equal(hitsSpot({ ...spot, angle: 90 }, box, { x: 0, y: 0.19 }, 0), true);
  assert.equal(hitsSpot(spot, box, { x: 0.21, y: 0 }, 0.02), true);
});

test('the bounds follow the angle', () => {
  const b = spotBounds({ ...spot, angle: 90 }, { w: 4, h: 1 });
  near(b.w, 0.05);
  near(b.h, 0.2);
});

test('a part snaps to the middle, the window and other parts, but only when close', () => {
  const b = { x: 0.004, y: 0.2, w: 0.1, h: 0.02 };
  const mid = snapPlace(square, WIP_BORDER, b, [], 0.01);
  assert.deepEqual([mid.x, mid.lineX, mid.y, mid.lineY], [0, 0, 0.2, null]);
  const edge = snapPlace(square, WIP_BORDER, { ...b, x: -0.335 }, [], 0.01);
  near(edge.x, -0.34);
  near(edge.lineX, -0.44);
  const band = snapPlace(square, WIP_BORDER, { ...b, y: 0.475 }, [], 0.01);
  near(band.y, 0.47);
  const other = { x: -0.1, y: -0.1, w: 0.15, h: 0.02 };
  const left = snapPlace(square, WIP_BORDER, { ...b, x: -0.145 }, [other], 0.01);
  near(left.x - b.w, other.x - other.w);
  near(left.lineX, -0.25);
});

test('a longer text grows from its start', () => {
  const s = keepStart(square, spot, 2, 4);
  near(s.x - 4 * s.size / 2, spot.x - 2 * spot.size / 2);
  const up = keepStart(square, { ...spot, angle: 90 }, 2, 4);
  near(up.x, 0);
  near(up.y, 0.1);
});

test('the day moves on and the rest of the text stays', () => {
  assert.equal(wipDay(new Date(2026, 0, 5)), '2026.01.05');
  assert.deepEqual(withToday({ text: '2026.12.17 rough', day: '2026.12.17' }, '2026.12.18'), { text: '2026.12.18 rough', day: '2026.12.18' });
  assert.deepEqual(withToday({ text: '@name' }, '12.18'), { text: '@name' });
});

test('a damaged stored list gives only the parts that can be drawn', () => {
  const spot = { x: 0, y: 0, size: 0.03, angle: 0 };
  const good = { id: 'a', text: 'a', font: 'Abel', color: '#000000', spots: { square: spot, tall: spot, wide: spot } };
  assert.equal(usableParts([{ ...good, font: 'Taken Away' }])[0].font, 'Abel');
  assert.deepEqual(usableParts([good, null, 3, {}, { ...good, text: 1 }, { ...good, spots: { square: spot } }]), [good]);
  assert.deepEqual(usableParts([{ ...good, spots: { ...good.spots, wide: { ...spot, size: null } } }]), []);
  assert.equal(usableParts([{ ...good, spots: { ...good.spots, wide: { ...spot, size: 50 } } }])[0].spots.wide.size, 1);
  assert.equal(usableParts({}), null);
  assert.equal(usableParts(null), null);
  assert.deepEqual(usableParts([]), []);
});

test('a stamp is kept while its picture exists, and its long side is its size', () => {
  const spot = { x: 0, y: 0, size: 0.2, angle: 0 };
  const stamp = { id: 'a', stamp: 'star', spots: { square: spot, tall: spot, wide: spot } };
  assert.deepEqual(usableParts([stamp], ['star']), [stamp]);
  assert.deepEqual(usableParts([stamp], ['heart']), []);
  assert.deepEqual(wipStampBox({ width: 1400, height: 800 }), { w: 1, h: 800 / 1400 });
  assert.deepEqual(wipStampBox({ width: 500, height: 1000 }), { w: 0.5, h: 1 });
});

test('stored parts: a stamp with a day, a second part with the same id and a size of zero are left out', () => {
  const spot = { x: 0, y: 0, size: 0.1, angle: 0 };
  const spots = Object.fromEntries(['square', 'tall', 'wide'].map(id => [id, spot]));
  const text = { id: 'a', text: 'hi', font: 'Abel', color: '#000', spots };
  const stamp = { id: 'b', stamp: 'star', spots };
  assert.deepEqual(usableParts([{ ...stamp, day: '2026.12.17' }], ['star']), []);
  assert.deepEqual(usableParts([text, { ...text, text: 'again' }]), [text]);
  assert.deepEqual(usableParts([{ ...text, spots: { ...spots, wide: { ...spot, size: 0 } } }]), []);
  assert.deepEqual(withToday({ id: 'b', stamp: 'star', day: '2026.12.17' }, '2026.12.18'), { id: 'b', stamp: 'star', day: '2026.12.17' });
});

test('a stamp is hit where it is painted, not in its see-through gaps', () => {
  // A 10 x 10 map painted only in the top left corner (2 x 2 cells).
  const ink = inkMap(i => (i % 10 < 2 && i < 20 ? 255 : 0), 10, 10);
  const spot = { x: 0, y: 0, size: 1, angle: 0 };
  const box = { w: 1, h: 1 };
  assert.equal(hitsInk(ink, spot, box, { x: -0.4, y: -0.4 }, 0), true);
  assert.equal(hitsInk(ink, spot, box, { x: 0.2, y: 0.2 }, 0), false);
  // Near the paint counts.
  assert.equal(hitsInk(ink, spot, box, { x: -0.25, y: -0.4 }, 0.1), true);
  // Turned half round, the corner is at the bottom right.
  assert.equal(hitsInk(ink, { ...spot, angle: 180 }, box, { x: 0.4, y: 0.4 }, 0), true);
  assert.equal(hitsInk(ink, { ...spot, angle: 180 }, box, { x: -0.4, y: -0.4 }, 0), false);
});

test('a part keeps its size and angle in another shape, moved in where it would stick out', () => {
  const square = { id: 'square', w: 1, h: 1 };
  const wide = { id: 'wide', w: 16 / 9, h: 1 };
  const tall = { id: 'tall', w: 1, h: 16 / 9 };
  const box = { w: 1, h: 0.25 };
  // In the lower right corner of the square: still in the lower right of the wide one, the same size.
  const corner = { x: 0.35, y: 0.4, size: 0.2, angle: 15 };
  const there = carrySpot(square, wide, corner, box);
  assert.equal(there.size, 0.2);
  assert.equal(there.angle, 15);
  assert.ok(there.x > 0.5 && there.y > 0.3);
  // A wide part at the right edge of the wide shape does not stick out of the tall one.
  const edge = carrySpot(wide, tall, { x: 0.8, y: 0, size: 0.4, angle: 0 }, box);
  assert.ok(edge.x + 0.2 <= 0.5 + 1e-9);
  assert.equal(edge.size, 0.4);
});

test('a small part is drawn to a line from half as far', () => {
  assert.equal(snapReach({ w: 0.03, h: 0.02 }), 3);
  assert.equal(snapReach({ w: 0.15, h: 0.02 }), 6);
});
