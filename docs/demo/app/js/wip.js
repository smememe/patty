// WIP image: one picture placed in a frame with a thick border.
// All positions are in units of the short side of the finished image, so the screen and the files match.

import { drawNoisy } from './wip-noise.js?v=16b6a90e';
import { tr } from './i18n.js?v=16b6a90e';

/** `label` is the tooltip of the button. `png` and `jpeg` are the width and height of the files; `view` is the largest short side on the screen. */
export const WIP_SHAPES = [
  { id: 'square', label: tr('正方形'), w: 1, h: 1, png: [1500, 1500], jpeg: [1000, 1000], view: 720 },
  { id: 'tall', label: tr('縦 9:16'), w: 1, h: 16 / 9, png: [1080, 1920], jpeg: [675, 1200], view: 506 },
  { id: 'wide', label: tr('横 16:9'), w: 16 / 9, h: 1, png: [1920, 1080], jpeg: [1200, 675], view: 506 },
];
/** How far the picture stays from the edges, in units of the short side. A taste with a thinner frame has its own `border`; it comes with the size of the picture. */
export const WIP_BORDER = 0.06;
export const WIP_ZOOM_MAX = 5;

/** Width and height of the window inside the border. */
export function wipWindow(shape, border = WIP_BORDER) {
  return { w: shape.w - border * 2, h: shape.h - border * 2 };
}

/** Width and height of the picture at `zoom`; 1 is the smallest size that fills the window. */
export function wipPictureSize(image, shape, zoom, border = image.border ?? WIP_BORDER) {
  const win = wipWindow(shape, border);
  const fit = Math.max(win.w / image.width, win.h / image.height);
  return { w: image.width * fit * zoom, h: image.height * fit * zoom };
}

/** Turned pictures are this much larger than they must be, so rounding to whole pixels cannot open a gap at a corner. */
const TURN_SPARE = 1.004;

/** Width and height a picture turned by `angle` degrees needs to cover the window when its middle is at the middle. */
function coverSize(win, angle) {
  const a = angle * Math.PI / 180;
  const c = Math.abs(Math.cos(a));
  const s = Math.abs(Math.sin(a));
  return { w: win.w * c + win.h * s, h: win.w * s + win.h * c };
}

/**
 * The smallest zoom. A picture with see-through surroundings (`loose`) may leave part of the window empty, the others may not,
 * so a turned one has to be larger.
 */
export function wipZoomMin(image, shape, border = image.border ?? WIP_BORDER, angle = 0) {
  const size = wipPictureSize(image, shape, 1, border);
  const win = wipWindow(shape, border);
  if (image.loose) return Math.min(win.w / size.w, win.h / size.h) * 0.7;
  if (!angle) return 1;
  const need = coverSize(win, angle);
  return Math.max(need.w / size.w, need.h / size.h) * TURN_SPARE;
}

/** Turns the point (`x`, `y`) by `angle` degrees. */
function turned(x, y, angle) {
  const a = angle * Math.PI / 180;
  return { x: x * Math.cos(a) - y * Math.sin(a), y: x * Math.sin(a) + y * Math.cos(a) };
}

/**
 * Keeps the zoom in range and the window covered, or a loose picture inside it. `x` and `y` are the middle of the picture
 * from the middle of the frame, `angle` how far it is turned in degrees.
 */
export function clampWipView(image, shape, view, border = image.border ?? WIP_BORDER) {
  const angle = view.angle ?? 0;
  const zoom = Math.min(WIP_ZOOM_MAX, Math.max(wipZoomMin(image, shape, border, angle), view.zoom));
  const size = wipPictureSize(image, shape, zoom, border);
  const win = wipWindow(shape, border);
  const limit = (v, low, high) => Math.min(high, Math.max(low, v)) || 0;
  if (image.loose) {
    // The middle stays where the turned picture still reaches the window.
    const reach = coverSize(size, angle);
    return { zoom, angle, x: limit(view.x, -Math.max(reach.w, win.w) / 2, Math.max(reach.w, win.w) / 2), y: limit(view.y, -Math.max(reach.h, win.h) / 2, Math.max(reach.h, win.h) / 2) };
  }
  // Seen from the picture, every corner of the window has to lie inside it; along each of its sides that is a range.
  const corners = [[-1, -1], [1, -1], [1, 1], [-1, 1]].map(([sx, sy]) => turned(sx * win.w / 2, sy * win.h / 2, -angle));
  const middle = turned(view.x, view.y, -angle);
  const range = (axis, half) => {
    const values = corners.map(c => c[axis]);
    const low = Math.max(...values) - half;
    const high = Math.min(...values) + half;
    // The zoom is enough for the middle; a hair of rounding is no reason to jump.
    return high < low ? [(low + high) / 2, (low + high) / 2] : [low, high];
  };
  const [xl, xh] = range('x', size.w / 2);
  const [yl, yh] = range('y', size.h / 2);
  const place = turned(limit(middle.x, xl, xh), limit(middle.y, yl, yh), angle);
  return { zoom, angle, x: place.x || 0, y: place.y || 0 };
}

/** Angles this close to a quarter turn (0, 90, 180 or -90 degrees) become it, so the picture is easy to set square. */
export const WIP_ANGLE_SNAP = 3;
export const snapPictureAngle = angle => {
  const a = ((angle + 180) % 360 + 360) % 360 - 180;
  const square = Math.round(a / 90) * 90;
  if (Math.abs(a - square) > WIP_ANGLE_SNAP) return a;
  // -180 and 180 are the same; one name keeps the comparison with straight simple.
  return square === -180 ? 180 : square || 0;
};
export const isSquareAngle = angle => angle % 90 === 0;

/** Changes the zoom while the point (`px`, `py`, from the middle of the frame) stays on the same spot of the picture. */
export function zoomWipView(image, shape, view, zoom, px = 0, py = 0, border = image.border ?? WIP_BORDER) {
  const next = Math.min(WIP_ZOOM_MAX, Math.max(wipZoomMin(image, shape, border, view.angle ?? 0), zoom));
  const k = next / view.zoom;
  return clampWipView(image, shape, { ...view, zoom: next, x: px - (px - view.x) * k, y: py - (py - view.y) * k }, border);
}

/** The slider runs 0..100; equal steps multiply the size by the same amount. */
export const wipZoomFromSlider = (value, min = 1) => min * (WIP_ZOOM_MAX / min) ** (value / 100);
export const wipSliderFromZoom = (zoom, min = 1) => (Math.log(zoom / min) / Math.log(WIP_ZOOM_MAX / min)) * 100;

/** Whole pixels the picture takes up when the finished image is `width` x `height`; never smaller than the window, unless it is loose. */
export function wipPicturePixels(width, height, image, shape, view, border = image.border ?? WIP_BORDER) {
  const unit = Math.min(width, height);
  const b = Math.round(unit * border);
  const size = wipPictureSize(image, shape, view.zoom, border);
  if (image.loose || view.angle) return { w: Math.max(1, Math.round(size.w * unit)), h: Math.max(1, Math.round(size.h * unit)) };
  return {
    w: Math.max(width - b * 2, Math.round(size.w * unit)),
    h: Math.max(height - b * 2, Math.round(size.h * unit)),
  };
}

/** Beyond this many pixels only the part in sight is drawn; a very long picture would be millions wide. */
const WIP_DRAW_MAX = 16384;

/** Draws `picture` at `w` x `h` from (`x`, `y`); `sight` is the area that can be seen, in the same coordinates. */
function drawPicture(ctx, picture, x, y, w, h, sight) {
  if (Math.max(w, h) <= WIP_DRAW_MAX) {
    ctx.drawImage(picture, x, y, w, h);
    return;
  }
  // Whole source pixels, with some to spare for the smoothing at the edges.
  const part = (from, size, low, high, pixels) => {
    const k = pixels / size;
    const start = Math.max(0, Math.floor((low - from) * k) - 2);
    const end = Math.min(pixels, Math.ceil((high - from) * k) + 2);
    return { start, length: end - start, at: from + start / k, size: (end - start) / k };
  };
  const px = part(x, w, sight.left, sight.right, picture.width);
  const py = part(y, h, sight.top, sight.bottom, picture.height);
  if (px.length <= 0 || py.length <= 0) return;
  ctx.drawImage(picture, px.start, py.start, px.length, py.length, px.at, py.at, px.size, py.size);
}

/**
 * Draws the finished image on a canvas of `width` x `height`. `picture` may be null for the empty frame;
 * it is drawn at `w` x `h` whole pixels, so one that already has that size is copied as it is.
 * `loose` pictures may leave part of the window empty. `frame` is a picture laid over all of it. `behind` draws on the paper first, given the place of the picture.
 */
export function drawWip(ctx, width, height, picture, { w, h } = {}, view, { color, empty = '#FFFFFF', border = WIP_BORDER, loose = false, behind = null, frame = null }) {
  const unit = Math.min(width, height);
  const b = Math.round(unit * border);
  const win = { w: width - b * 2, h: height - b * 2 };
  ctx.fillStyle = color;
  ctx.fillRect(0, 0, width, height);
  ctx.save();
  ctx.beginPath();
  ctx.rect(b, b, win.w, win.h);
  ctx.clip();
  // A picture with see-through parts gets paper behind it.
  ctx.fillStyle = empty;
  ctx.fillRect(b, b, win.w, win.h);
  if (picture) drawWipPicture(ctx, width, height, picture, { w, h }, view, { border, loose, behind });
  ctx.restore();
  if (frame) drawWipFrame(ctx, width, height, frame);
}

/** A frame that is marked as `noisy` gets color noise and fringes, unless it is drawn `plain`. */
export function drawWipFrame(ctx, width, height, frame, { plain = false } = {}) {
  const paint = on => {
    on.imageSmoothingEnabled = true;
    on.imageSmoothingQuality = 'high';
    on.drawImage(frame, 0, 0, width, height);
  };
  if (frame.noisy && !plain) drawNoisy(ctx, width, height, paint, frame.src);
  else paint(ctx);
}

/**
 * The picture in its place, with what is `behind` it, not cut off at the window. `only` draws one of the two ('picture' or 'behind').
 */
export function drawWipPicture(ctx, width, height, picture, { w, h }, view, { border = WIP_BORDER, loose = false, behind = null, only = null }) {
  const unit = Math.min(width, height);
  const b = Math.round(unit * border);
  const win = { w: width - b * 2, h: height - b * 2 };
  const draw = (x, y, sight) => {
    if (only !== 'picture') behind?.(ctx, x, y, w, unit);
    if (only === 'behind') return;
    ctx.imageSmoothingEnabled = true;
    ctx.imageSmoothingQuality = 'high';
    drawPicture(ctx, picture, x, y, w, h, sight);
  };
  ctx.save();
  if (view.angle) {
    // Turned: about its middle. The zoom keeps the window covered.
    ctx.translate(width / 2 + view.x * unit, height / 2 + view.y * unit);
    ctx.rotate(view.angle * Math.PI / 180);
    const middle = turned(-view.x * unit, -view.y * unit, -view.angle);
    const reach = Math.hypot(width, height) / 2;
    draw(-w / 2, -h / 2, {
      left: middle.x - reach, right: middle.x + reach, top: middle.y - reach, bottom: middle.y + reach,
    });
  } else {
    const left = Math.round(width / 2 + view.x * unit - w / 2);
    const top = Math.round(height / 2 + view.y * unit - h / 2);
    const x = loose ? left : Math.min(b, Math.max(b + win.w - w, left));
    const y = loose ? top : Math.min(b, Math.max(b + win.h - h, top));
    draw(x, y, { left: 0, right: width, top: 0, bottom: height });
  }
  ctx.restore();
}
