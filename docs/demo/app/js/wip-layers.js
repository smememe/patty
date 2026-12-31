// The finished WIP image taken apart into layers, for a file that can be changed later.

import { WIP_BORDER, drawWip, drawWipFrame, drawWipPicture } from './wip.js?v=bdb72029';
import { layerBetween } from './wip-noise.js?v=bdb72029';
import { drawWipParts } from './wip-parts.js?v=bdb72029';
import { tr } from './i18n.js?v=bdb72029';

/** The part of `ctx` that is not empty, or null. */
function trimmed(ctx, name) {
  const { width, height } = ctx.canvas;
  const { data } = ctx.getImageData(0, 0, width, height);
  let [x0, y0, x1, y1] = [width, height, -1, -1];
  for (let y = 0, p = 3; y < height; y++) {
    for (let x = 0; x < width; x++, p += 4) {
      if (!data[p]) continue;
      if (x < x0) x0 = x;
      if (x > x1) x1 = x;
      if (y < y0) y0 = y;
      y1 = y;
    }
  }
  if (x1 < 0) return null;
  const [w, h] = [x1 - x0 + 1, y1 - y0 + 1];
  return { name, left: x0, top: y0, width: w, height: h, data: ctx.getImageData(x0, y0, w, h).data };
}

/**
 * From the lowest: the paper, the line around the figure, the picture, the frame with a hole, and each part.
 * The picture goes on under the frame, up to the edge of the image.
 * Takes what `drawWip` takes; `parts` come with the `name` of their layer.
 */
export function wipLayers(makeCanvas, width, height, picture, size, view, look, parts, shapeId, stamps) {
  const { color, empty = '#FFFFFF', border = WIP_BORDER, behind, frame = null } = look;
  const unit = Math.min(width, height);
  const b = Math.round(unit * border);
  const hole = [b, b, width - b * 2, height - b * 2];
  // The same kind of canvas as the PNG: another kind smooths the stamps differently.
  const draw = (name, paint) => {
    const ctx = makeCanvas(width, height).getContext('2d');
    paint(ctx);
    const layer = trimmed(ctx, name);
    // Gives its memory back at once: there is one as large as the image for each layer.
    ctx.canvas.width = 0;
    return layer;
  };
  // What has color fringes is taken from the finished image: with and without it.
  let flat = null;
  const drawn = (name, noisy, paint) => {
    if (!flat) {
      flat = makeCanvas(width, height).getContext('2d'); // the same kind as in `draw`
      drawWip(flat, width, height, picture, size, view, { ...look, frame: null });
    }
    if (!noisy) {
      paint(flat);
      return draw(name, paint);
    }
    const before = flat.getImageData(0, 0, width, height).data;
    paint(flat);
    const after = flat.getImageData(0, 0, width, height);
    return draw(name, ctx => {
      paint(ctx, { plain: true });
      after.data.set(layerBetween(before, after.data, ctx.getImageData(0, 0, width, height).data));
      ctx.putImageData(after, 0, 0);
    });
  };
  const part = what => ctx => drawWipPicture(ctx, width, height, picture, size, view, { ...look, ...what });
  const layers = [
    draw(tr('白地'), ctx => { ctx.fillStyle = empty; ctx.fillRect(...hole); }),
    behind ? draw(tr('フチ'), part({ only: 'behind' })) : null,
    draw(tr('画像'), part({ only: 'picture' })),
    b === 0 ? null : drawn(tr('フレーム'), frame?.noisy, (ctx, how) => {
      ctx.save();
      ctx.beginPath();
      ctx.rect(0, 0, width, height);
      ctx.rect(...hole);
      ctx.clip('evenodd');
      ctx.fillStyle = color;
      ctx.fillRect(0, 0, width, height);
      ctx.restore();
      if (frame) drawWipFrame(ctx, width, height, frame, how);
    }),
    ...parts.map(p => drawn(p.name, p.stamp && stamps.get(p.stamp)?.noisy, (ctx, how) => drawWipParts(ctx, width, height, [p], shapeId, stamps, how))),
  ].filter(Boolean);
  if (flat) flat.canvas.width = 0;
  return layers;
}
