// node --test tests/cheatsheet.test.mjs
import { describe, test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  DEFAULT_PAPER_SIZE,
  DEVICE_PNG_LONG_EDGE_PX,
  PAPER_SIZES,
  pickedDevices,
  SCREEN_BODY_COLOR,
  buildCheatsheetDeviceSvg,
  buildCheatsheetPageSvg,
  buildCheatsheetPages,
  buildExportFilenames,
  buildPageRule,
  deviceBodyBounds,
  deviceExportPixels,
  paperDimensions,
  paperPixels,
  printDisplayEntry,
  cheatsheetTheme,
  resolveCheatsheetBodyColor,
  resolveOrientation,
  sanitizeFilePart,
} from '../src/js/cheatsheet.js';
import { actionText } from '../src/js/actions-ui.js';
import { textWidth } from '../src/js/render.js';

const fm1Layout = JSON.parse(readFileSync(new URL('../src/layouts/fm1.json', import.meta.url), 'utf8'));
const smcLayout = JSON.parse(readFileSync(new URL('../src/layouts/smc-pad-pocket.json', import.meta.url), 'utf8'));

class FakeElement {
  constructor(ns, tag) {
    this.ns = ns;
    this.tag = tag;
    this.attrs = new Map();
    this.children = [];
    this.textContent = '';
    this.innerHTML = '';
    this.dataset = {};
    this.style = {
      setProperty(k, v) { this[k] = String(v); },
      getPropertyValue(k) { return this[k] ?? ''; },
    };
    this.classList = {
      add: (...names) => {
        const cur = new Set((this.attrs.get('class') ?? '').split(/\s+/).filter(Boolean));
        for (const n of names) {
          if (n) cur.add(n);
        }
        this.attrs.set('class', [...cur].join(' '));
      },
    };
  }
  get className() { return this.attrs.get('class') ?? ''; }
  set className(v) { this.attrs.set('class', String(v)); }
  setAttribute(k, v) { this.attrs.set(k, String(v)); }
  getAttribute(k) { return this.attrs.has(k) ? this.attrs.get(k) : null; }
  append(...nodes) { this.children.push(...nodes); }
  prepend(...nodes) { this.children.unshift(...nodes); }
}

const fakeDocument = {
  createElement(tag) { return new FakeElement(null, tag); },
  createElementNS(ns, tag) { return new FakeElement(ns, tag); },
};

function walk(root, pred, out = []) {
  if (pred(root)) out.push(root);
  for (const ch of root.children ?? []) walk(ch, pred, out);
  return out;
}

function hasClass(el, name) {
  return (el.getAttribute('class') ?? '').split(/\s+/).includes(name);
}

describe('cheatsheet printing', () => {
  const prevDoc = globalThis.document;
  before(() => { globalThis.document = fakeDocument; });
  after(() => { globalThis.document = prevDoc; });

  test('paper sizes default to B5, resolve orientation, and compute 300dpi pixels', () => {
    assert.equal(DEFAULT_PAPER_SIZE, 'b5');
    assert.deepEqual(PAPER_SIZES.map(p => p.id), ['a4', 'b5', 'a5', 'postcard']);

    assert.equal(resolveOrientation([fm1Layout]), 'landscape');
    assert.equal(resolveOrientation([smcLayout]), 'portrait');
    assert.equal(resolveOrientation([fm1Layout, smcLayout]), 'landscape');

    assert.deepEqual(
      paperDimensions('postcard', 'landscape'),
      { paper: PAPER_SIZES.find(p => p.id === 'postcard'), orientation: 'landscape', widthMm: 148, heightMm: 100 },
    );
    assert.deepEqual(
      paperDimensions('b5', 'portrait'),
      { paper: PAPER_SIZES.find(p => p.id === 'b5'), orientation: 'portrait', widthMm: 182, heightMm: 257 },
    );
    assert.equal(
      buildPageRule('b5', 'landscape'),
      '@page { size: 257mm 182mm; margin: 0mm; }',
    );

    const b5Px = paperPixels('b5', 'landscape');
    assert.equal(b5Px.widthPx, 3035);
    assert.equal(b5Px.heightPx, 2150);
  });

  test('buildExportFilenames formats single/duplicate devices and sanitizes forbidden characters', () => {
    assert.equal(sanitizeFilePart('A/B:C*D?"E<F>G|H'), 'A_B_C_D__E_F_G_H');
    assert.equal(sanitizeFilePart('CON'), '_CON');

    const single = buildExportFilenames('CLIP STUDIO PAINT', [
      { device: { id: 'fm1', name: 'FM-1', layout: 'fm1' }, layout: fm1Layout },
    ]);
    assert.deepEqual(single, ['CLIP STUDIO PAINT_FM-1.png']);

    const dup = buildExportFilenames('App:Test', [
      { device: { id: 'fm1', name: 'FM-1', layout: 'fm1' }, layout: fm1Layout },
      { device: { id: 'smc-1', name: 'SMC-PAD Pocket', layout: 'smc-pad-pocket' }, layout: smcLayout },
      { device: { id: 'smc-2', name: 'SMC-PAD Pocket', layout: 'smc-pad-pocket' }, layout: smcLayout },
    ]);
    assert.deepEqual(dup, [
      'App_Test_FM-1.png',
      'App_Test_SMC-PAD Pocket_01.png',
      'App_Test_SMC-PAD Pocket_02.png',
    ]);

    // Collision between auto-numbered suffix and another device already named "FM-1_01"
    const collision = buildExportFilenames('P', [
      { device: { id: 'fm1-a', name: 'FM-1', layout: 'fm1' }, layout: fm1Layout },
      { device: { id: 'fm1-b', name: 'FM-1', layout: 'fm1' }, layout: fm1Layout },
      { device: { id: 'other', name: 'FM-1_01', layout: 'smc-pad-pocket' }, layout: smcLayout },
    ]);
    assert.equal(new Set(collision.map(n => n.toLowerCase())).size, 3, 'all filenames must be unique');
    assert.equal(collision[2], 'P_FM-1_01.png');
    assert.deepEqual(collision.slice(0, 2), ['P_FM-1_02.png', 'P_FM-1_03.png']);
  });

  test('the floating cheat sheet keeps names without an action, greyed out', () => {
    const show = (b, o = {}) => printDisplayEntry(b, actionText, id => `data:image/png;base64,${id}`, { showNoAction: true, ...o });
    const press = { type: 'key', key: 'KeyS', mods: ['cmd'], hold: false };
    const pick = ({ tap, icon, tapNoAction, long, longNoAction }) => ({ tap, icon, tapNoAction, long, longNoAction });
    assert.equal(show(null), null);
    assert.equal(show({}), null);
    assert.deepEqual(pick(show({ label: '名前だけ', icon: 'brush' })), { tap: '名前だけ', icon: 'brush', tapNoAction: true, long: null, longNoAction: false });
    assert.deepEqual(pick(show({ press, label: '保存', longLabel: '別名' })), { tap: '保存', icon: null, tapNoAction: false, long: '別名', longNoAction: true });
    assert.deepEqual(pick(show({ longPress: press, longLabel: '保存' })), { tap: null, icon: null, tapNoAction: false, long: '保存', longNoAction: false });
    assert.deepEqual([show({ iconImage: 'x' }).tapNoAction, show({ label: 'A', highlight: '#FF0000', highlightStart: 0, highlightEnd: 1 }).highlight], [true, '#FF0000']);

    const entry = {
      device: { id: 'fm1', name: 'FM-1', layout: 'fm1' },
      layout: fm1Layout,
      assigned: key => show(key === 'btn.FX' ? { label: '名前だけ' } : null),
    };
    const svg = buildCheatsheetDeviceSvg({ entry, bodyColor: SCREEN_BODY_COLOR, largeText: true });
    const find = n => (n.getAttribute?.('data-control') === 'btn.FX' ? n : (n.children ?? []).map(find).find(Boolean));
    assert.match(find(svg).getAttribute('class'), /tap-no-action/);
  });

  test('printDisplayEntry leaves action-less controls blank and formats active bindings', () => {
    assert.equal(printDisplayEntry(null, actionText), null);
    assert.equal(
      printDisplayEntry({ label: '名前だけ', icon: 'brush' }, actionText),
      null,
      'label/icon without an action must be blank on paper',
    );
    assert.deepEqual(
      printDisplayEntry(
        {
          label: '保存',
          icon: 'save',
          press: { type: 'key', key: 'KeyS', mods: ['cmd'], hold: false },
          longLabel: '別名保存',
          longIcon: 'copy',
          longPress: { type: 'key', key: 'KeyS', mods: ['cmd', 'shift'], hold: false },
        },
        actionText,
      ),
      {
        tap: '保存',
        long: '別名保存',
        icon: 'save',
        longIcon: 'copy',
        iconImage: null,
        longIconImage: null,
        highlight: null,
        highlightStart: null,
        highlightEnd: null,
        longHighlight: null,
        longHighlightStart: null,
        longHighlightEnd: null,
      },
    );
  });

  test('renders unified self-contained page SVGs with multi-line wrapping and unique clipPaths', () => {
    const fm1Assigned = key => {
      if (key === 'btn.FX') {
        return { tap: 'カラー/モノクロ', long: null, icon: 'brush', longIcon: null };
      }
      if (key === 'btn.ENV') {
        return { tap: '消しゴム', long: 'クリア', icon: null, longIcon: null };
      }
      if (key === 'btn.LFO') {
        return { tap: '消しゴム', long: null, icon: null, longIcon: null };
      }
      if (key === 'key.54') {
        return { tap: 'カラー/モノクロ', long: null, icon: null, longIcon: null };
      }
      if (key === 'key.53') {
        return { tap: 'レイヤー結合', long: '表示レイヤー結合', icon: null, longIcon: null };
      }
      if (key === 'btn.SEL') {
        return { tap: null, long: null, icon: 'brush', longIcon: null };
      }
      if (key === 'btn.OCT+') {
        return { tap: '保存', long: '別名保存', icon: 'save', longIcon: 'copy' };
      }
      if (key === 'knob.KNOB1:cw') {
        return { tap: '拡大', long: null, icon: null, longIcon: null };
      }
      return null;
    };
    const smcAssigned = key => {
      if (key === 'pad.1') {
        return { tap: 'ブラシ', long: '消しゴム', icon: 'brush', longIcon: 'eraser' };
      }
      return null;
    };

    const pages = buildCheatsheetPages({
      profileName: 'CLIP STUDIO PAINT',
      sizeId: 'b5',
      orientation: 'landscape',
      entries: [
        { device: { id: 'fm1', name: 'FM-1', layout: 'fm1' }, layout: fm1Layout, assigned: fm1Assigned },
        { device: { id: 'smc-1', name: 'SMC-PAD #1', layout: 'smc-pad-pocket' }, layout: smcLayout, assigned: smcAssigned },
        { device: { id: 'smc-2', name: 'SMC-PAD #2', layout: 'smc-pad-pocket' }, layout: smcLayout, assigned: smcAssigned },
      ],
      idPrefixBase: 'print',
    });

    assert.equal(pages.length, 3, 'one page per device');
    for (const page of pages) {
      assert.equal(page.tag, 'section');
      assert.equal(hasClass(page, 'cheatsheet-page'), true);
      const heading = walk(page, e => e.tag === 'text' && hasClass(e, 'cs-profile'))[0];
      assert.equal(heading?.textContent, 'CLIP STUDIO PAINT');

      const styleNode = walk(page, e => e.tag === 'style')[0];
      assert.ok(styleNode && styleNode.textContent.includes('.shape.body'));

      const captions = walk(page, e => e.tag === 'text' && hasClass(e, 'caption'));
      assert.equal(captions.length, 0, 'unassigned buttons must be blank');
      const midiNone = walk(page, e => e.tag === 'text' && e.textContent === 'MIDIなし');
      assert.equal(midiNone.length, 0, 'inactive knobs must not print MIDIなし');
    }

    // Narrow FM-1 key wraps "カラー/モノクロ" into multiple lines without ellipsis
    const fm1Page = pages[0];
    const key54 = walk(fm1Page, e => e.tag === 'g' && e.getAttribute('data-control') === 'key.54')[0];
    const key54Texts = walk(key54, e => e.tag === 'text' && hasClass(e, 'assign')).map(e => e.textContent);
    assert.ok(key54Texts.length >= 2 && key54Texts.length <= 4, `expected 2..4 wrapped lines, got ${key54Texts.length}`);
    assert.equal(key54Texts.join(''), 'カラー/モノクロ', 'full label must appear without ellipsis');

    // Long-press key wraps both tap and long halves
    const key53 = walk(fm1Page, e => e.tag === 'g' && e.getAttribute('data-control') === 'key.53')[0];
    assert.ok(hasClass(key53, 'has-long'));
    const tapTexts = walk(key53, e => e.tag === 'text' && hasClass(e, 'assign') && !hasClass(e, 'long')).map(e => e.textContent);
    const longTexts = walk(key53, e => e.tag === 'text' && hasClass(e, 'long')).map(e => e.textContent);
    assert.equal(tapTexts.join(''), 'レイヤー結合');
    assert.equal(longTexts.join(''), '表示レイヤー結合');

    // Icon-only button, small buttons (non-overlapping wrap + no unnecessary wrap), long-press button, and knob
    const fxGroup = walk(fm1Page, e => e.tag === 'g' && e.getAttribute('data-control') === 'btn.FX')[0];
    const fxTexts = walk(fxGroup, e => e.tag === 'text' && hasClass(e, 'assign'));
    assert.ok(fxTexts.length >= 1);
    for (let i = 1; i < fxTexts.length; i += 1) {
      const dy = Number(fxTexts[i].getAttribute('y')) - Number(fxTexts[i - 1].getAttribute('y'));
      const fs = Number(fxTexts[i].getAttribute('font-size'));
      assert.ok(dy >= fs, `btn.FX line spacing (${dy}) must be >= font-size (${fs})`);
    }

    const envGroup = walk(fm1Page, e => e.tag === 'g' && e.getAttribute('data-control') === 'btn.ENV')[0];
    const envTapTexts = walk(envGroup, e => e.tag === 'text' && hasClass(e, 'assign') && !hasClass(e, 'long'));
    assert.equal(envTapTexts.length, 1, '消しゴム in long-press upper half fits on 1 line');
    assert.equal(envTapTexts[0].textContent, '消しゴム');

    const lfoGroup = walk(fm1Page, e => e.tag === 'g' && e.getAttribute('data-control') === 'btn.LFO')[0];
    const lfoTexts = walk(lfoGroup, e => e.tag === 'text' && hasClass(e, 'assign'));
    assert.equal(lfoTexts.length, 1, 'short label 消しゴム on 49x49 button must stay on 1 line');
    assert.equal(lfoTexts[0].textContent, '消しゴム');
    assert.ok(Number(lfoTexts[0].getAttribute('font-size')) >= 9);

    const octGroup = walk(fm1Page, e => e.tag === 'g' && e.getAttribute('data-control') === 'btn.OCT+')[0];
    assert.ok(octGroup && hasClass(octGroup, 'has-long'));
    assert.equal(walk(octGroup, e => e.tag === 'rect' && hasClass(e, 'face-long')).length, 1);

    const selGroup = walk(fm1Page, e => e.tag === 'g' && e.getAttribute('data-control') === 'btn.SEL')[0];
    assert.equal(walk(selGroup, e => e.tag === 'svg' && hasClass(e, 'assign-icon')).length, 1);
    const knob1 = walk(fm1Page, e => e.tag === 'g' && e.getAttribute('data-control') === 'knob.KNOB1')[0];
    assert.deepEqual(walk(knob1, e => e.tag === 'text' && hasClass(e, 'assign')).map(e => e.textContent), ['↻ 拡大']);
    // A knob has only its actions: no name, and nothing for a direction without one. In colour as well.
    const colour = buildCheatsheetDeviceSvg({ entry: { device: { id: 'fm1', name: 'FM-1' }, layout: fm1Layout, assigned: k => (k === 'knob.KNOB1:cw' ? { tap: '拡大' } : null) }, bodyColor: SCREEN_BODY_COLOR });
    for (const svg of [fm1Page, colour]) {
      const knobs = walk(svg, e => e.tag === 'g' && hasClass(e, 'knob'));
      assert.equal(knobs.length, 8);
      assert.deepEqual(knobs.flatMap(k => walk(k, e => e.tag === 'text')).map(e => e.textContent), ['↻ 拡大']);
    }

    // Under MASTER stands what it sets: the section as the other names, the item on white in the colour of the body, or a dark one where that is too light.
    const master = (color, masterSets) => walk(walk(buildCheatsheetDeviceSvg({ entry: { device: { id: 'fm1', name: 'FM-1', color }, layout: fm1Layout, assigned: () => null, masterSets }, bodyColor: SCREEN_BODY_COLOR }),
      e => e.tag === 'g' && e.getAttribute('data-control') === 'knob.MASTER')[0], e => e.tag === 'text' || hasClass(e, 'assign-hl-bg')).map(e => [e.textContent, e.getAttribute('fill')]);
    for (const [color, ink] of [['orange-orange', '#FF6A2B'], ['pink-purple', '#4A1F40'], ['white-black', '#3A2E24'], ['black-black', '#6E6662']]) {
      const [section, ground, item] = master(color, ['A', 'B']);
      assert.equal(section[0], 'A');
      assert.equal(ground[1], '#FFFFFF');
      assert.deepEqual(item, ['B', ink], color);
    }
    assert.deepEqual(master('orange-orange', null), []);

    // Hover shadow is neutralized inside the embedded cheat sheet styles
    assert.ok(walk(fm1Page, e => e.tag === 'style')[0].textContent.includes('filter: none'));

    // Duplicate SMC-PAD devices must have distinct clipPath IDs
    const allClipIds = pages.flatMap(p => walk(p, e => e.tag === 'clipPath').map(e => e.getAttribute('id')));
    assert.ok(allClipIds.length >= 4);
    assert.equal(new Set(allClipIds).size, allClipIds.length, 'clipPath IDs must be unique across pages');
  });

  test('long profile and device names fit within postcard header without overlapping', () => {
    const longProfile = 'CLIP STUDIO PAINT 仕上げ作業とトーン貼り専用のとても長い名前のプロファイル その2';
    const longDevice = 'とても長い名前の右手・左手共用メインデバイス FM-1';
    const pages = buildCheatsheetPages({
      profileName: longProfile,
      sizeId: 'postcard',
      orientation: 'landscape',
      entries: [
        { device: { id: 'fm1', name: longDevice, layout: 'fm1' }, layout: fm1Layout, assigned: () => null },
      ],
      idPrefixBase: 'hdr',
    });
    const svg = walk(pages[0], e => e.tag === 'svg' && hasClass(e, 'cheatsheet-svg'))[0];
    const [, , W] = svg.getAttribute('viewBox').split(' ').map(Number);
    const profNodes = walk(svg, e => e.tag === 'text' && hasClass(e, 'cs-profile'));
    const devNode = walk(svg, e => e.tag === 'text' && hasClass(e, 'cs-device'))[0];
    assert.ok(profNodes.length >= 1 && profNodes.length <= 2);
    assert.ok(devNode);

    const devXRight = Number(devNode.getAttribute('x'));
    const devW = textWidth(devNode.textContent, Number(devNode.getAttribute('font-size')));
    const devXLeft = devXRight - devW;
    assert.ok(devXRight <= W - 60);
    for (const p of profNodes) {
      const px = Number(p.getAttribute('x'));
      const pw = textWidth(p.textContent, Number(p.getAttribute('font-size')));
      assert.ok(px + pw < devXLeft, `profile line (${px + pw}) must not overlap device (${devXLeft})`);
    }
  });

  test('device-only transparent SVG crops tightly around body, sets long edge to 3000px, and omits paper/header', () => {
    assert.equal(DEVICE_PNG_LONG_EDGE_PX, 3000);

    // Exact bounds for FM-1 & SMC-PAD Pocket, plus fallback when a layout has no `body` rect
    assert.deepEqual(deviceBodyBounds(fm1Layout), { x: 18, y: 18, width: 973, height: 604 });
    assert.deepEqual(deviceBodyBounds(smcLayout), { x: 22, y: 22, width: 532, height: 537.5 });
    assert.deepEqual(
      deviceBodyBounds({ id: 'custom', name: 'Custom', width: 400, height: 200, shapes: [], controls: [] }),
      { x: 0, y: 0, width: 400, height: 200 },
    );

    const fm1Px = deviceExportPixels(fm1Layout);
    assert.equal(fm1Px.widthPx, 3000);
    assert.equal(fm1Px.heightPx, Math.round((3000 * 604) / 973));
    const smcPx = deviceExportPixels(smcLayout);
    assert.equal(smcPx.heightPx, 3000);
    assert.equal(smcPx.widthPx, Math.round((3000 * 532) / 537.5));

    const devSvg = buildCheatsheetDeviceSvg({
      entry: {
        device: { id: 'fm1', name: 'FM-1', layout: 'fm1' },
        layout: fm1Layout,
        assigned: key => (key === 'key.54'
          ? { tap: 'カラー/モノクロ', long: null, icon: null, longIcon: null }
          : null),
      },
      idPrefix: 'dev-0-',
    });
    assert.equal(devSvg.getAttribute('viewBox'), '18 18 973 604');
    // Must not contain paper background rect or header elements
    assert.equal(walk(devSvg, e => e.tag === 'text' && hasClass(e, 'cs-profile')).length, 0);
    assert.equal(walk(devSvg, e => e.tag === 'text' && hasClass(e, 'cs-device')).length, 0);
    assert.equal(walk(devSvg, e => e.tag === 'line' && hasClass(e, 'cs-divider')).length, 0);
    const directRects = devSvg.children.filter(c => c.tag === 'rect');
    assert.equal(directRects.length, 0, 'no full-bleed white paper rect');

    // Shares the paper body style & multi-line wrapping
    assert.ok(walk(devSvg, e => e.tag === 'style')[0].textContent.includes('.shape.body { fill: #FFFFFF;'));
    const key54 = walk(devSvg, e => e.tag === 'g' && e.getAttribute('data-control') === 'key.54')[0];
    assert.equal(
      walk(key54, e => e.tag === 'text' && hasClass(e, 'assign')).map(e => e.textContent).join(''),
      'カラー/モノクロ',
    );

    // Device-only filenames use `_device` suffix and never collide with paper filenames
    const singleDev = buildExportFilenames('CLIP STUDIO PAINT', [
      { device: { id: 'fm1', name: 'FM-1', layout: 'fm1' }, layout: fm1Layout },
    ], { suffix: '_device' });
    assert.deepEqual(singleDev, ['CLIP STUDIO PAINT_FM-1_device.png']);

    const dupDev = buildExportFilenames('CLIP STUDIO PAINT', [
      { device: { id: 'smc-1', name: 'SMC-PAD Pocket', layout: 'smc-pad-pocket' }, layout: smcLayout },
      { device: { id: 'smc-2', name: 'SMC-PAD Pocket', layout: 'smc-pad-pocket' }, layout: smcLayout },
    ], { suffix: '_device' });
    assert.deepEqual(dupDev, [
      'CLIP STUDIO PAINT_SMC-PAD Pocket_device_01.png',
      'CLIP STUDIO PAINT_SMC-PAD Pocket_device_02.png',
    ]);
  });

  test('cheatsheet embeds custom iconImage data URLs in page and device SVGs and handles missing images', () => {
    const id = '0123456789abcdef0123456789abcdef';
    const dataUrl = 'data:image/png;base64,iVBORw0KGgo=';
    const resolver = k => (k === id ? dataUrl : null);

    const binding = {
      label: 'クリスタ',
      iconImage: id,
      press: { type: 'open', target: '/Applications/CSP.app' },
      longLabel: '保存',
      longIconImage: 'ffffffffffffffffffffffffffffffff', // missing file
      longPress: { type: 'key', key: 'KeyS', mods: ['cmd'], hold: false },
    };
    const entryObj = printDisplayEntry(binding, actionText, resolver);
    assert.equal(entryObj.iconImage, dataUrl);
    assert.equal(entryObj.longIconImage, null);

    const pages = buildCheatsheetPages({
      profileName: 'テスト',
      sizeId: 'b5',
      orientation: 'landscape',
      entries: [{
        device: { id: 'fm1', name: 'FM-1', layout: 'fm1' },
        layout: fm1Layout,
        assigned: key => (key === 'btn.FX' ? entryObj : null),
      }],
      idPrefixBase: 'img',
    });
    const pageImages = walk(pages[0], e => e.tag === 'image');
    assert.equal(pageImages.length, 1);
    assert.equal(pageImages[0].getAttribute('href'), dataUrl);
    assert.equal(pageImages[0].getAttribute('filter'), null, 'cheatsheet page images stay full color');
    assert.equal(walk(pages[0], e => e.tag === 'filter').length, 0);

    const devSvg = buildCheatsheetDeviceSvg({
      entry: {
        device: { id: 'fm1', name: 'FM-1', layout: 'fm1' },
        layout: fm1Layout,
        assigned: key => (key === 'btn.FX' ? entryObj : null),
      },
      bodyColor: 'theme:white-mint',
      idPrefix: 'img-dev-',
    });
    const devImages = walk(devSvg, e => e.tag === 'image');
    assert.equal(devImages.length, 1);
    assert.equal(devImages[0].getAttribute('href'), dataUrl);
    assert.equal(devImages[0].getAttribute('filter'), null, 'cheatsheet device images stay full color');
    assert.equal(walk(devSvg, e => e.tag === 'filter').length, 0);
  });

  test('cheatsheet propagates highlight fields and converts highlights to grayscale in monochrome mode', () => {
    const entryObj = printDisplayEntry(
      {
        label: 'レイヤーモードカラー',
        highlight: '#FF8800',
        highlightStart: 7,
        highlightEnd: 10,
        press: { type: 'key', key: 'k', mods: [] },
        longLabel: 'レイヤーモードグレー',
        longHighlight: '#808080',
        longHighlightStart: 7,
        longHighlightEnd: 10,
        longPress: { type: 'key', key: 'g', mods: [] },
      },
      () => 'K',
    );
    assert.equal(entryObj.highlight, '#FF8800');
    assert.equal(entryObj.highlightStart, 7);
    assert.equal(entryObj.highlightEnd, 10);
    assert.equal(entryObj.longHighlight, '#808080');
    assert.equal(entryObj.longHighlightStart, 7);
    assert.equal(entryObj.longHighlightEnd, 10);

    // Color cheatsheet keeps original highlight color
    const colorPage = buildCheatsheetPageSvg({
      profileName: 'テスト',
      sizeId: 'b5',
      orientation: 'landscape',
      bodyColor: 'theme:white-mint',
      entry: {
        device: { id: 'fm1', name: 'FM-1', layout: 'fm1' },
        layout: fm1Layout,
        assigned: k => (k === 'key.54' ? entryObj : null),
      },
      idPrefix: 'hl-col-',
    });
    const colorBgs = walk(colorPage, e => e.tag === 'rect' && hasClass(e, 'assign-hl-bg')).map(e => e.getAttribute('fill'));
    assert.ok(colorBgs.includes('#FF8800'));
    assert.ok(colorBgs.includes('#808080'));

    // Monochrome cheatsheet (bodyColor: null) converts #FF8800 to grayscale #979797
    const monoPage = buildCheatsheetPageSvg({
      profileName: 'テスト',
      sizeId: 'b5',
      orientation: 'landscape',
      bodyColor: null,
      entry: {
        device: { id: 'fm1', name: 'FM-1', layout: 'fm1' },
        layout: fm1Layout,
        assigned: k => (k === 'key.54' ? entryObj : null),
      },
      idPrefix: 'hl-mono-',
    });
    const monoBgs = walk(monoPage, e => e.tag === 'rect' && hasClass(e, 'assign-hl-bg')).map(e => e.getAttribute('fill'));
    assert.ok(monoBgs.includes('#979797'), `expected grayscale #979797, got ${JSON.stringify(monoBgs)}`);
    assert.ok(!monoBgs.includes('#FF8800'));
  });

  test('task 59: screen bodyColor renders standalone themed SVG with bodyDepth bounds, unassigned captions and color highlights without inheritance styling', () => {
    const entryObj = {
      tap: 'レイヤーカラー',
      highlight: '#E63B7A',
      highlightStart: 4,
      highlightEnd: 7,
    };
    const fm1Entry = {
      device: { id: 'fm1', name: 'FM-1', layout: 'fm1', color: 'pink-purple' },
      layout: fm1Layout,
      assigned: k => (k === 'key.54' ? entryObj : null),
    };
    assert.equal(resolveCheatsheetBodyColor(SCREEN_BODY_COLOR, fm1Entry), SCREEN_BODY_COLOR);
    assert.equal(resolveCheatsheetBodyColor('#EB4B19', fm1Entry), null);
    assert.equal(resolveCheatsheetBodyColor(null, fm1Entry), null);

    const pageSvg = buildCheatsheetPageSvg({
      profileName: 'テスト',
      sizeId: 'b5',
      orientation: 'landscape',
      bodyColor: SCREEN_BODY_COLOR,
      entry: fm1Entry,
      idPrefix: 'scr-',
    });
    const cssText = walk(pageSvg, e => e.tag === 'style')[0].textContent;
    assert.ok(cssText.includes('#CE9FED'), 'embedded CSS carries pink-purple key colour');
    assert.ok(cssText.includes('#32104B'), 'embedded CSS carries pink-purple text colour');
    const assigned = walk(pageSvg, e => e.getAttribute('data-control') === 'key.54')[0];
    assert.ok(hasClass(assigned, 'assigned'));
    assert.ok(!hasClass(assigned, 'inherited'));
    assert.doesNotMatch(cssText, /\.inherited\b|\.inherited-text\b/);
    assert.ok(cssText.includes('.select-ring { display: none; }'), 'selection rings hidden in cheatsheet');
    // Unassigned captions (e.g. ENV) are shown in screen mode
    const captions = walk(pageSvg, e => e.tag === 'text' && hasClass(e, 'caption')).map(e => e.textContent);
    assert.ok(captions.includes('ENV'));
    // Highlight band keeps colour (not monochrome)
    const hlBgs = walk(pageSvg, e => e.tag === 'rect' && hasClass(e, 'assign-hl-bg')).map(e => e.getAttribute('fill'));
    assert.ok(hlBgs.includes('#E63B7A'));

    // Device-only SVG extends height by bodyDepth (FM-1 = 14, SMC-PAD = 24)
    const plainBounds = deviceBodyBounds(smcLayout);
    const smcEntry = {
      device: { id: 'smc', name: 'SMC-PAD Pocket', layout: 'smc-pad-pocket', color: 'white-white' },
      layout: smcLayout,
      assigned: k => (k === 'pad.1' ? { tap: '保存' } : null),
    };
    const devSvg = buildCheatsheetDeviceSvg({
      entry: smcEntry,
      bodyColor: SCREEN_BODY_COLOR,
      idPrefix: 'scr-dev-',
    });
    assert.equal(devSvg.getAttribute('viewBox'), `${plainBounds.x} ${plainBounds.y} ${plainBounds.width} ${plainBounds.height + 18}`);
    // SMC-PAD screen cheatsheet uses enlarged 107.25x107.625 pads
    const pad1 = walk(devSvg, e => e.tag === 'g' && e.getAttribute('data-control') === 'pad.1')[0];
    assert.equal(pad1.children.find(c => c.getAttribute('class') === 'face').getAttribute('width'), '107.25');
  });

  test('cheatsheet colours: theme:<id> renders that device colour regardless of the on-screen one', () => {
    const entry = {
      device: { id: 'fm1', name: 'FM-1', layout: 'fm1', color: 'pink-purple' },
      layout: fm1Layout,
      assigned: () => null,
    };
    assert.equal(cheatsheetTheme('theme:white-mint', entry)?.id, 'white-mint');
    assert.equal(cheatsheetTheme(SCREEN_BODY_COLOR, entry)?.id, 'pink-purple');
    assert.equal(cheatsheetTheme(null, entry), null);
    assert.equal(resolveCheatsheetBodyColor('theme:white-mint', entry), 'theme:white-mint');
    assert.equal(resolveCheatsheetBodyColor('theme:unknown', entry), null);
    const svg = buildCheatsheetDeviceSvg({ entry, bodyColor: 'theme:white-mint', idPrefix: 'thm-' });
    const css = walk(svg, e => e.tag === 'style')[0].textContent;
    assert.ok(css.includes('#7CE3BF'), 'embedded CSS carries the white-mint key colour');
    assert.ok(!css.includes('#CE9FED'), 'on-screen pink-purple colour is not used');
  });
});

test('the first device is printed until one is ticked or unticked, and that is kept', () => {
  const ids = ['a', 'b', 'c'];
  assert.deepEqual(pickedDevices(ids, null), ['a']);
  assert.deepEqual(pickedDevices(ids, ['b', 'a']), ['a', 'b']);
  assert.deepEqual(pickedDevices(ids, []), [], 'all of them unticked');
  assert.deepEqual(pickedDevices(ids, ['gone']), ['a'], 'none of the ticked ones is there any more');
  assert.deepEqual(pickedDevices(ids, null, ['b']), ['a', 'c'], 'unticked in 1.2.0');
  assert.deepEqual(pickedDevices(ids, null, ['gone']), ['a']);
  assert.deepEqual(pickedDevices([], null), []);
});
