// The loose line at a distance around a cut-out figure, like the edge of an acrylic charm.

const FAR = 1e12;

/** Squared distance transform of one line (Felzenszwalb and Huttenlocher). */
function transformLine(f, n, out, v, z) {
  let k = 0;
  v[0] = 0;
  z[0] = -Infinity;
  z[1] = Infinity;
  for (let q = 1; q < n; q++) {
    let s;
    do {
      const p = v[k];
      s = (f[q] + q * q - f[p] - p * p) / (2 * (q - p));
    } while (s <= z[k] && --k >= 0);
    k++;
    v[k] = q;
    z[k] = s;
    z[k + 1] = Infinity;
  }
  k = 0;
  for (let q = 0; q < n; q++) {
    while (z[k + 1] < q) k++;
    out[q] = (q - v[k]) ** 2 + f[v[k]];
  }
}

/** Distance in cells from each cell to the nearest one where `isOn` holds. */
export function distanceTo(isOn, w, h) {
  const n = Math.max(w, h);
  const d = new Float64Array(w * h);
  for (let i = 0; i < d.length; i++) d[i] = isOn(i) ? 0 : FAR;
  const f = new Float64Array(n);
  const out = new Float64Array(n);
  const v = new Int32Array(n);
  const z = new Float64Array(n + 1);
  for (let x = 0; x < w; x++) {
    for (let y = 0; y < h; y++) f[y] = d[y * w + x];
    transformLine(f, h, out, v, z);
    for (let y = 0; y < h; y++) d[y * w + x] = out[y];
  }
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) f[x] = d[y * w + x];
    transformLine(f, w, out, v, z);
    for (let x = 0; x < w; x++) d[y * w + x] = Math.sqrt(out[x]);
  }
  return d;
}

/** Averages each cell with its neighbours up to `r` away, across and then down. */
function blur(field, w, h, r) {
  const pass = (src, count, length, step, stride) => {
    const dst = new Float64Array(src.length);
    for (let line = 0; line < count; line++) {
      const at = i => src[line * stride + Math.min(length - 1, Math.max(0, i)) * step];
      let sum = 0;
      for (let i = -r; i <= r; i++) sum += at(i);
      for (let i = 0; i < length; i++) {
        dst[line * stride + i * step] = sum / (2 * r + 1);
        sum += at(i + r + 1) - at(i - r);
      }
    }
    return dst;
  };
  return pass(pass(field, h, w, 1, w), w, h, w, 1);
}

// Sides of a cell: top, right, bottom, left. Each step runs with the inside on the same hand, so outer loops have a positive area.
const [T, R, B, L] = [0, 1, 2, 3];
const STEPS = [
  [], [[L, B]], [[B, R]], [[L, R]], [[R, T]], [[L, B], [R, T]], [[B, T]], [[L, T]],
  [[T, L]], [[T, B]], [[T, L], [B, R]], [[T, R]], [[R, L]], [[R, B]], [[B, L]], [],
];

/** The outer borders of the area where `field` is above 0, as closed lists of points; holes are left out. */
export function outerLoops(field, w, h) {
  const next = new Map();
  const points = new Map();
  const cross = (a, b) => a / (a - b);
  for (let y = 0; y < h - 1; y++) {
    for (let x = 0; x < w - 1; x++) {
      const i = y * w + x;
      const [tl, tr, br, bl] = [field[i], field[i + 1], field[i + w + 1], field[i + w]];
      const code = (tl > 0 ? 8 : 0) | (tr > 0 ? 4 : 0) | (br > 0 ? 2 : 0) | (bl > 0 ? 1 : 0);
      for (const step of STEPS[code]) {
        const [from, to] = step.map(side => {
          const key = [i * 2, (i + 1) * 2 + 1, (i + w) * 2, i * 2 + 1][side];
          if (!points.has(key)) {
            points.set(key, [
              () => [x + cross(tl, tr), y], () => [x + 1, y + cross(tr, br)],
              () => [x + cross(bl, br), y + 1], () => [x, y + cross(tl, bl)],
            ][side]());
          }
          return key;
        });
        next.set(from, to);
      }
    }
  }
  const loops = [];
  while (next.size) {
    const loop = [];
    let key = next.keys().next().value;
    while (next.has(key)) {
      loop.push(points.get(key));
      const to = next.get(key);
      next.delete(key);
      key = to;
    }
    const area = loop.reduce((sum, [x, y], i) => {
      const [nx, ny] = loop[(i + 1) % loop.length];
      return sum + x * ny - nx * y;
    }, 0) / 2;
    if (area > 1) loops.push(loop);
  }
  return loops;
}

/**
 * The cells where `isOn` holds, as 1 in a list of 0 and 1, without the groups smaller than `least` cells:
 * a forgotten dot would get a ring of its own. The largest group always stays.
 */
export function dropSpecks(isOn, w, h, least) {
  const cells = Uint8Array.from({ length: w * h }, (_, i) => (isOn(i) ? 1 : 0));
  const seen = new Uint8Array(w * h);
  const groups = [];
  for (let first = 0; first < cells.length; first++) {
    if (!cells[first] || seen[first]) continue;
    seen[first] = 1;
    const group = [first];
    for (let n = 0; n < group.length; n++) {
      const x = group[n] % w;
      const y = (group[n] - x) / w;
      for (let ny = Math.max(0, y - 1); ny <= Math.min(h - 1, y + 1); ny++) {
        for (let nx = Math.max(0, x - 1); nx <= Math.min(w - 1, x + 1); nx++) {
          const i = ny * w + nx;
          if (cells[i] && !seen[i]) { seen[i] = 1; group.push(i); }
        }
      }
    }
    groups.push(group);
  }
  const largest = groups.reduce((most, g) => Math.max(most, g.length), 0);
  for (const g of groups) if (g.length < Math.min(least, largest)) for (const i of g) cells[i] = 0;
  return cells;
}

/**
 * The loops that run `gap` cells outside the cells where `isOn` holds, with corners where two sides meet inwards.
 * Notches narrower than twice `ease` are filled first; they would only make the line shake.
 * Leave `gap + ease` free cells around the figure.
 */
export function cutLine(isOn, w, h, gap, ease) {
  const near = distanceTo(isOn, w, h);
  const outside = distanceTo(i => near[i] > ease, w, h);
  const away = distanceTo(i => outside[i] > ease, w, h);
  return outerLoops(blur(away.map(v => gap - v), w, h, 2), w, h);
}
