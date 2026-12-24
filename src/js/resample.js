// Shrinks pictures with a Lanczos filter. Browsers shrink with bilinear steps, which leaves line art jagged or soft.

const LOBES = 3;

function lanczos(x) {
  if (x === 0) return 1;
  if (Math.abs(x) >= LOBES) return 0;
  const p = Math.PI * x;
  return (LOBES * Math.sin(p) * Math.sin(p / LOBES)) / (p * p);
}

/** For each output pixel: the first source pixel it reads and the weights, which add up to 1. `from` may be a fraction. */
function weights(from, to) {
  const ratio = from / to;
  const width = Math.max(1, ratio);
  const taps = Math.ceil(LOBES * width) * 2 + 1;
  const start = new Int32Array(to);
  const values = new Float32Array(to * taps);
  for (let i = 0; i < to; i++) {
    const center = (i + 0.5) * ratio - 0.5;
    const first = Math.ceil(center - LOBES * width);
    start[i] = first;
    let sum = 0;
    for (let t = 0; t < taps; t++) {
      const w = lanczos((first + t - center) / width);
      values[i * taps + t] = w;
      sum += w;
    }
    for (let t = 0; t < taps; t++) values[i * taps + t] /= sum;
  }
  return { start, values, taps };
}

const clampIndex = (i, n) => (i < 0 ? 0 : i >= n ? n - 1 : i);

/** Copies row `y` into `row` with the color multiplied by the alpha. Doing it row by row spares a full-size copy of a large picture. */
function readRow({ data, width, raw }, y, row) {
  const at = y * width * 4;
  if (!raw) { row.set(data.subarray(at, at + width * 4)); return; }
  for (let i = 0; i < width * 4; i += 4) {
    const alpha = data[at + i + 3];
    const a = alpha / 255;
    row[i] = data[at + i] * a;
    row[i + 1] = data[at + i + 1] * a;
    row[i + 2] = data[at + i + 2] * a;
    row[i + 3] = alpha;
  }
}

/**
 * Half the size, each pixel the average of four. An odd last row or column is paired with itself;
 * `spanX` and `spanY` keep the true size, so that this moves nothing.
 */
function halve(from) {
  const { width, height } = from;
  const w = Math.ceil(width / 2);
  const h = Math.ceil(height / 2);
  const out = new Float32Array(w * h * 4);
  const upper = new Float32Array(width * 4);
  const lower = new Float32Array(width * 4);
  for (let y = 0; y < h; y++) {
    readRow(from, y * 2, upper);
    readRow(from, Math.min(height - 1, y * 2 + 1), lower);
    for (let x = 0; x < w; x++) {
      const a = x * 8;
      const b = Math.min(width - 1, x * 2 + 1) * 4;
      const o = (y * w + x) * 4;
      for (let c = 0; c < 4; c++) out[o + c] = (upper[a + c] + upper[b + c] + lower[a + c] + lower[b + c]) / 4;
    }
  }
  return { data: out, width: w, height: h, spanX: from.spanX / 2, spanY: from.spanY / 2, raw: false };
}

/**
 * Shrinks `source` ({ data, width, height }, RGBA bytes like ImageData) to `width` x `height`.
 * Very large pictures are halved first, down to no less than twice the wanted size, which the filter then finishes.
 */
export function shrinkPixels(source, width, height) {
  // ImageData has its values as getters, which a spread would leave out.
  const { data, width: spanX, height: spanY } = source;
  let from = { data, width: spanX, height: spanY, spanX, spanY, raw: true };
  while (from.width >= width * 4 && from.height >= height * 4) from = halve(from);

  const across = weights(from.spanX, width);
  const rows = new Map();
  const row = new Float32Array(from.width * 4);
  const shrinkRow = y => {
    const middle = new Float32Array(width * 4);
    readRow(from, y, row);
    for (let x = 0; x < width; x++) {
      let r = 0, g = 0, b = 0, a = 0;
      for (let t = 0, k = x * across.taps; t < across.taps; t++, k++) {
        const w = across.values[k];
        if (w === 0) continue;
        const s = clampIndex(across.start[x] + t, from.width) * 4;
        r += row[s] * w; g += row[s + 1] * w; b += row[s + 2] * w; a += row[s + 3] * w;
      }
      const o = x * 4;
      middle[o] = r; middle[o + 1] = g; middle[o + 2] = b; middle[o + 3] = a;
    }
    return middle;
  };

  const down = weights(from.spanY, height);
  const out = new Uint8ClampedArray(width * height * 4);
  const line = new Float32Array(width * 4);
  for (let y = 0; y < height; y++) {
    line.fill(0);
    // Keep only rows the next output row can reuse, plus the current row for clamped edge taps.
    const nextFirst = y + 1 < height ? clampIndex(down.start[y + 1], from.height) : from.height;
    let previousIndex = -1;
    let previousRow;
    for (let t = 0, k = y * down.taps; t < down.taps; t++, k++) {
      const w = down.values[k];
      if (w === 0) continue;
      const s = clampIndex(down.start[y] + t, from.height);
      const middle = s === previousIndex ? previousRow : rows.get(s) ?? shrinkRow(s);
      if (s >= nextFirst) rows.set(s, middle); else rows.delete(s);
      previousIndex = s;
      previousRow = middle;
      for (let i = 0; i < line.length; i++) line[i] += middle[i] * w;
    }
    for (const s of rows.keys()) if (s < nextFirst) rows.delete(s);
    const o = y * width * 4;
    for (let i = 0; i < line.length; i += 4) {
      const a = Math.min(255, Math.max(0, line[i + 3]));
      const k = a > 0 ? 255 / a : 0;
      out[o + i] = line[i] * k;
      out[o + i + 1] = line[i + 1] * k;
      out[o + i + 2] = line[i + 2] * k;
      out[o + i + 3] = a;
    }
  }
  return { data: out, width, height };
}
