// The texts and stamps placed on the WIP image.
// Like the rest of the image, positions and sizes are in units of the short side, from the middle of the frame.
// A part looks the same in every shape but has its own spot in each: { text, font, color, spots: { [shape]: { x, y, size, angle } } }.
// A stamp has the id of its picture instead of the text: { stamp, spots }; its size is the long side.

import { drawNoisy, noiseBox } from './wip-noise.js?v=bdb72029';
import { WIP_SHAPES } from './wip.js?v=bdb72029';

/** `scale` evens out how large the fonts look, so changing the font keeps the apparent size. */
export const WIP_FONTS = [
  { name: 'Abel', scale: 1 },
  { name: 'Fredoka', scale: 0.95, weight: 600 },
  { name: 'Special Elite', scale: 0.95 },
  { name: 'Abril Fatface', scale: 0.95 },
  { name: 'Yellowtail', scale: 1.1 },
  { name: 'DotGothic16 Latin', label: 'DotGothic16', scale: 1.05 },
  { name: 'Racing Sans One', scale: 1 },
  { name: 'Sedgwick Ave', scale: 1 },
];
export const WIP_TEXT_SIZE = 0.024;
const SIZE_MIN = 0.012;
const SIZE_MAX = 1;


/** The CSS font of a part whose size is `px` pixels. */
export function wipFont(name, px) {
  const { scale = 1, weight = 400 } = WIP_FONTS.find(f => f.name === name) ?? {};
  return `${weight} ${px * scale}px "${name}", "Hiragino Maru Gothic ProN", "Yu Gothic UI", sans-serif`;
}

/** Width and height of the ink for a size of 1, and where the text starts (`left`, `base`) from the middle of it. */
export function wipTextBox(ctx, part) {
  const em = 200;
  ctx.save();
  ctx.font = wipFont(part.font, em);
  ctx.textAlign = 'left';
  ctx.textBaseline = 'alphabetic';
  const m = ctx.measureText(part.text);
  ctx.restore();
  const w = (m.actualBoundingBoxLeft + m.actualBoundingBoxRight) / em;
  const h = (m.actualBoundingBoxAscent + m.actualBoundingBoxDescent) / em;
  return { w, h, left: m.actualBoundingBoxLeft / em - w / 2, base: m.actualBoundingBoxAscent / em - h / 2 };
}

/** Width and height of a stamp for a size of 1. */
export function wipStampBox({ width, height }) {
  const long = Math.max(width, height);
  return { w: width / long, h: height / long };
}

/** Keeps the size in range and the middle of the part inside the frame. */
export function clampSpot(shape, spot) {
  const limit = (v, room) => Math.min(room, Math.max(-room, v));
  return {
    x: limit(spot.x, shape.w / 2),
    y: limit(spot.y, shape.h / 2),
    size: Math.min(SIZE_MAX, Math.max(SIZE_MIN, spot.size)),
    angle: spot.angle,
  };
}

/** Degrees in -180..180; close to a multiple of 45 becomes exactly that. */
export function snapAngle(degrees, within = 6) {
  const a = ((degrees + 180) % 360 + 360) % 360 - 180;
  const stop = Math.round(a / 45) * 45;
  return (Math.abs(a - stop) <= within ? stop : a) || 0;
}

export const isSnapped = angle => angle % 45 === 0;

/** The spot after the point `from` was dragged to `to`, both from the middle of the part: turns and resizes it, without snapping. */
export function turnSpot(shape, spot, from, to) {
  const k = Math.hypot(to.x, to.y) / Math.max(0.001, Math.hypot(from.x, from.y));
  const turn = (Math.atan2(to.y, to.x) - Math.atan2(from.y, from.x)) * 180 / Math.PI;
  return clampSpot(shape, { ...spot, size: spot.size * k, angle: spot.angle + turn });
}

/** Whether the point is on the part; `pad` makes small text easier to hit. */
export function hitsSpot(spot, box, point, pad) {
  const a = -spot.angle * Math.PI / 180;
  const dx = point.x - spot.x;
  const dy = point.y - spot.y;
  const x = dx * Math.cos(a) - dy * Math.sin(a);
  const y = dx * Math.sin(a) + dy * Math.cos(a);
  return Math.abs(x) <= box.w * spot.size / 2 + pad && Math.abs(y) <= box.h * spot.size / 2 + pad;
}

/** Cells along the long side of the map of where a stamp is painted. */
export const INK_CELLS = 128;

/** Where a stamp is painted, from the alpha of its picture drawn at `width` x `height`: 1 where it is not see-through. */
export function inkMap(alphaAt, width, height) {
  const cells = new Uint8Array(width * height);
  for (let i = 0; i < cells.length; i++) cells[i] = alphaAt(i) > 32 ? 1 : 0;
  return { cells, width, height };
}

/** The point on the part's own picture, 0 to 1 across and down, whatever way the part is turned. */
export function spotPoint(spot, box, point) {
  const a = -spot.angle * Math.PI / 180;
  const dx = point.x - spot.x;
  const dy = point.y - spot.y;
  const x = dx * Math.cos(a) - dy * Math.sin(a);
  const y = dx * Math.sin(a) + dy * Math.cos(a);
  return { u: x / (box.w * spot.size) + 0.5, v: y / (box.h * spot.size) + 0.5 };
}

/**
 * Whether the point is on a painted part of a stamp, or within `pad` of one (in units of the short side),
 * so the see-through gaps of a stamp such as scattered sparkles leave what is under them to be taken.
 */
export function hitsInk(ink, spot, box, point, pad) {
  const { u, v } = spotPoint(spot, box, point);
  const cx = u * ink.width;
  const cy = v * ink.height;
  // The map is as long as the box's long side; one cell is that side over the cells.
  const cell = Math.max(box.w, box.h) * spot.size / Math.max(ink.width, ink.height);
  const r = Math.min(16, pad / cell);
  const x0 = Math.max(0, Math.floor(cx - r));
  const x1 = Math.min(ink.width - 1, Math.floor(cx + r));
  const y0 = Math.max(0, Math.floor(cy - r));
  const y1 = Math.min(ink.height - 1, Math.floor(cy + r));
  for (let y = y0; y <= y1; y++) {
    for (let x = x0; x <= x1; x++) {
      if (!ink.cells[y * ink.width + x]) continue;
      if (Math.hypot(x + 0.5 - cx, y + 0.5 - cy) <= r + 0.71) return true;
    }
  }
  return false;
}

/** The upright rectangle around a part: its middle and half its width and height. */
export function spotBounds(spot, box) {
  const a = spot.angle * Math.PI / 180;
  const w = box.w * spot.size / 2;
  const h = box.h * spot.size / 2;
  return {
    x: spot.x,
    y: spot.y,
    w: Math.abs(w * Math.cos(a)) + Math.abs(h * Math.sin(a)),
    h: Math.abs(w * Math.sin(a)) + Math.abs(h * Math.cos(a)),
  };
}

/**
 * The place of a part in the shape `to`, from its place in `from`: the same size and angle, at the same place
 * relative to the frame, moved in where it would stick out. A part larger than the frame stays at the middle of it.
 */
export function carrySpot(from, to, spot, box) {
  const moved = clampSpot(to, { ...spot, x: spot.x * to.w / from.w, y: spot.y * to.h / from.h });
  const half = spotBounds(moved, box);
  const inside = (v, reach, room) => reach >= room ? 0 : Math.min(room - reach, Math.max(reach - room, v));
  return { ...moved, x: inside(moved.x, half.w, to.w / 2), y: inside(moved.y, half.h, to.h / 2) };
}

/** The smallest move that puts one of the three lines of a part (start, middle, end) on a line it can align with. */
function snapLine(mid, half, lines, within) {
  const near = lines
    .map(({ line, side }) => ({ line, move: line - (mid + side * half) }))
    .filter(c => Math.abs(c.move) <= within)
    .sort((p, q) => Math.abs(p.move) - Math.abs(q.move))[0];
  return near ? { value: mid + near.move, line: near.line } : { value: mid, line: null };
}

/** A part whose longer side is below this is small: it is set down finely, among other small ones. */
const SMALL_PART = 0.1;
/** How far, in screen pixels, a part of these bounds is drawn to a line. */
export const snapReach = ({ w, h }) => Math.max(w, h) * 2 < SMALL_PART ? 3 : 6;

/**
 * Moves a part onto the middle of the frame, the edges of the window, the middle of the border, or the same line of another part.
 * `lineX` and `lineY` tell which lines to show.
 */
export function snapPlace(shape, border, bounds, others, within) {
  const axis = (size, mid, half) => [
    { line: 0, side: 0 },
    ...[-1, 1].flatMap(side => [
      { line: side * (size / 2 - border), side },
      { line: side * (size - border) / 2, side: 0 },
    ]),
    ...others.flatMap(o => [-1, 0, 1].map(side => ({ line: o[mid] + side * o[half], side }))),
  ];
  const x = snapLine(bounds.x, bounds.w, axis(shape.w, 'x', 'w'), within);
  const y = snapLine(bounds.y, bounds.h, axis(shape.h, 'y', 'h'), within);
  return { x: x.value, y: y.value, lineX: x.line, lineY: y.line };
}

/** The spot that keeps the start of the text in place when its width for a size of 1 changes. */
export function keepStart(shape, spot, before, after) {
  const d = (after - before) * spot.size / 2;
  const a = spot.angle * Math.PI / 180;
  return clampSpot(shape, { ...spot, x: spot.x + d * Math.cos(a), y: spot.y + d * Math.sin(a) });
}

export const wipDay = date => `${date.getFullYear()}.${String(date.getMonth() + 1).padStart(2, '0')}.${String(date.getDate()).padStart(2, '0')}`;

/** A part with the day it was written on (`day`) gets today's instead. */
export function withToday(part, today) {
  return part.day && typeof part.text === 'string' ? { ...part, text: part.text.replace(part.day, today), day: today } : part;
}

/**
 * The parts of a stored list that can still be drawn with the `stamps` there are (their ids), or null when it is not a list.
 * Only a text has a day, and of two parts with one id the first is kept. A size out of range comes back into it.
 */
export function usableParts(list, stamps = []) {
  if (!Array.isArray(list)) return null;
  const isSpot = s => s !== null && typeof s === 'object' && ['x', 'y', 'size', 'angle'].every(k => Number.isFinite(s[k])) && s.size > 0;
  const seen = new Set();
  return list.filter(p => p !== null && typeof p === 'object'
    && typeof p.id === 'string'
    && (p.stamp === undefined
      ? ['text', 'font', 'color'].every(k => typeof p[k] === 'string') && (p.day === undefined || typeof p.day === 'string')
      : stamps.includes(p.stamp) && p.day === undefined)
    && WIP_SHAPES.every(s => isSpot(p.spots?.[s.id]))
    && !seen.has(p.id) && seen.add(p.id))
    .map(p => ({ ...p, spots: { ...p.spots, ...Object.fromEntries(WIP_SHAPES.map(s => [s.id, { ...p.spots[s.id], size: Math.min(SIZE_MAX, Math.max(SIZE_MIN, p.spots[s.id].size)) }])) } }))
    // A font that is not offered any more.
    .map(p => p.stamp || WIP_FONTS.some(f => f.name === p.font) ? p : { ...p, font: WIP_FONTS[0].name });
}

/** The texts lie over the stamps, whichever was added first. */
export const textsOnTop = parts => [...parts.filter(p => p.stamp), ...parts.filter(p => !p.stamp)];

/** Draws the parts on a finished image of `width` x `height`. `stamps` maps the ids of the stamps to their pictures; one that is missing is left out. `plain` leaves out the noise. */
export function drawWipParts(ctx, width, height, parts, shapeId, stamps = new Map(), { plain = false } = {}) {
  const unit = Math.min(width, height);
  for (const part of parts) {
    const spot = part.spots[shapeId];
    const px = spot.size * unit;
    ctx.save();
    ctx.translate(width / 2 + spot.x * unit, height / 2 + spot.y * unit);
    ctx.rotate(spot.angle * Math.PI / 180);
    if (part.stamp) {
      const picture = stamps.get(part.stamp);
      if (!picture) { ctx.restore(); continue; }
      const { w, h } = wipStampBox(picture);
      const paint = (on, what = picture) => {
        on.imageSmoothingQuality = 'high';
        on.drawImage(what, -w * px / 2, -h * px / 2, w * px, h * px);
      };
      const noisy = picture.noisy && !plain;
      if (!noisy) paint(ctx);
      ctx.restore();
      if (noisy) {
        const [x, y] = [width / 2 + spot.x * unit, height / 2 + spot.y * unit];
        const box = noiseBox(width, height, x, y, Math.hypot(w, h) * px / 2 + 1);
        if (box) drawNoisy(ctx, width, height, (on, what) => {
          on.translate(x, y);
          on.rotate(spot.angle * Math.PI / 180);
          paint(on, what);
        }, [picture.src, x, y, px, spot.angle].join(' '), box, picture);
      }
      continue;
    }
    const box = wipTextBox(ctx, part);
    ctx.font = wipFont(part.font, px);
    ctx.textAlign = 'left';
    ctx.textBaseline = 'alphabetic';
    ctx.fillStyle = part.color;
    ctx.fillText(part.text, box.left * px, box.base * px);
    ctx.restore();
  }
}
