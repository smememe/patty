import test from 'node:test';
import assert from 'node:assert/strict';
import { cutLine, distanceTo, dropSpecks, outerLoops } from '../src/js/cutline.js';

const W = 200;
const H = 160;
const shape = inside => i => inside(i % W, Math.floor(i / W));

test('distances match a direct search', () => {
  const on = shape((x, y) => (x === 20 && y === 30) || (x === 150 && y === 90));
  const d = distanceTo(on, W, H);
  for (const [x, y] of [[0, 0], [100, 60], [199, 159], [20, 30]]) {
    const want = Math.min(Math.hypot(x - 20, y - 30), Math.hypot(x - 150, y - 90));
    assert.ok(Math.abs(d[y * W + x] - want) < 1e-9);
  }
});

test('the line keeps its distance from a round figure', () => {
  const loops = cutLine(shape((x, y) => Math.hypot(x - 100, y - 80) <= 30), W, H, 15, 10);
  assert.equal(loops.length, 1);
  for (const [x, y] of loops[0]) assert.ok(Math.abs(Math.hypot(x - 100, y - 80) - 45) < 1.5);
});

test('a narrow notch is passed over and holes are left out', () => {
  // Two blocks 12 cells apart, and a ring.
  const notch = cutLine(shape((x, y) => y > 50 && y < 110 && ((x > 60 && x < 94) || (x > 106 && x < 140))), W, H, 12, 12);
  assert.equal(notch.length, 1);
  const top = notch[0].filter(([x, y]) => x > 70 && x < 130 && y < 80).map(p => p[1]);
  assert.ok(Math.max(...top) - Math.min(...top) < 2.5);
  const ring = Float64Array.from({ length: W * H }, (_, i) => 10 - Math.abs(Math.hypot(i % W - 100, Math.floor(i / W) - 80) - 40));
  assert.equal(outerLoops(ring, W, H).length, 1);
});

test('two round sides meet in a corner', () => {
  const loops = cutLine(shape((x, y) => Math.min(Math.hypot(x - 70, y - 80), Math.hypot(x - 130, y - 80)) <= 25), W, H, 15, 2);
  assert.equal(loops.length, 1);
  // Circles of 40 around both middles cross 30 cells sideways from each.
  const want = 80 - Math.sqrt(40 ** 2 - 30 ** 2);
  const got = Math.max(...loops[0].filter(([x, y]) => Math.abs(x - 100) < 3 && y < 80).map(p => p[1]));
  assert.ok(Math.abs(got - want) < 2, `${got} is not ${want}`);
});

test('figures far apart get a line each', () => {
  assert.equal(cutLine(shape((x, y) => y > 70 && y < 90 && (Math.abs(x - 40) < 10 || Math.abs(x - 160) < 10)), W, H, 10, 8).length, 2);
});

test('a dot away from the figure gets no line, a small figure alone does', () => {
  const figure = (x, y) => Math.hypot(x - 60, y - 80) <= 20;
  const cells = dropSpecks(shape((x, y) => figure(x, y) || (x === 150 && y === 80)), W, H, 12);
  assert.equal(cells[80 * W + 150], 0);
  assert.equal(cells[80 * W + 60], 1);
  assert.equal(cutLine(i => cells[i] === 1, W, H, 10, 8).length, 1);
  const alone = dropSpecks(shape((x, y) => x === 150 && y === 80), W, H, 12);
  assert.equal(alone[80 * W + 150], 1);
});
