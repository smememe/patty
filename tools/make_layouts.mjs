// Generates the built-in device layouts in src/layouts/ (run: node tools/make_layouts.mjs).
// A layout is plain data (shapes + controls), so a future layout editor can produce the same format.
//
// FM-1: the order and notes of the schematic in smememe/fm1-macropad-patch, sized for reading.
// SMC-PAD Pocket: drawn from the published size (about 105.6 x 106.7 mm) and the measured pads
// (19.4 mm square, 4 mm apart). Pad 1 is bottom-left (checked on the unit, 2026-11-22).

import { writeFileSync, mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const OUT = join(dirname(fileURLToPath(import.meta.url)), '..', 'src', 'layouts');

function fm1() {
  // The body keeps the real width (161.5 mm at 6 px/mm). Everything on it was set by eye on
  // 2026-12-19: larger buttons and keys than on the unit, so that their names are easy to read.
  const M = 20, bodyW = 969, bodyH = 600;
  const rect = (x, y, w, h, r, style) => ({ type: 'rect', x, y, w, h, r, style });
  const vent = (cx, cy) => rect(cx - 4, cy - 4, 8, 8, 4, 'vent');
  const PITCH = 57; // of the keys
  const shapes = [
    rect(M, M, bodyW, bodyH, 55, 'body'),
    // The display: the middle of its thick frame (SCREEN_RIM in render.js). As on the unit, the round of
    // the corners ends level with the edges of the screen: the radius outside is as large as the rim.
    rect(292.5, 84, 201, 201, 12, 'dashed'),
    rect(540, 182, 404, 148, 16, 'group'),
    rect(64, 284, 162, 54, 12, 'group'),
    rect(40, 358, 929, 242, 36, 'group'),
    vent(742, 256),
    ...[3.5, 6.5, 10.5, 13.5].map(k => vent(77 + PITCH * k, 477)),
  ];

  const knob = (x, y, name, noteCw) => ({
    id: 'knob.' + name, kind: 'knob', label: name, x, y, r: 20, textW: 112,
    ...(noteCw == null ? { inactive: true } : { noteCw, noteCcw: noteCw + 8 }),
  });
  const button = (label, x, y, w, h, note) => ({
    id: 'btn.' + label, kind: 'button', label, x, y, w, h, r: 5, note,
    ...(label === 'PLAY/STOP' ? { caption: 'PLAY\n/\nSTOP' } : {}),
  });
  const BUTTONS = ['FX', 'SEL', 'ENV', 'LFO', 'EDIT', 'GLO', 'HOME', 'SAVE', 'ARP', 'SEQ', 'PLAY/STOP', 'REC'];

  // 27 keys (F3 = 53 to G5 = 79), named by number, or by what the unit prints on them.
  const key = (note, label, x, y) => ({ id: 'key.' + note, kind: 'key', label, x, y, w: 50, h: 102, r: 25, note });
  const PRINTED = { 54: 'OP1', 56: 'OP2', 58: 'OP3', 61: 'OP4', 63: 'OP5', 66: 'OP6', 68: 'PIT', 70: 'GLO', 73: 'MONO', 75: 'POLY', 78: '16' };
  const notes = Array.from({ length: 27 }, (_, i) => 53 + i);
  const white = notes.filter(n => !PRINTED[n]);
  const whiteX = n => 52 + PITCH * white.indexOf(n);

  const controls = [
    knob(89, 92, 'MASTER', null),
    knob(201, 92, 'SELECT', 87),
    knob(89, 204, 'PRESETS', 93),
    knob(201, 204, 'ALGORITHM', 88),
    ...[574, 686, 798, 910].map((x, i) => knob(x, 92, 'KNOB' + (i + 1), 89 + i)),
    button('OCT−', 76, 294, 64, 30, 39),
    button('OCT+', 150, 294, 64, 30, 40),
    ...BUTTONS.map((label, k) => button(label, 555 + 64 * (k % 6), 195 + 64 * Math.floor(k / 6), 54, 54, 41 + k)),
    ...white.map((n, i) => key(n, n === 79 ? '17' : String(i + 1), whiteX(n), 481)),
    ...notes.filter(n => PRINTED[n]).map(n => key(n, PRINTED[n], whiteX(n - 1) + PITCH / 2, 371)),
  ];
  return {
    format: 'padkey-layout', version: 1,
    id: 'fm1', name: 'FM-1', maker: 'M-VAVE',
    note: 'Needs the FM-1 Macropad Patch firmware (github.com/smememe/fm1-macropad-patch).',
    match: { port: 'FM-1', channel: 1 },
    width: bodyW + 2 * M, height: bodyH + 2 * M, shapes, controls,
  };
}

function smcPadPocket() {
  const S = 5; // px per mm
  const bodyW = 105.6 * S, bodyH = 106.7 * S, pad = 19.4 * S, gap = 4 * S;
  const grid = 4 * pad + 3 * gap;
  const m = 24; // margin around the body
  const ox = m + (bodyW - grid) / 2, oy = m + (bodyH - grid) / 2;
  const round = v => Math.round(v * 10) / 10;
  const controls = [];
  for (let k = 0; k < 16; k++) {
    // Pad 1 bottom-left, left to right, bottom row first (checked on the unit, 2026-11-22).
    const col = k % 4, rowFromBottom = Math.floor(k / 4);
    controls.push({
      id: 'pad.' + (k + 1), kind: 'pad', label: 'Pad ' + (k + 1),
      x: round(ox + col * (pad + gap)), y: round(oy + (3 - rowFromBottom) * (pad + gap)),
      w: round(pad), h: round(pad), r: 4, note: 36 + k,
    });
  }
  return {
    format: 'padkey-layout', version: 1,
    id: 'smc-pad-pocket', name: 'SMC-PAD Pocket', maker: 'M-VAVE / SINCO',
    note: 'Notes are the factory Presets 1 (36-51). A unit set to other notes is matched with noteShift.',
    // macOS names the pad port "…Pocket-Master"; Windows names it plain "SMC-PAD Pocket" next to
    // "MIDIIN2 (SMC-PAD Pocket)" / "MIDIIN3 (…)", which must not match (seen on Windows 11).
    // byUnit: several can be plugged in, and they are told apart by the unit of the port (F-01).
    match: { port: 'SMC-PAD Pocket-Master', portExact: ['SMC-PAD Pocket'], channel: 10, byUnit: true },
    width: round(bodyW + 2 * m), height: round(bodyH + 2 * m),
    shapes: [{ type: 'rect', x: m, y: m, w: round(bodyW), h: round(bodyH), r: 30, style: 'body' }],
    controls,
  };
}

export const makeLayouts = () => [fm1(), smcPadPocket()];
export const layoutText = layout => JSON.stringify(layout, null, 1) + '\n';

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  mkdirSync(OUT, { recursive: true });
  for (const layout of makeLayouts()) {
    const file = join(OUT, layout.id + '.json');
    writeFileSync(file, layoutText(layout));
    console.log('wrote', file, layout.controls.length, 'controls');
  }
}
