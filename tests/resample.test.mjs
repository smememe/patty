// node --test tests/resample.test.mjs
import { describe, test } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { shrinkPixels } from '../src/js/resample.js';

function picture(width, height, pixel) {
  const data = new Uint8ClampedArray(width * height * 4);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) data.set(pixel(x, y), (y * width + x) * 4);
  }
  return { data, width, height };
}
const at = (p, x, y) => [...p.data.slice((y * p.width + x) * 4, (y * p.width + x) * 4 + 4)];

describe('shrinking pictures', () => {
  test('streamed rows match the previous full intermediate image byte for byte', () => {
    // Recorded before streaming, with varying color and alpha, odd sizes, halving and narrow images.
    const cases = [
      [39, 31, 17, 13, '0fdf5380f1c5c81a50e5d4905d2bf846ff7e7026a212a4bb47148a00108d195a'],
      [405, 407, 51, 49, 'cf73b224dd229dc6f42cfa9cef1837d87d7082f3310ae0f10b4215c21a569fa9'],
      [400, 5, 1, 2, 'b89b7e7e38b5e28e4bf2ea9893a49e96b080e09658d386a9081a310b3d9dc3a1'],
      [5, 400, 2, 1, '6bc69038938a69e687a5bdc342f0b78569963e2837fb8d5fdb4e513056b9a955'],
      [1, 17, 1, 7, 'a086006c4db8cc3d2d1e0de2eefb04be8818a6aae51188fac77009d4529d700b'],
    ];
    for (const [sw, sh, w, h, expected] of cases) {
      const data = Uint8ClampedArray.from({ length: sw * sh * 4 }, (_, i) => (i * 37 + (i >> 5) * 13) % 256);
      const out = shrinkPixels({ data, width: sw, height: sh }, w, h);
      assert.equal(createHash('sha256').update(out.data).digest('hex'), expected, `${sw}x${sh} to ${w}x${h}`);
    }
  });

  test('a flat color stays the same, edges included', () => {
    for (const [w, h] of [[40, 30], [7, 5], [99, 70]]) {
      const out = shrinkPixels(picture(100, 75, () => [200, 100, 50, 255]), w, h);
      assert.equal(out.data.length, w * h * 4);
      for (let i = 0; i < out.data.length; i += 4) assert.deepEqual([...out.data.slice(i, i + 4)], [200, 100, 50, 255]);
    }
  });

  test('the same size gives the same picture', () => {
    const p = picture(20, 20, (x, y) => [x * 12, y * 12, 80, 255]);
    assert.deepEqual([...shrinkPixels(p, 20, 20).data], [...p.data]);
  });

  test('a thin slanted line keeps an even darkness along its length', () => {
    const p = picture(1200, 1200, (x, y) => {
      // A smooth line about 4px wide, as a drawing app would paint it.
      const v = 255 * (1 - Math.min(1, Math.max(0, 2.5 - Math.abs(x - 300 - y * 0.37))));
      return [v, v, v, 255];
    });
    const out = shrinkPixels(p, 400, 400);
    const ink = [];
    for (let y = 20; y < 380; y++) {
      let sum = 0;
      for (let x = 0; x < 400; x++) sum += 255 - at(out, x, y)[0];
      ink.push(sum);
    }
    assert.ok(Math.max(...ink) / Math.min(...ink) < 1.1, `${Math.min(...ink)}..${Math.max(...ink)}`);
  });

  test('reads a source whose values are getters, like ImageData', () => {
    const p = picture(40, 40, () => [10, 20, 30, 255]);
    const source = Object.create({ get data() { return p.data; }, get width() { return 40; }, get height() { return 40; } });
    assert.deepEqual(at(shrinkPixels(source, 10, 10), 5, 5), [10, 20, 30, 255]);
  });

  test('the last row and column of an odd size are kept, and nothing moves', () => {
    const edge = shrinkPixels(picture(101, 101, (x, y) => (x === 100 || y === 100 ? [255, 255, 255, 255] : [0, 0, 0, 255])), 25, 25);
    assert.ok(at(edge, 24, 12)[0] > 30, `${at(edge, 24, 12)[0]}`);
    assert.ok(at(edge, 12, 24)[0] > 30, `${at(edge, 12, 24)[0]}`);
    // Halved twice; the middle of a slope stays the middle.
    const slope = shrinkPixels(picture(405, 405, x => [x * 0.6, 0, 0, 255]), 51, 51);
    assert.ok(Math.abs(at(slope, 25, 25)[0] - 202 * 0.6) <= 1, `${at(slope, 25, 25)[0]}`);
  });

  test('see-through pixels do not tint the edge', () => {
    const p = picture(100, 100, x => (x < 50 ? [255, 0, 0, 255] : [0, 0, 255, 0]));
    const out = shrinkPixels(p, 31, 31);
    for (let x = 0; x < 31; x++) {
      const [, , b, a] = at(out, x, 15);
      if (a > 8) assert.equal(b, 0);
    }
  });
});
