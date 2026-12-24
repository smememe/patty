// Faint color noise over the frame and the stamps of a taste, and the color fringes of an old screen.
// It is laid on while drawing, so its grain has one size whatever the size of the stamp, and the same picture has the same noise each time.

const CELLS = 256;
/** Grains along the short side of the image: 2 pixels each at 1500. */
const PER_UNIT = 750;
/** The strongest a grain covers what is below it. */
export const NOISE_STRENGTH = 0.26;

/** The same row of numbers each time. */
function chance() {
  let seed = 20261223;
  return () => {
    seed = (seed + 0x6D2B79F5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 2 ** 32;
  };
}

/** The pixels of a square of noise, `cells` wide: bright colors, each as see-through as chance has it. */
export function noisePixels(cells, strength = NOISE_STRENGTH) {
  const random = chance();
  const data = new Uint8ClampedArray(cells * cells * 4);
  for (let i = 0; i < data.length; i += 4) {
    // As bright as the color gets: dark grains make the light green gray.
    const rgb = [random(), random(), random()];
    const top = Math.max(...rgb, 0.001);
    rgb.forEach((v, c) => { data[i + c] = v / top * 255; });
    data[i + 3] = random() * strength * 255;
  }
  return data;
}

const rgbOf = hex => [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16));
/** The strongest a grain covers a light color. It is as light as that one, so it takes more to be seen. */
const LIGHT_STRENGTH = 0.8;
/** The noise for a light color: only `colors`, which are as light and as strong as it. Any other makes it look dirty. */
export function lightNoisePixels(cells, colors) {
  const random = chance();
  const all = colors.map(rgbOf);
  const data = new Uint8ClampedArray(cells * cells * 4);
  for (let i = 0; i < data.length; i += 4) {
    data.set(all[Math.floor(random() * all.length)], i);
    data[i + 3] = random() * LIGHT_STRENGTH * 255;
  }
  return data;
}

/** Leaves of the pixels `data` only what is nearer to `light` than to `dark`, in that color, softly at the edge between them. */
export function keepLight(data, dark, light) {
  const [from, to] = [rgbOf(dark), rgbOf(light)];
  const way = to.map((v, c) => v - from[c]);
  const length = way.reduce((sum, v) => sum + v * v, 0);
  for (let i = 0; i < data.length; i += 4) {
    const t = way.reduce((sum, v, c) => sum + v * (data[i + c] - from[c]), 0) / length;
    data[i + 3] *= Math.min(1, Math.max(0, t * 2 - 1));
    data.set(to, i);
  }
  return data;
}

const lights = new WeakMap();
/** The light parts of a stamp alone, read from its pixels only once. */
function lightOf(picture, { color, light }) {
  if (!lights.has(picture)) {
    const { width, height } = picture;
    const canvas = newCanvas(width, height);
    const ctx = canvas.getContext('2d');
    ctx.drawImage(picture, 0, 0, width, height);
    const pixels = ctx.getImageData(0, 0, width, height);
    keepLight(pixels.data, color, light);
    ctx.putImageData(pixels, 0, 0);
    lights.set(picture, canvas);
  }
  return lights.get(picture);
}

const newCanvas = (width, height) => Object.assign(document.createElement('canvas'), { width, height });

/** The squares of noise by their colors. */
const tiles = new Map();
/** What was made, by what it shows, and what the drawing under way needs of it. See `drawWithNoise`. */
const made = new Map();
let needed = new Set();
function kept(id, make) {
  needed.add(id);
  if (!made.has(id)) made.set(id, make());
  return made.get(id);
}
function drop(id) {
  // An empty canvas gives its memory back at once, without waiting to be collected.
  for (const canvas of made.get(id)) canvas.width = 0;
  made.delete(id);
}

/**
 * Runs `draw`, which draws a whole image. What it needed is kept for the next one, so that only what moves is made again, and the rest is let go.
 * With `once`, for a file, nothing of it is kept, and what the screen needs stays.
 */
export function drawWithNoise(draw, { once = false } = {}) {
  const before = new Set(made.keys());
  needed = new Set();
  try {
    return draw();
  } finally {
    for (const id of [...made.keys()]) if (once ? !before.has(id) : !needed.has(id)) drop(id);
  }
}

/** Noise as large as the image, of all colors or only of `colors`. */
function sheetOf(width, height, colors) {
  const id = String(colors);
  if (!tiles.has(id)) {
    const made = newCanvas(CELLS, CELLS);
    made.getContext('2d').putImageData(new ImageData(colors ? lightNoisePixels(CELLS, colors) : noisePixels(CELLS), CELLS, CELLS), 0, 0);
    tiles.set(id, made);
  }
  const tile = tiles.get(id);
  const sheet = newCanvas(width, height);
  const ctx = sheet.getContext('2d');
  ctx.imageSmoothingEnabled = false;
  // Whole pixels, or the grains differ in size and show a grid.
  const side = CELLS * Math.max(1, Math.round(Math.min(width, height) / PER_UNIT));
  for (let y = 0; y < height; y += side) for (let x = 0; x < width; x += side) ctx.drawImage(tile, x, y, side, side);
  return sheet;
}

/** How far red and blue lie from green, in units of the short side: 3 pixels at 1500. */
const FRINGE = 0.002;
export const fringeOf = unit => Math.max(1, Math.round(unit * FRINGE));

/** `layer` moved by `dx`; what touches a side still reaches it. */
function moved(ctx, layer, dx) {
  const { width: w, height: h } = layer;
  if (dx > 0) ctx.drawImage(layer, 0, 0, 1, h, 0, 0, dx, h);
  if (dx < 0) ctx.drawImage(layer, w - 1, 0, 1, h, w + dx, 0, -dx, h);
  ctx.drawImage(layer, dx, 0);
}

/** What goes on the image: `light` is added after the image was multiplied by `left`, each color for itself. */
function fringed(layer, d) {
  const { width: w, height: h } = layer;
  const black = () => {
    const c = newCanvas(w, h);
    const ctx = c.getContext('2d');
    ctx.fillRect(0, 0, w, h);
    return ctx;
  };
  const colors = from => {
    const all = black();
    all.globalCompositeOperation = 'lighter';
    for (const [tint, dx] of [['#F00', -d], ['#0F0', 0], ['#00F', d]]) {
      const one = black();
      moved(one, from, dx);
      one.globalCompositeOperation = 'multiply';
      one.fillStyle = tint;
      one.fillRect(0, 0, w, h);
      all.drawImage(one.canvas, 0, 0);
      one.canvas.width = 0;
    }
    return all;
  };
  const light = colors(layer).canvas;
  const shape = newCanvas(w, h);
  const white = shape.getContext('2d');
  white.drawImage(layer, 0, 0);
  white.globalCompositeOperation = 'source-in';
  white.fillStyle = '#FFF';
  white.fillRect(0, 0, w, h);
  const left = colors(shape);
  left.globalCompositeOperation = 'difference';
  left.fillStyle = '#FFF';
  left.fillRect(0, 0, w, h);
  shape.width = 0;
  return [left.canvas, light];
}

/**
 * The part of the image that something needs which reaches `reach` around `x`, `y`: [left, top, width, height] in whole pixels, or null when it is out of sight.
 * It goes past the edge by the fringe, for the colors that move in from there.
 */
export function noiseBox(width, height, x, y, reach) {
  const d = fringeOf(Math.min(width, height));
  const span = (at, size) => [Math.max(-d, Math.floor(at - reach) - d), Math.min(size + d, Math.ceil(at + reach) + d)];
  const [x0, x1] = span(x, width);
  const [y0, y1] = span(y, height);
  return x1 > x0 && y1 > y0 ? [x0, y0, x1 - x0, y1 - y0] : null;
}

/**
 * Draws what `paint` draws, with noise on it and nowhere else, and with red and blue a little apart.
 * `ctx` has to be painted all over. `box` is the part of the image that it needs, and `key` names the outcome.
 * With a `picture` that has a `tone`, `paint` is given that or its light parts to draw, and those get noise of their own.
 */
export function drawNoisy(ctx, width, height, paint, key, box = [0, 0, width, height], picture = null) {
  const [left, top, w, h] = box;
  const size = `${width}x${height}`;
  const [below, light] = kept(`${size} ${key}`, () => {
    const grained = (what, colors) => {
      const canvas = newCanvas(w, h);
      const on = canvas.getContext('2d');
      on.save();
      on.translate(-left, -top);
      paint(on, what);
      on.restore();
      on.globalCompositeOperation = 'source-atop';
      on.drawImage(kept(`${size} ${colors}`, () => [sheetOf(width, height, colors)])[0], -left, -top);
      return canvas;
    };
    const layer = grained(picture);
    if (picture?.tone?.grains) {
      const over = grained(lightOf(picture, picture.tone), picture.tone.grains);
      const on = layer.getContext('2d');
      on.globalCompositeOperation = 'source-over';
      on.drawImage(over, 0, 0);
      over.width = 0;
    }
    const done = fringed(layer, fringeOf(Math.min(width, height)));
    layer.width = 0;
    return done;
  });
  ctx.save();
  ctx.globalCompositeOperation = 'multiply';
  ctx.drawImage(below, left, top);
  ctx.globalCompositeOperation = 'lighter';
  ctx.drawImage(light, left, top);
  ctx.restore();
}

/**
 * The layer that turns `before` into `after`, both the pixels of a finished image. It is there where they differ and where `solid` is painted:
 * a color fringe depends on what is below it, so it cannot be drawn on an empty layer.
 */
export function layerBetween(before, after, solid) {
  const out = new Uint8ClampedArray(after.length);
  for (let i = 0; i < after.length; i += 4) {
    if (!solid[i + 3] && before[i] === after[i] && before[i + 1] === after[i + 1] && before[i + 2] === after[i + 2]) continue;
    out[i] = after[i];
    out[i + 1] = after[i + 1];
    out[i + 2] = after[i + 2];
    out[i + 3] = 255;
  }
  return out;
}
