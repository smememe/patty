import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  IMAGE_MAX_BYTES, IMAGE_MAX_SIDE, IMAGE_TOO_LARGE, checkedImageSize, imageSize, refusal,
} from '../src/js/image-limits.js';

const bytes = (...parts) => Uint8Array.from(parts.flatMap(p => (typeof p === 'string' ? [...p].map(c => c.charCodeAt(0)) : p)));
const be16 = n => [(n >> 8) & 0xFF, n & 0xFF];
const be32 = n => [(n >>> 24) & 0xFF, (n >> 16) & 0xFF, (n >> 8) & 0xFF, n & 0xFF];
const le16 = n => [n & 0xFF, (n >> 8) & 0xFF];
const le24 = n => [n & 0xFF, (n >> 8) & 0xFF, (n >> 16) & 0xFF];
const le32 = n => [n & 0xFF, (n >> 8) & 0xFF, (n >> 16) & 0xFF, (n >>> 24) & 0xFF];

const png = (w, h) => bytes([0x89], 'PNG', [0x0D, 0x0A, 0x1A, 0x0A], be32(13), 'IHDR', be32(w), be32(h), [8, 6, 0, 0, 0], be32(0));
/** A JPEG with an Exif orientation (big-endian TIFF) before the frame header. */
function jpeg(w, h, orientation = 1, sof = 0xC0) {
  const tiff = ['MM', be16(42), be32(8), be16(1), be16(0x0112), be16(3), be32(1), be16(orientation), be16(0), be32(0)];
  const exif = ['Exif\0\0', ...tiff];
  const exifLength = bytes(...exif).length + 2;
  return bytes(
    [0xFF, 0xD8],
    [0xFF, 0xE0], be16(16), 'JFIF\0', [1, 1, 0], be16(1), be16(1), [0, 0],
    [0xFF, 0xE1], be16(exifLength), ...exif,
    [0xFF, 0xDB], be16(4), [0, 0],
    [0xFF, sof], be16(11), [8], be16(h), be16(w), [1, 1, 0x11, 0],
  );
}

test('the limits are 20MB and 15 million pixels', () => {
  assert.equal(IMAGE_MAX_BYTES, 20 * 1024 * 1024);
  assert.equal(IMAGE_MAX_SIDE, 5000);
  assert.equal(IMAGE_TOO_LARGE, '画像が大きすぎます。5000×5000px・20MBまでの画像を選択してください');
});

test('refusal: exactly at the limit passes, one more is refused', () => {
  assert.equal(refusal(IMAGE_MAX_BYTES, 5000, 5000), null);
  assert.equal(refusal(1000, 4032, 3024), null);
  assert.equal(refusal(1000, 5712, 4284), IMAGE_TOO_LARGE);
  assert.equal(refusal(IMAGE_MAX_BYTES + 1, 10, 10), IMAGE_TOO_LARGE);
  assert.equal(refusal(1000, 5001, 100), IMAGE_TOO_LARGE);
  assert.equal(refusal(1000, 1, IMAGE_MAX_SIDE + 1), IMAGE_TOO_LARGE);
  assert.match(refusal(1000, 0, 0), /開けません/);
});

test('reads the size from the header of each format', () => {
  assert.deepEqual(imageSize(png(5000, 3000)), { width: 5000, height: 3000 });
  assert.deepEqual(imageSize(jpeg(640, 480)), { width: 640, height: 480 });
  assert.deepEqual(imageSize(jpeg(640, 480, 1, 0xC2)), { width: 640, height: 480 });
  assert.deepEqual(imageSize(bytes('GIF89a', le16(320), le16(200), [0, 0, 0])), { width: 320, height: 200 });
  assert.deepEqual(imageSize(bytes('RIFF', le32(30), 'WEBP', 'VP8X', le32(10), [0, 0, 0, 0], le24(4999), le24(2999))), { width: 5000, height: 3000 });
  const vp8l = (4999 & 0x3FFF) | ((2999 & 0x3FFF) << 14);
  assert.deepEqual(imageSize(bytes('RIFF', le32(30), 'WEBP', 'VP8L', le32(10), [0x2F], le32(vp8l))), { width: 5000, height: 3000 });
  assert.deepEqual(imageSize(bytes('RIFF', le32(30), 'WEBP', 'VP8 ', le32(10), [0, 0, 0, 0x9D, 0x01, 0x2A], le16(800), le16(600))), { width: 800, height: 600 });
  assert.deepEqual(imageSize(bytes('BM', le32(0), le32(0), le32(54), le32(40), le32(1024), le32(-768 >>> 0))), { width: 1024, height: 768 });
});

test('a JPEG turned a quarter by Exif reports the size as shown', () => {
  for (const o of [5, 6, 7, 8]) assert.deepEqual(imageSize(jpeg(640, 480, o)), { width: 480, height: 640 });
  for (const o of [1, 2, 3, 4]) assert.deepEqual(imageSize(jpeg(640, 480, o)), { width: 640, height: 480 });
});

test('unknown or broken headers give null', () => {
  assert.equal(imageSize(bytes('not an image at all, really')), null);
  assert.equal(imageSize(bytes([0xFF, 0xD8, 0xFF, 0xE0])), null);
  assert.equal(imageSize(new Uint8Array(0)), null);
});

test('checkedImageSize decides from the header and does not read a heavy file', async () => {
  const file = (data, size = data.length) => ({
    size,
    read: 0,
    async arrayBuffer() { this.read++; return data.buffer; },
  });
  assert.deepEqual(await checkedImageSize(file(png(5000, 5000))), { width: 5000, height: 5000 });
  await assert.rejects(checkedImageSize(file(png(5000, 5001))), e => e instanceof RangeError && e.message === IMAGE_TOO_LARGE);
  const heavy = file(png(10, 10), IMAGE_MAX_BYTES + 1);
  await assert.rejects(checkedImageSize(heavy), e => e instanceof RangeError && e.message === IMAGE_TOO_LARGE);
  assert.equal(heavy.read, 0);
  assert.equal(await checkedImageSize(file(bytes('not an image at all, really'))), null);
  // PNG and JPEG only: a WebP or a GIF whose size can be read is still not taken.
  assert.equal(await checkedImageSize(file(bytes('GIF89a', le16(320), le16(200), [0, 0, 0]))), null);
  assert.equal(await checkedImageSize(file(bytes('RIFF', le32(30), 'WEBP', 'VP8 ', le32(10), [0, 0, 0, 0x9D, 0x01, 0x2A], le16(800), le16(600)))), null);
  assert.deepEqual(await checkedImageSize(file(jpeg(640, 480))), { width: 640, height: 480 });
});
