// Writes a layered PSD file. Format: Adobe Photoshop File Formats Specification, 8-bit RGB, PackBits.

import { srgbProfile } from './srgb-profile.js?v=c09bd06f';

/** Packs one row (PackBits) into `out` at `at`; returns where it ended. */
export function packRow(row, out, at) {
  const n = row.length;
  let i = 0;
  while (i < n) {
    let run = 1;
    while (run < 128 && i + run < n && row[i + run] === row[i]) run++;
    if (run > 2 || (run === 2 && i + 2 === n)) {
      out[at++] = 257 - run;
      out[at++] = row[i];
      i += run;
      continue;
    }
    // As they are, until three alike begin.
    const start = i;
    while (i < n && i - start < 128 && !(i + 2 < n && row[i] === row[i + 1] && row[i] === row[i + 2])) i++;
    out[at++] = i - start - 1;
    out.set(row.subarray(start, i), at);
    at += i - start;
  }
  return at;
}

/** One channel of RGBA `data`: the packed length of every row, and the rows. */
function packChannel(data, width, height, channel) {
  const counts = new Uint8Array(height * 2);
  const rows = new Uint8Array(height * (width + Math.ceil(width / 128) + 1));
  const row = new Uint8Array(width);
  let at = 0;
  for (let y = 0; y < height; y++) {
    for (let x = 0, p = y * width * 4 + channel; x < width; x++, p += 4) row[x] = data[p];
    const end = packRow(row, rows, at);
    counts[y * 2] = (end - at) >> 8;
    counts[y * 2 + 1] = (end - at) & 255;
    at = end;
  }
  return { counts, rows: rows.subarray(0, at) };
}

const u16 = v => [(v >> 8) & 255, v & 255];
const u32 = v => [(v >>> 24) & 255, (v >>> 16) & 255, (v >>> 8) & 255, v & 255];
const ascii = s => [...s].map(c => c.charCodeAt(0));
const size = parts => parts.reduce((sum, p) => sum + p.length, 0);

/** The name twice: short for old programs, and in Unicode. */
function layerNames(name) {
  const short = ascii(name.replace(/[^\x20-\x7e]/g, '_').slice(0, 31));
  const pascal = [short.length, ...short];
  while (pascal.length % 4) pascal.push(0);
  const unicode = [...u32(name.length)];
  for (let i = 0; i < name.length; i++) unicode.push(...u16(name.charCodeAt(i)));
  // The two zero bytes at the end are not counted in the length.
  unicode.push(0, 0);
  while (unicode.length % 4) unicode.push(0);
  return [...pascal, ...ascii('8BIMluni'), ...u32(unicode.length), ...unicode];
}

/**
 * @param {{ width: number, height: number, flat: Uint8ClampedArray,
 *   layers: { name: string, left: number, top: number, width: number, height: number, data: Uint8ClampedArray }[] }} picture
 *   RGBA without premultiplying; the lowest layer comes first. `flat` is all of them together.
 * @returns {Blob}
 */
export function encodePsd({ width, height, flat, layers }) {
  const records = [];
  const pixels = [];
  for (const { name, left, top, width: w, height: h, data } of layers) {
    const channels = [3, 0, 1, 2].map(c => packChannel(data, w, h, c));
    const names = layerNames(name);
    records.push(Uint8Array.from([
      ...u32(top), ...u32(left), ...u32(top + h), ...u32(left + w), ...u16(4),
      ...channels.flatMap(({ counts, rows }, i) => [...u16(i - 1), ...u32(2 + counts.length + rows.length)]),
      ...ascii('8BIMnorm'), 255, 0, 8, 0,
      ...u32(8 + names.length), ...u32(0), ...u32(0), ...names,
    ]));
    for (const { counts, rows } of channels) pixels.push(Uint8Array.from(u16(1)), counts, rows);
  }
  const info = 2 + size(records) + size(pixels);
  const pad = (4 - info % 4) % 4;
  const profile = srgbProfile();
  const resources = [...ascii('8BIM'), ...u16(1039), 0, 0, ...u32(profile.length), ...profile, ...Array(profile.length % 2).fill(0)];
  const merged = [0, 1, 2].map(c => packChannel(flat, width, height, c));
  return new Blob([
    Uint8Array.from([
      ...ascii('8BPS'), ...u16(1), 0, 0, 0, 0, 0, 0, ...u16(3), ...u32(height), ...u32(width), ...u16(8), ...u16(3),
      ...u32(0), // no palette
      ...u32(resources.length), ...resources,
      ...u32(4 + info + pad + 4), ...u32(info + pad), ...u16(layers.length),
    ]),
    ...records, ...pixels,
    Uint8Array.from([...Array(pad).fill(0), ...u32(0), ...u16(1)]),
    ...merged.map(m => m.counts), ...merged.map(m => m.rows),
  ], { type: 'image/vnd.adobe.photoshop' });
}
