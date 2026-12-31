// The loose line around a figure in a picture with see-through surroundings. Runs in the worker, so it uses OffscreenCanvas.
import { cutLine, dropSpecks } from './cutline.js?v=bdb72029';

/** How far the line keeps from the figure, and how much it rounds the corners, in parts of the figure's long side. */
export const LINE_GAP = 0.024;
export const LINE_EASE = 0.012;

/** Cells along the long side of the copy the line is searched in; the line keeps its distance, so a small copy is enough. */
export const LINE_CELLS = 840;
/** Groups of fewer cells are dirt, not a figure. */
const SPECK = 12;

/** The loops of the line in pixels of `bitmap`, every 4th point kept, or null when the picture has no see-through surroundings. */
export function outlineLoops(bitmap) {
  const c = new OffscreenCanvas(1, 1);
  const ctx = c.getContext('2d', { willReadFrequently: true });
  const alphas = (w, h, ...place) => {
    c.width = w;
    c.height = h;
    ctx.imageSmoothingQuality = 'high';
    ctx.drawImage(bitmap, ...place);
    const { data } = ctx.getImageData(0, 0, w, h);
    return i => data[i * 4 + 3];
  };

  // First where the figure is, from a small copy of the whole picture.
  const rough = Math.min(1, LINE_CELLS / Math.max(bitmap.width, bitmap.height));
  const rw = Math.max(1, Math.round(bitmap.width * rough));
  const rh = Math.max(1, Math.round(bitmap.height * rough));
  const faint = alphas(rw, rh, 0, 0, rw, rh);
  let empty = 0;
  for (let i = 0; i < rw * rh; i++) if (faint(i) < 16) empty++;
  // A few see-through pixels, such as a soft edge, do not make a figure.
  if (empty === rw * rh || empty < rw * rh * 0.02) return null;
  const figure = dropSpecks(i => faint(i) >= 16, rw, rh, SPECK);
  let [x0, y0, x1, y1] = [rw, rh, -1, -1];
  figure.forEach((on, i) => {
    if (!on) return;
    const x = i % rw;
    const y = (i - x) / rw;
    x0 = Math.min(x0, x); x1 = Math.max(x1, x);
    y0 = Math.min(y0, y); y1 = Math.max(y1, y);
  });
  const left = x0 * bitmap.width / rw;
  const top = y0 * bitmap.height / rh;
  const w = (x1 + 1) * bitmap.width / rw - left;
  const h = (y1 + 1) * bitmap.height / rh - top;

  // Then the line itself, from a copy of only that part.
  const k = LINE_CELLS / Math.max(w, h);
  const pad = Math.ceil((LINE_GAP + LINE_EASE) * LINE_CELLS) + 8;
  const gw = Math.ceil(w * k) + pad * 2;
  const gh = Math.ceil(h * k) + pad * 2;
  const alpha = alphas(gw, gh, left, top, w, h, pad, pad, w * k, h * k);
  const loopsFrom = least => {
    const cells = dropSpecks(i => alpha(i) >= least, gw, gh, SPECK);
    return cutLine(i => cells[i] === 1, gw, gh, LINE_GAP * LINE_CELLS, LINE_EASE * LINE_CELLS);
  };
  let loops = loopsFrom(81);
  // A picture painted thinly all over has nothing that solid.
  if (!loops.length) loops = loopsFrom(16);
  if (!loops.length) return null;
  return loops.map(loop => loop.filter((_, i) => i % 4 === 0).map(([x, y]) => [left + (x + 0.5 - pad) / k, top + (y + 0.5 - pad) / k]));
}
