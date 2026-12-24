// node --test tests/psd.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { encodePsd, packRow } from '../src/js/psd.js';
import { srgbProfile } from '../src/js/srgb-profile.js';

function unpack(packed) {
  const out = [];
  for (let i = 0; i < packed.length;) {
    const n = packed[i++];
    if (n < 128) { out.push(...packed.slice(i, i + n + 1)); i += n + 1; }
    else { assert.notEqual(n, 128); out.push(...Array(257 - n).fill(packed[i++])); }
  }
  return out;
}

test('packed rows give back the same bytes and never outgrow their room', () => {
  const rows = [[], [7], [7, 7], [1, 2, 2], [1, 2, 2, 2, 3], Array(128).fill(5), Array(300).fill(5),
    Array.from({ length: 300 }, (_, i) => i * 37 % 251), Array.from({ length: 500 }, (_, i) => i >> 1 & 255),
    Array.from({ length: 513 }, (_, i) => i % 5 < 3 ? 9 : i & 255)];
  for (const row of rows) {
    const out = new Uint8Array(row.length + Math.ceil(row.length / 128) + 1);
    const end = packRow(Uint8Array.from(row), out, 0);
    assert.ok(end <= out.length);
    assert.deepEqual(unpack([...out.subarray(0, end)]), row);
  }
});

test('the file has every layer in its place, with its name', async () => {
  const solid = (w, h, rgba) => Uint8ClampedArray.from({ length: w * h * 4 }, (_, i) => rgba[i % 4]);
  const blob = encodePsd({
    width: 6, height: 4, flat: solid(6, 4, [1, 2, 3, 255]),
    layers: [
      { name: '画像', left: -2, top: -1, width: 9, height: 6, data: solid(9, 6, [10, 20, 30, 255]) },
      { name: 'text🎨', left: 1, top: 2, width: 3, height: 1, data: solid(3, 1, [40, 50, 60, 128]) },
    ],
  });
  const bytes = Buffer.from(await blob.arrayBuffer());
  assert.equal(bytes.toString('latin1', 0, 4), '8BPS');
  assert.deepEqual([bytes.readUInt32BE(14), bytes.readUInt32BE(18)], [4, 6]);
  // The color profile comes before the layers.
  const base = bytes.readUInt32BE(30);
  assert.equal(bytes.toString('latin1', 34, 38), '8BIM');
  assert.equal(bytes.readUInt16BE(38), 1039);
  assert.equal(bytes.readUInt32BE(42), srgbProfile().length);
  assert.equal(base % 2, 0);
  const section = bytes.readUInt32BE(34 + base);
  const info = bytes.readUInt32BE(38 + base);
  assert.equal(section, info + 8);
  assert.equal(info % 4, 0);
  let at = 42 + base;
  assert.equal(bytes.readInt16BE(at), 2);
  at += 2;
  const layers = [];
  for (let i = 0; i < 2; i++) {
    const box = [0, 4, 8, 12].map(o => bytes.readInt32BE(at + o));
    const lengths = [0, 1, 2, 3].map(c => bytes.readUInt32BE(at + 20 + c * 6));
    const extra = bytes.readUInt32BE(at + 54);
    const luni = bytes.indexOf('luni', at) + 8;
    const ends = luni + 4 + bytes.readUInt32BE(luni) * 2;
    assert.equal(bytes.readUInt16BE(ends), 0);
    assert.equal((bytes.readUInt32BE(luni - 4)) % 4, 0);
    const name = Array.from({ length: bytes.readUInt32BE(luni) }, (_, c) => String.fromCharCode(bytes.readUInt16BE(luni + 4 + c * 2))).join('');
    layers.push({ box, lengths, name });
    at += 58 + extra;
  }
  assert.deepEqual(layers.map(l => l.name), ['画像', 'text🎨']);
  assert.deepEqual(layers.map(l => l.box), [[-1, -2, 5, 7], [2, 1, 3, 4]]);
  const first = layers.flatMap(l => l.lengths).reduce((a, b) => a + b, 0);
  assert.ok(42 + base + info - (at + first) < 4);
  // After the layers: no global mask, then the whole image, packed, 3 channels of 4 rows.
  const image = 38 + base + section;
  assert.equal(bytes.readUInt16BE(image), 1);
  assert.deepEqual(unpack([...bytes.subarray(image + 2 + 24)]), [1, 2, 3].flatMap(v => Array(24).fill(v)));
});

test('the color profile has every part where its table says', () => {
  const bytes = Buffer.from(srgbProfile());
  assert.equal(bytes.readUInt32BE(0), bytes.length);
  assert.equal(bytes.toString('latin1', 36, 40), 'acsp');
  const kinds = { desc: 'desc', cprt: 'text', wtpt: 'XYZ ', rXYZ: 'XYZ ', gXYZ: 'XYZ ', bXYZ: 'XYZ ', rTRC: 'curv', gTRC: 'curv', bTRC: 'curv' };
  assert.equal(bytes.readUInt32BE(128), Object.keys(kinds).length);
  for (let i = 0; i < bytes.readUInt32BE(128); i++) {
    const at = 132 + i * 12;
    const [start, size] = [bytes.readUInt32BE(at + 4), bytes.readUInt32BE(at + 8)];
    assert.equal(bytes.toString('latin1', start, start + 4), kinds[bytes.toString('latin1', at, at + 4)]);
    assert.ok(start % 4 === 0 && start + size <= bytes.length);
  }
});
