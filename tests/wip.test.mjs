// node --test tests/wip.test.mjs
import { WIP_FONTS } from '../src/js/wip-parts.js';
import { NOISE_STRENGTH, fringeOf, keepLight, layerBetween, lightNoisePixels, noiseBox, noisePixels } from '../src/js/wip-noise.js';
import { LARGE_IN_LIST, SMALL_IN_LIST, WIP_STAMPS, WIP_TASTES, retoned, stampFiles, stampSrc, tonedTaste, stampTone } from '../src/js/wip-tastes.js';
import { describe, test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  WIP_SHAPES, WIP_ZOOM_MAX, clampWipView, drawWip, snapPictureAngle, wipPicturePixels, wipPictureSize, wipSliderFromZoom, wipWindow, wipZoomFromSlider, wipZoomMin, zoomWipView,
} from '../src/js/wip.js';

const [square] = WIP_SHAPES;
const near = (a, b) => assert.ok(Math.abs(a - b) < 1e-9, `${a} != ${b}`);
const images = [{ width: 1000, height: 3000 }, { width: 3000, height: 1000 }, { width: 50, height: 50 }];

describe('WIP image placement', () => {
  for (const shape of WIP_SHAPES) {
    test(`${shape.id}: the smallest size just fills the window`, () => {
      const win = wipWindow(shape);
      for (const image of images) {
        const { w, h } = wipPictureSize(image, shape, 1);
        near(w / h, image.width / image.height);
        assert.ok(w >= win.w - 1e-9 && h >= win.h - 1e-9);
        assert.ok(Math.abs(w - win.w) < 1e-9 || Math.abs(h - win.h) < 1e-9);
      }
    });

    test(`${shape.id}: no gap can open inside the window`, () => {
      const win = wipWindow(shape);
      for (const image of images) {
        for (const view of [{ zoom: 0.1, x: 9, y: 9 }, { zoom: 2, x: -9, y: 9 }, { zoom: 99, x: 9, y: -9 }]) {
          const v = clampWipView(image, shape, view);
          const { w, h } = wipPictureSize(image, shape, v.zoom);
          assert.ok(v.zoom >= 1 && v.zoom <= WIP_ZOOM_MAX);
          assert.ok(Math.abs(v.x) <= (w - win.w) / 2 + 1e-9);
          assert.ok(Math.abs(v.y) <= (h - win.h) / 2 + 1e-9);
        }
      }
    });

    test(`${shape.id}: the files have the proportions of the shape`, () => {
      for (const [w, h] of [shape.png, shape.jpeg]) near(w / h, shape.w / shape.h);
    });
  }

  test('zooming keeps the spot under the pointer', () => {
    const image = { width: 1000, height: 1000 };
    const before = { zoom: 2, x: 0.1, y: -0.05 };
    const after = zoomWipView(image, WIP_SHAPES[0], before, 3, 0.2, 0.1);
    near((0.2 - before.x) / before.zoom, (0.2 - after.x) / after.zoom);
    near((0.1 - before.y) / before.zoom, (0.1 - after.y) / after.zoom);
  });

  test('the slider and the zoom turn back into each other', () => {
    near(wipZoomFromSlider(0), 1);
    near(wipZoomFromSlider(100), WIP_ZOOM_MAX);
    near(wipSliderFromZoom(wipZoomFromSlider(37)), 37);
  });
});

test('a picture with see-through surroundings may be smaller than the window', () => {
  const figure = { width: 1000, height: 2000, loose: true };
  const min = wipZoomMin(figure, square);
  assert.ok(min < 0.5);
  assert.equal(clampWipView(figure, square, { zoom: 0.01, x: 0, y: 0 }).zoom, min);
  assert.equal(wipZoomMin({ width: 1000, height: 2000 }, square), 1);
  assert.ok(Math.abs(wipZoomFromSlider(0, min) - min) < 1e-9);
  assert.ok(Math.abs(wipZoomFromSlider(wipSliderFromZoom(1, min), min) - 1) < 1e-9);
});

describe('a turned picture', () => {
  // Whether every corner of the window lies on the picture.
  const covers = (image, shape, v) => {
    const win = wipWindow(shape);
    const { w, h } = wipPictureSize(image, shape, v.zoom);
    const a = -v.angle * Math.PI / 180;
    return [[-1, -1], [1, -1], [1, 1], [-1, 1]].every(([sx, sy]) => {
      const dx = sx * win.w / 2 - v.x;
      const dy = sy * win.h / 2 - v.y;
      const x = dx * Math.cos(a) - dy * Math.sin(a);
      const y = dx * Math.sin(a) + dy * Math.cos(a);
      return Math.abs(x) <= w / 2 + 1e-9 && Math.abs(y) <= h / 2 + 1e-9;
    });
  };
  for (const shape of WIP_SHAPES) {
    test(`${shape.id}: still covers the window, wherever it is pushed`, () => {
      for (const image of images) {
        for (const angle of [5, -12, 30, 45, 90, 170]) {
          for (const view of [{ zoom: 0.1, x: 9, y: 9 }, { zoom: 2, x: -9, y: 0.3 }, { zoom: 1.3, x: 0, y: 0 }]) {
            const v = clampWipView(image, shape, { ...view, angle });
            assert.equal(v.angle, angle);
            assert.ok(covers(image, shape, v), `${image.width}x${image.height} ${angle}° ${JSON.stringify(v)}`);
          }
        }
      }
    });
  }
  test('needs a larger zoom than a straight one', () => {
    assert.ok(wipZoomMin(images[0], square, undefined, 10) > 1);
    assert.equal(wipZoomMin(images[0], square, undefined, 0), 1);
  });
  test('zooming keeps the angle', () => {
    assert.equal(zoomWipView(images[2], square, { zoom: 2, x: 0, y: 0, angle: 20 }, 3).angle, 20);
  });
  test('snaps to straight near it', () => {
    assert.equal(snapPictureAngle(2.5), 0);
    assert.equal(snapPictureAngle(-3), 0);
    assert.equal(snapPictureAngle(8), 8);
    assert.equal(snapPictureAngle(359), 0);
    assert.equal(snapPictureAngle(88), 90);
    assert.equal(snapPictureAngle(-92), -90);
    assert.equal(snapPictureAngle(178), 180);
    assert.equal(snapPictureAngle(-179), 180);
    assert.equal(snapPictureAngle(80), 80);
  });
});

describe('drawing a very long picture', () => {
  const draw = (picture, angle = 0) => {
    const calls = [];
    const ctx = new Proxy({ drawImage: (...args) => calls.push(args.slice(1)) }, { get: (o, k) => o[k] ?? (() => {}), set: () => true });
    const view = clampWipView(picture, square, { zoom: 1, x: 0, y: 0, angle });
    const size = wipPicturePixels(1500, 1500, picture, square, view);
    drawWip(ctx, 1500, 1500, picture, size, view, { color: '#fff' });
    assert.equal(calls.length, 1);
    return { size, args: calls[0] };
  };

  test('only the part in sight is drawn, at the same scale', () => {
    for (const picture of [{ width: 4000, height: 40 }, { width: 40, height: 4000 }, { width: 4000, height: 1 }]) {
      const { size, args: [sx, sy, sw, sh, x, y, w, h] } = draw(picture);
      assert.ok(sx >= 0 && sy >= 0 && sx + sw <= picture.width && sy + sh <= picture.height);
      near(w / sw, size.w / picture.width);
      near(h / sh, size.h / picture.height);
      assert.ok(x <= 90 && y <= 90 && x + w >= 1410 && y + h >= 1410);
      assert.ok(sw * sh < picture.width * picture.height / 10 || picture.height === 1);
    }
  });

  test('a turned one still covers the window', () => {
    const { args } = draw({ width: 4000, height: 40 }, 45);
    assert.equal(args.length, 8);
    assert.ok(args[2] < 400);
  });

  test('an ordinary one is drawn whole', () => {
    assert.equal(draw({ width: 4000, height: 3000 }).args.length, 4);
    assert.equal(draw({ width: 4000, height: 3000 }, 30).args.length, 4);
  });
});

test('the frame lies over the whole image, on top of the picture', () => {
  const calls = [];
  const ctx = new Proxy({ drawImage: (...args) => calls.push(args) }, { get: (o, k) => o[k] ?? (() => {}), set: () => true });
  const picture = { width: 1000, height: 1000 };
  const view = { zoom: 1, x: 0, y: 0 };
  drawWip(ctx, 1080, 1920, picture, wipPicturePixels(1080, 1920, picture, WIP_SHAPES[1], view), view, { color: '#fff', frame: 'frame' });
  assert.equal(calls.length, 2);
  assert.equal(calls[0][0], picture);
  assert.deepEqual(calls[1], ['frame', 0, 0, 1080, 1920]);
});

test('every taste has a frame for each shape, and no stamp id is used twice', () => {
  for (const { id, frames } of WIP_TASTES) assert.deepEqual(Object.keys(frames).sort(), WIP_SHAPES.map(s => s.id).sort(), id);
  for (const ids of [WIP_TASTES, WIP_STAMPS].map(list => list.map(({ id }) => id))) assert.equal(new Set(ids).size, ids.length);
});

test('the drawn pictures are there, and a drawn frame has the size of its shape', () => {
  const file = src => readFileSync(new URL(`../src/${src}`, import.meta.url));
  const size = png => [png.readUInt32BE(16), png.readUInt32BE(20)];
  for (const { src } of WIP_STAMPS) if (!src.startsWith('data:')) assert.ok(size(file(src)).every(n => n > 0), src);
  const sizes = { square: [1500, 1500], tall: [1080, 1920], wide: [1920, 1080] };
  for (const { frames } of WIP_TASTES) for (const [shape, src] of Object.entries(frames)) {
    if (!src.startsWith('data:')) assert.deepEqual(size(file(src)), sizes[shape], src);
  }
});

test('no name of a color is left in a layout, and a text on something dark is marked', () => {
  for (const taste of WIP_TASTES) for (const { id } of taste.tones ?? [{}]) {
    for (const p of tonedTaste(taste, id).layout) if (p.color) assert.match(p.color, /^#[0-9A-F]{6}$/i, taste.id);
  }
  const simple = tonedTaste(WIP_TASTES.find(t => t.id === 'simple'));
  for (const p of simple.layout.filter(p => p.what)) assert.deepEqual([p.color, p.light], [simple.tone.light, true]);
});

test('the noise is the same each time, faint, and of all colors', () => {
  const data = noisePixels(64);
  assert.deepEqual(data, noisePixels(64));
  const mean = c => data.filter((_, i) => i % 4 === c).reduce((sum, v) => sum + v, 0) / (64 * 64);
  const means = [0, 1, 2].map(mean);
  assert.ok(Math.max(...means) - Math.min(...means) < 8, `${means}`);
  assert.ok(data.every((v, i) => i % 4 !== 3 || v <= NOISE_STRENGTH * 255));
});

test('a light color gets grains of its own colors only, and nothing of the dark one', () => {
  const data = lightNoisePixels(16, ['#FFF7A0', '#A0FFF6']);
  assert.deepEqual(data, lightNoisePixels(16, ['#FFF7A0', '#A0FFF6']));
  const seen = new Set();
  for (let i = 0; i < data.length; i += 4) seen.add(data.slice(i, i + 3).join());
  assert.deepEqual([...seen].sort(), ['160,255,246', '255,247,160']);
  const kept = keepLight(Uint8ClampedArray.of(155, 0, 255, 255, 180, 255, 172, 255, 180, 255, 172, 100, 0, 0, 0, 0), '#9B00FF', '#B4FFAC');
  assert.deepEqual([3, 7, 11, 15].map(i => kept[i]), [0, 255, 100, 0]);
});

test('every noisy taste names the grains of each tone, and each stamp finds its tone', () => {
  for (const { tones } of WIP_TASTES.filter(t => t.noisy)) for (const { grains } of tones) assert.ok(grains.every(c => /^#[0-9A-F]{6}$/.test(c)));
  for (const s of WIP_STAMPS.filter(s => s.noisy)) assert.deepEqual([s.src, s.black, s.pink].map(f => stampTone(s, f).id), ['violet', 'black', 'pink']);
});

test('noise is made only for what is in sight, whatever the size of a stamp', () => {
  assert.deepEqual(noiseBox(1500, 1500, 750, 750, 10), [737, 737, 26, 26]);
  assert.deepEqual(noiseBox(1500, 1500, 0, 0, 10), [-3, -3, 16, 16]);
  assert.deepEqual(noiseBox(1500, 1500, 750, 750, 20000), [-3, -3, 1506, 1506]);
  assert.equal(noiseBox(1500, 1500, -100, 750, 10), null);
});

test('a layer with fringes is there where the image changed and where its shape is', () => {
  const before = [10, 20, 30, 255, 10, 20, 30, 255, 10, 20, 30, 255];
  const after = [10, 20, 30, 255, 10, 20, 30, 255, 90, 20, 30, 255];
  const solid = [0, 0, 0, 0, 5, 5, 5, 255, 0, 0, 0, 0];
  assert.deepEqual([...layerBetween(before, after, solid)], [0, 0, 0, 0, 10, 20, 30, 255, 90, 20, 30, 255]);
  assert.deepEqual([fringeOf(1500), fringeOf(720), fringeOf(100)], [3, 1, 1]);
});

test('a picture reaches as far as the frame of its taste leaves it in sight', () => {
  const [square] = WIP_SHAPES;
  const picture = { width: 100, height: 100 };
  const thin = { ...picture, border: 0.031 };
  assert.ok(Math.abs(wipPictureSize(picture, square, 1).w - 0.88) < 1e-9);
  assert.ok(Math.abs(wipPictureSize(thin, square, 1).w - 0.938) < 1e-9);
  // Moved to the edge in the wider frame, then shown in the thinner one.
  const moved = clampWipView(picture, square, { zoom: 1.5, x: 1, y: -1 });
  const view = clampWipView(thin, square, moved);
  const { w } = wipPictureSize(thin, square, view.zoom);
  assert.ok(view.x - w / 2 <= -0.469 + 1e-9 && view.y + w / 2 >= 0.469 - 1e-9);
});

test('a layout names stamps of its own taste, and has one account name and one day', () => {
  for (const { id, layout, stamps } of WIP_TASTES) {
    for (const p of layout) if (p.stamp) assert.ok(stamps.some(s => s.id === p.stamp), `${id}: ${p.stamp}`);
    for (const p of layout) assert.ok(p.stamp || WIP_FONTS.some(f => f.name === p.font), `${id}: ${p.font}`);
    for (const what of ['account', 'day']) assert.equal(layout.filter(p => p.what === what).length, 1, `${id}: ${what}`);
  }
});

test('a tone changes the frame, the stamps and the ink, and leaves a color chosen by hand', () => {
  const cute = WIP_TASTES.find(t => t.id === 'cute');
  const [lavender, black] = ['lavender', 'black'].map(id => tonedTaste(cute, id));
  assert.notEqual(lavender.frames.square, black.frames.square);
  assert.deepEqual(Object.keys(black.frames).sort(), WIP_SHAPES.map(s => s.id).sort());
  assert.ok(black.layout.every(p => p.color !== 'ink') && black.layout.some(p => p.color === black.tone.ink));
  assert.equal(tonedTaste(cute, 'unknown').tone, cute.tones[0]);
  assert.equal(retoned({ color: lavender.tone.ink }, black.tone.ink).color, black.tone.ink);
  assert.equal(retoned({ color: '#123456', ownColor: true }, black.tone.ink).color, '#123456');
  const stamp = { stamp: 'cute-bow' };
  assert.equal(retoned(stamp, black.tone.ink), stamp);
  for (const s of WIP_STAMPS.filter(s => s.taste === 'cute')) assert.equal(stampSrc(s), stampSrc(s, cute.tones[0].id));
  for (const taste of WIP_TASTES) for (const { id } of taste.tones ?? []) {
    const files = [...taste.stamps.map(s => stampSrc(s, id)), ...Object.values(tonedTaste(taste, id).frames)];
    for (const s of taste.stamps) assert.ok(stampFiles(s).includes(stampSrc(s, id)));
    for (const file of files) assert.ok(readFileSync(new URL(`../src/${file}`, import.meta.url)).length > 0);
  }
});

test('every stamp drawn small or large in the list is there, and is only one of them', () => {
  const known = new Set(WIP_STAMPS.map(s => s.id));
  for (const id of [...SMALL_IN_LIST, ...LARGE_IN_LIST]) assert.ok(known.has(id), id);
  for (const id of LARGE_IN_LIST) assert.ok(!SMALL_IN_LIST.has(id), id);
});

test('every font offered for the texts is in the window and has its license listed', () => {
  const read = file => readFileSync(new URL(`../${file}`, import.meta.url), 'utf8');
  const [styles, licenses] = [read('src/wip.html') + read('src/styles.css'), read('THIRD_PARTY_LICENSES.md')];
  for (const { name, label = name } of WIP_FONTS) {
    assert.match(styles, new RegExp(`font-family: ["']${name}["']`), name);
    assert.ok(licenses.includes(`\n### ${label}\n`), label);
  }
});
