// How large a picked picture may be: the WIP image and the display image. The button icon is
// checked in Rust (src-tauri/src/icons.rs, IMAGE_MAX_BYTES / IMAGE_MAX_SIDE) with the same numbers.

import { tr } from './i18n.js?v=57e61ce6';

/** Larger files are not read at all. */
export const IMAGE_MAX_BYTES = 20 * 1024 * 1024;
/** Pictures with more pixels are not opened; the size comes from the header, before decoding. */
export const IMAGE_MAX_SIDE = 5000;
// Said as a width and a height, which is also what is checked: "megapixels" tells a user nothing.
export const IMAGE_TOO_LARGE = tr`画像が大きすぎます。${IMAGE_MAX_SIDE}×${IMAGE_MAX_SIDE}px・${IMAGE_MAX_BYTES / (1024 * 1024)}MBまでの画像を選択してください`;
export const IMAGE_UNREADABLE = tr('画像を開けません');

/** Why a file cannot be opened, or null when it can. */
export function refusal(bytes, width, height) {
  if (bytes > IMAGE_MAX_BYTES) return IMAGE_TOO_LARGE;
  if (!(width > 0 && height > 0)) return IMAGE_UNREADABLE;
  if (width > IMAGE_MAX_SIDE || height > IMAGE_MAX_SIDE) return IMAGE_TOO_LARGE;
  return null;
}

const be16 = (b, i) => (b[i] << 8) | b[i + 1];
const le16 = (b, i) => b[i] | (b[i + 1] << 8);
const be32 = (b, i) => ((b[i] << 24) | (b[i + 1] << 16) | (b[i + 2] << 8) | b[i + 3]) >>> 0;
const le24 = (b, i) => b[i] | (b[i + 1] << 8) | (b[i + 2] << 16);
const le32 = (b, i) => (b[i] | (b[i + 1] << 8) | (b[i + 2] << 16) | (b[i + 3] << 24)) >>> 0;
const ascii = (b, i, text) => [...text].every((c, k) => b[i + k] === c.charCodeAt(0));

/** Exif orientation (1–8) in an APP1 segment's data, or 1. */
function exifOrientation(b, start, end) {
  if (!ascii(b, start, 'Exif\0\0')) return 1;
  const tiff = start + 6;
  const little = ascii(b, tiff, 'II');
  if (!little && !ascii(b, tiff, 'MM')) return 1;
  const u16 = i => (little ? le16(b, i) : be16(b, i));
  const u32 = i => (little ? le32(b, i) : be32(b, i));
  const ifd = tiff + u32(tiff + 4);
  if (ifd + 2 > end) return 1;
  const count = u16(ifd);
  for (let k = 0; k < count; k++) {
    const entry = ifd + 2 + k * 12;
    if (entry + 12 > end) break;
    if (u16(entry) === 0x0112) return u16(entry + 8);
  }
  return 1;
}

function jpegSize(b) {
  let orientation = 1;
  let i = 2;
  while (i + 4 <= b.length) {
    if (b[i] !== 0xFF) return null;
    const marker = b[i + 1];
    // Fill bytes, and markers without a length.
    if (marker === 0xFF) { i += 1; continue; }
    if (marker === 0x01 || (marker >= 0xD0 && marker <= 0xD8)) { i += 2; continue; }
    const length = be16(b, i + 2);
    if (length < 2) return null;
    const data = i + 4;
    if (marker === 0xE1 && orientation === 1) orientation = exifOrientation(b, data, Math.min(b.length, i + 2 + length));
    // SOF0–SOF15, except DHT (C4), JPG (C8) and DAC (CC).
    if (marker >= 0xC0 && marker <= 0xCF && marker !== 0xC4 && marker !== 0xC8 && marker !== 0xCC) {
      if (data + 5 > b.length) return null;
      const height = be16(b, data + 1);
      const width = be16(b, data + 3);
      // Orientations 5–8 turn the picture a quarter, as it is shown.
      return orientation >= 5 && orientation <= 8 ? { width: height, height: width } : { width, height };
    }
    i += 2 + length;
  }
  return null;
}

function webpSize(b) {
  if (ascii(b, 12, 'VP8 ') && b.length >= 30) return { width: le16(b, 26) & 0x3FFF, height: le16(b, 28) & 0x3FFF };
  if (ascii(b, 12, 'VP8L') && b.length >= 25 && b[20] === 0x2F) {
    const bits = le32(b, 21);
    return { width: (bits & 0x3FFF) + 1, height: ((bits >>> 14) & 0x3FFF) + 1 };
  }
  if (ascii(b, 12, 'VP8X') && b.length >= 30) return { width: le24(b, 24) + 1, height: le24(b, 27) + 1 };
  return null;
}

/**
 * The width and height of a PNG, JPEG, GIF, WebP or BMP picture as it is shown (Exif orientation applied),
 * read from its header without decoding. Null when the format is not one of these or the header is broken.
 */
/** Whether `bytes` begin like a PNG or a JPEG file. */
export const isPngOrJpeg = b => (b.length >= 8 && be32(b, 0) === 0x89504E47 && be32(b, 4) === 0x0D0A1A0A)
  || (b.length >= 3 && b[0] === 0xFF && b[1] === 0xD8 && b[2] === 0xFF);

export function imageSize(bytes) {
  const b = bytes;
  if (b.length >= 24 && be32(b, 0) === 0x89504E47 && be32(b, 4) === 0x0D0A1A0A && ascii(b, 12, 'IHDR')) {
    return { width: be32(b, 16), height: be32(b, 20) };
  }
  if (b.length >= 4 && b[0] === 0xFF && b[1] === 0xD8) return jpegSize(b);
  if (b.length >= 10 && (ascii(b, 0, 'GIF87a') || ascii(b, 0, 'GIF89a'))) return { width: le16(b, 6), height: le16(b, 8) };
  if (b.length >= 16 && ascii(b, 0, 'RIFF') && ascii(b, 8, 'WEBP')) return webpSize(b);
  if (b.length >= 26 && ascii(b, 0, 'BM')) {
    if (le32(b, 14) === 12) return { width: le16(b, 18), height: le16(b, 20) };
    return { width: Math.abs(le32(b, 18) | 0), height: Math.abs(le32(b, 22) | 0) };
  }
  return null;
}

/**
 * The size of the picture in `file` from its header, after refusing a heavy file without reading it.
 * Null for an unsupported or unreadable header.
 * A RangeError tells why the picture is refused.
 */
export async function checkedImageSize(file) {
  const early = refusal(file.size, 1, 1);
  if (early) throw new RangeError(early);
  const bytes = new Uint8Array(await file.arrayBuffer());
  // Only PNG and JPEG are taken (12-21): the other formats the header reader knows are refused too.
  if (!isPngOrJpeg(bytes)) return null;
  const size = imageSize(bytes);
  if (!size) return null;
  const why = refusal(file.size, size.width, size.height);
  if (why) throw new RangeError(why);
  return size;
}
