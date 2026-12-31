// The heavy work on pictures, away from the page so the page does not stop: shrinking, and finding the line around a figure.
import { outlineLoops } from './outline.js?v=bdb72029';
import { shrinkPixels } from './resample.js?v=bdb72029';

function shrink(bitmap, w, h) {
  const c = new OffscreenCanvas(bitmap.width, bitmap.height);
  const ctx = c.getContext('2d', { willReadFrequently: true });
  ctx.drawImage(bitmap, 0, 0);
  const small = shrinkPixels(ctx.getImageData(0, 0, c.width, c.height), w, h);
  return [{ data: small.data }, [small.data.buffer]];
}

self.onmessage = ({ data: { id, kind, bitmap, w, h } }) => {
  try {
    const [reply, transfer] = kind === 'shrink' ? shrink(bitmap, w, h)
      : kind === 'outline' ? [{ loops: outlineLoops(bitmap) }, []]
      : (() => { throw new Error(`知らない仕事: ${kind}`); })();
    self.postMessage({ id, ...reply }, transfer);
  } catch (e) {
    self.postMessage({ id, error: String(e?.message ?? e) });
  } finally {
    bitmap.close();
  }
};
