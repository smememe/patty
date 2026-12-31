// A small ICC profile (version 2) that says the colors are sRGB.

const u16 = v => [(v >> 8) & 255, v & 255];
const u32 = v => [(v >>> 24) & 255, (v >>> 16) & 255, (v >>> 8) & 255, v & 255];
const ascii = s => [...s].map(c => c.charCodeAt(0));
const fixed = v => u32(Math.round(v * 65536));
const xyz = (...v) => [...ascii('XYZ '), ...u32(0), ...v.flatMap(fixed)];
const WHITE = [0.9642, 1, 0.8249]; // D50, to which the colors below are adapted
const STEPS = 1024;
const toLinear = v => v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;

/** @returns {Uint8Array} */
export function srgbProfile() {
  const name = 'sRGB IEC61966-2.1';
  const curve = [...ascii('curv'), ...u32(0), ...u32(STEPS),
    ...Array.from({ length: STEPS }, (_, i) => u16(Math.round(toLinear(i / (STEPS - 1)) * 65535))).flat()];
  const blocks = [
    [['desc'], [...ascii('desc'), ...u32(0), ...u32(name.length + 1), ...ascii(name), 0, ...Array(4 + 4 + 2 + 1 + 67).fill(0)]],
    [['cprt'], [...ascii('text'), ...u32(0), ...ascii('No copyright'), 0]],
    [['wtpt'], xyz(...WHITE)],
    [['rXYZ'], xyz(0.43607, 0.22249, 0.01392)],
    [['gXYZ'], xyz(0.38515, 0.71687, 0.09708)],
    [['bXYZ'], xyz(0.14307, 0.06061, 0.7141)],
    [['rTRC', 'gTRC', 'bTRC'], curve],
  ];
  const count = blocks.reduce((n, [tags]) => n + tags.length, 0);
  let at = 128 + 4 + count * 12;
  const table = [];
  const body = [];
  for (const [tags, data] of blocks) {
    for (const tag of tags) table.push(...ascii(tag), ...u32(at), ...u32(data.length));
    const padded = [...data, ...Array((4 - data.length % 4) % 4).fill(0)];
    body.push(...padded);
    at += padded.length;
  }
  const header = [
    ...u32(at), ...u32(0), ...u32(0x02100000), ...ascii('mntrRGB XYZ '),
    ...[2026, 1, 1, 0, 0, 0].flatMap(u16), ...ascii('acsp'), ...Array(4 + 4 + 4 + 4 + 8 + 4).fill(0), ...WHITE.flatMap(fixed),
  ];
  return Uint8Array.from([...header, ...Array(128 - header.length).fill(0), ...u32(count), ...table, ...body]);
}
