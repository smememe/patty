// node --test tests/seals.test.mjs
import { describe, test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  DEFAULT_SEAL_PAPER,
  DEFAULT_SEAL_SHAPE,
  SEAL_GAP_MM,
  SEAL_PAPER_SIZES,
  SEAL_PRINT_HEIGHT_TRIM_MM,
  SEAL_SHAPES,
  buildSealExportFilenames,
  buildSealPageRule,
  buildSealPageSvg,
  buildSealPages,
  layoutSealPages,
  orderedSealGroupsForDevice,
  sealPaperDimensions,
  sealPaperPixels,
  sealSpecForControl,
  supportsSeals,
} from '../src/js/seals.js';
import { printDisplayEntry } from '../src/js/cheatsheet.js';
import { actionText } from '../src/js/actions-ui.js';
import { renderLayout } from '../src/js/render.js';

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
    this.style = {};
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

function assertNoOverlapAndInBounds(pages) {
  for (const page of pages) {
    for (const t of page.tiles) {
      assert.ok(t.x >= 5 - 1e-6, `tile ${t.controlId} left margin (${t.x}) >= 5mm`);
      assert.ok(t.y >= 5 - 1e-6, `tile ${t.controlId} top margin (${t.y}) >= 5mm`);
      assert.ok(
        t.x + t.w <= page.widthMm - 5 + 1e-6,
        `tile ${t.controlId} right edge (${t.x + t.w}) <= ${page.widthMm - 5}mm`,
      );
      assert.ok(
        t.y + t.h <= page.heightMm - 5 + 1e-6,
        `tile ${t.controlId} bottom edge (${t.y + t.h}) <= ${page.heightMm - 5}mm`,
      );
    }
    for (let i = 0; i < page.tiles.length; i += 1) {
      const a = page.tiles[i];
      for (let j = i + 1; j < page.tiles.length; j += 1) {
        const b = page.tiles[j];
        const dx = Math.max(a.x - (b.x + b.w), b.x - (a.x + a.w));
        const dy = Math.max(a.y - (b.y + b.h), b.y - (a.y + a.h));
        const gap = Math.max(dx, dy);
        assert.ok(
          gap >= SEAL_GAP_MM - 1e-6,
          `tiles ${a.controlId} and ${b.controlId} must have >= ${SEAL_GAP_MM}mm gap (got ${gap})`,
        );
      }
    }
  }
}

describe('seal sheets', () => {
  const prevDoc = globalThis.document;
  before(() => { globalThis.document = fakeDocument; });
  after(() => { globalThis.document = prevDoc; });

  test('control seal dimensions match exact physical specs and exclude knobs and unknown models', () => {
    assert.equal(supportsSeals('smc-pad-pocket'), true);
    assert.equal(supportsSeals('fm1'), true);
    assert.equal(supportsSeals('unknown-device'), false);

    const padSpec = sealSpecForControl('smc-pad-pocket', smcLayout.controls[0]);
    assert.equal(padSpec.wMm, 19);
    assert.equal(padSpec.hMm, 19);
    assert.equal(padSpec.halfRound, false);

    const fx = fm1Layout.controls.find(c => c.id === 'btn.FX');
    const fxSpec = sealSpecForControl('fm1', fx);
    assert.equal(fxSpec.wMm, 7.6);
    assert.equal(fxSpec.hMm, 7.6);

    for (const octId of ['btn.OCT−', 'btn.OCT+']) {
      const oct = fm1Layout.controls.find(c => c.id === octId);
      const octSpec = sealSpecForControl('fm1', oct);
      assert.equal(octSpec.wMm, 9.1);
      assert.equal(octSpec.hMm, 5.4);
    }

    const keys = fm1Layout.controls.filter(c => c.kind === 'key');
    assert.equal(keys.length, 27);
    for (const k of keys) {
      const keySpec = sealSpecForControl('fm1', k);
      assert.equal(keySpec.wMm, 6.5);
      assert.equal(keySpec.hMm, 12.9);
      assert.equal(keySpec.halfRound, true);
      assert.equal(keySpec.rxMm, 3.25);
    }

    for (const knob of fm1Layout.controls.filter(c => c.kind === 'knob')) {
      assert.equal(sealSpecForControl('fm1', knob), null, `knob ${knob.id} must be excluded`);
    }
    assert.equal(sealSpecForControl('unknown-device', smcLayout.controls[0]), null);
  });

  test('paper sizes, portrait page rule, and 300dpi pixel dimensions', () => {
    assert.equal(DEFAULT_SEAL_PAPER, 'a4');
    assert.deepEqual(SEAL_PAPER_SIZES.map(p => p.id), ['a4', 'postcard']);
    assert.deepEqual(sealPaperDimensions('a4'), { id: 'a4', label: 'A4', widthMm: 210, heightMm: 297 });
    assert.deepEqual(sealPaperDimensions('postcard'), { id: 'postcard', label: 'はがき', widthMm: 100, heightMm: 148 });
    assert.equal(buildSealPageRule('a4'), '@page { size: 210mm 297mm; margin: 0mm; }');
    assert.equal(buildSealPageRule('postcard'), '@page { size: 100mm 148mm; margin: 0mm; }');

    const a4Px = sealPaperPixels('a4');
    assert.equal(a4Px.widthPx, Math.round((210 / 25.4) * 300));
    assert.equal(a4Px.heightPx, Math.round((297 / 25.4) * 300));
    const pcPx = sealPaperPixels('postcard');
    assert.equal(pcPx.widthPx, Math.round((100 / 25.4) * 300));
    assert.equal(pcPx.heightPx, Math.round((148 / 25.4) * 300));
  });

  test('orders controls in physical hardware rows, preserves blank grid slots, skips empty rows, and packs key rows', () => {
    // SMC-PAD: 4x4 grid, blank slots preserved, completely empty rows skipped
    const smcEntry = {
      device: { id: 'smc-1', name: 'SMC-PAD Pocket', layout: 'smc-pad-pocket' },
      layout: smcLayout,
      assigned: key => {
        if (key === 'pad.13' || key === 'pad.16' || key === 'pad.2' || key === 'pad.4') {
          return { tap: key, long: null, icon: null, longIcon: null };
        }
        return null;
      },
    };
    const smcGroups = orderedSealGroupsForDevice(smcEntry);
    assert.equal(smcGroups.length, 1);
    assert.equal(smcGroups[0].rows.length, 2, '2 empty middle rows must be skipped');
    assert.deepEqual(smcGroups[0].rows[0].map(c => [c.control.id, c.col]), [['pad.13', 0], ['pad.16', 3]]);
    assert.deepEqual(smcGroups[0].rows[1].map(c => [c.control.id, c.col]), [['pad.2', 1], ['pad.4', 3]]);

    // Even on A4, SMC-PAD stays 4x4 (never 8x2) and preserves blank slots
    const smcFull = {
      device: { id: 'smc-full', name: 'SMC-PAD Pocket', layout: 'smc-pad-pocket' },
      layout: smcLayout,
      assigned: key => ({ tap: key, long: null, icon: null, longIcon: null }),
    };
    const smcA4 = layoutSealPages([smcFull], 'a4')[0];
    const smcYs = [...new Set(smcA4.tiles.map(t => t.y))];
    const smcXs = [...new Set(smcA4.tiles.map(t => t.x))];
    assert.equal(smcYs.length, 4, 'SMC-PAD on A4 must have 4 rows');
    assert.equal(smcXs.length, 4, 'SMC-PAD on A4 must have 4 columns');

    const smcSparseA4 = layoutSealPages([smcEntry], 'a4')[0];
    const pad13 = smcSparseA4.tiles.find(t => t.controlId === 'pad.13');
    const pad16 = smcSparseA4.tiles.find(t => t.controlId === 'pad.16');
    const pad2 = smcSparseA4.tiles.find(t => t.controlId === 'pad.2');
    assert.equal(pad13.y, pad16.y);
    assert.ok(Math.abs((pad16.x - pad13.x) - 3 * (19 + SEAL_GAP_MM)) < 1e-4, 'pad.16 stays in column 3');
    assert.ok(Math.abs((pad2.x - pad13.x) - 1 * (19 + SEAL_GAP_MM)) < 1e-4, 'pad.2 stays in column 1');

    // FM-1: 12 buttons stay 6x2 with blank slots, OCT stays 2x1 with blank slots,
    // keys split into upper (black) and lower (white) rows packed left-to-right
    const fm1Entry = {
      device: { id: 'fm1', name: 'FM-1', layout: 'fm1' },
      layout: fm1Layout,
      assigned: key => {
        if (key === 'btn.FX' || key === 'btn.GLO' || key === 'btn.REC'
          || key === 'btn.OCT+'
          || key === 'key.54' || key === 'key.78'
          || key === 'key.53' || key === 'key.55' || key === 'key.79') {
          return { tap: key, long: null, icon: null, longIcon: null };
        }
        return null;
      },
    };
    const fm1Groups = orderedSealGroupsForDevice(fm1Entry);
    assert.deepEqual(fm1Groups.map(g => g.group), ['btn', 'oct', 'key']);
    assert.deepEqual(fm1Groups[0].rows[0].map(c => [c.control.id, c.col]), [['btn.FX', 0], ['btn.GLO', 5]]);
    assert.deepEqual(fm1Groups[0].rows[1].map(c => [c.control.id, c.col]), [['btn.REC', 5]]);
    assert.deepEqual(fm1Groups[1].rows[0].map(c => [c.control.id, c.col]), [['btn.OCT+', 1]]);
    assert.deepEqual(fm1Groups[2].rows[0].map(c => [c.control.id, c.col]), [['key.54', 0], ['key.78', 1]]);
    assert.deepEqual(fm1Groups[2].rows[1].map(c => [c.control.id, c.col]), [['key.53', 0], ['key.55', 1], ['key.79', 2]]);

    // Full FM-1 on A4: upper keys (11) on 1 row, lower keys (16) on 1 row, buttons on 2 rows
    const fm1Full = {
      device: { id: 'fm1-full', name: 'FM-1', layout: 'fm1' },
      layout: fm1Layout,
      assigned: key => ({ tap: key, long: null, icon: null, longIcon: null }),
    };
    const fm1A4 = layoutSealPages([fm1Full], 'a4')[0];
    const btnTilesA4 = fm1A4.tiles.filter(t => t.spec.group === 'btn');
    const keyTilesA4 = fm1A4.tiles.filter(t => t.spec.group === 'key');
    assert.equal(new Set(btnTilesA4.map(t => t.y)).size, 2, 'FM-1 12 buttons on A4 must stay 2 rows');
    assert.equal(new Set(keyTilesA4.map(t => t.y)).size, 2, 'FM-1 keys on A4 must be upper row + lower row');

    // Full FM-1 on postcard: upper keys (11) wrap within upper row (2 rows), lower keys (16) wrap within lower row (2 rows)
    const fm1Pc = layoutSealPages([fm1Full], 'postcard')[0];
    const keyTilesPc = fm1Pc.tiles.filter(t => t.spec.group === 'key');
    const upperKeyIds = new Set(fm1Layout.controls.filter(c => c.kind === 'key' && c.y < 400).map(c => c.id));
    const upperYs = new Set(keyTilesPc.filter(t => upperKeyIds.has(t.controlId)).map(t => t.y));
    const lowerYs = new Set(keyTilesPc.filter(t => !upperKeyIds.has(t.controlId)).map(t => t.y));
    assert.equal(upperYs.size, 2, 'upper keys wrap within upper row on postcard');
    assert.equal(lowerYs.size, 2, 'lower keys wrap within lower row on postcard');
    assert.ok(Math.max(...upperYs) < Math.min(...lowerYs), 'upper key rows stay strictly above lower key rows');

    // Controls with only a label (no action) are omitted via printDisplayEntry
    const blankOnly = {
      device: { id: 'smc-empty', name: 'SMC-PAD', layout: 'smc-pad-pocket' },
      layout: smcLayout,
      assigned: () => printDisplayEntry({ label: '名前だけ', icon: 'brush' }, actionText),
    };
    assert.equal(layoutSealPages([blankOnly], 'a4').length, 0);
  });

  test('packs A4 across devices, splits a postcard that is too full by device, paginates cleanly without overlap or clipping', () => {
    const fullEntry = (id, name, layout) => ({
      device: { id, name, layout: layout.id },
      layout,
      assigned: key => ({ tap: key, long: null, icon: null, longIcon: null }),
    });

    const pair = [
      fullEntry('smc-1', 'SMC-PAD Pocket', smcLayout),
      fullEntry('fm1', 'FM-1', fm1Layout),
    ];

    // A4 packs both SMC-PAD (16) and FM-1 (41) onto a single page
    const a4Pages = layoutSealPages(pair, 'a4');
    assert.equal(a4Pages.length, 1);
    assert.equal(a4Pages[0].tiles.length, 16 + 41);
    assertNoOverlapAndInBounds(a4Pages);

    // Too full for one postcard: split by device (1 page for SMC-PAD, 1 page for FM-1)
    const pcPages = layoutSealPages(pair, 'postcard');
    assert.equal(pcPages.length, 2);
    assert.deepEqual(pcPages[0].deviceIds, ['smc-1']);
    assert.equal(pcPages[0].tiles.length, 16);
    assert.deepEqual(pcPages[1].deviceIds, ['fm1']);
    assert.equal(pcPages[1].tiles.length, 41);
    assertNoOverlapAndInBounds(pcPages);

    // Pagination when many devices overflow A4 (e.g. 6 full SMC-PADs = 96 pads)
    const manySmc = Array.from({ length: 6 }, (_, i) => fullEntry(`smc-${i + 1}`, `SMC #${i + 1}`, smcLayout));
    const overflowA4 = layoutSealPages(manySmc, 'a4');
    assert.ok(overflowA4.length >= 2, `expected >= 2 A4 pages, got ${overflowA4.length}`);
    assert.equal(overflowA4.reduce((s, p) => s + p.tiles.length, 0), 96);
    assertNoOverlapAndInBounds(overflowA4);

    // Filenames are unique and descriptive
    const pcNames = buildSealExportFilenames('CLIP STUDIO PAINT', pcPages, pair);
    assert.deepEqual(pcNames, [
      'CLIP STUDIO PAINT_SMC-PAD Pocket_seal.png',
      'CLIP STUDIO PAINT_FM-1_seal.png',
    ]);
    const a4Names = buildSealExportFilenames('CLIP STUDIO PAINT', a4Pages, pair);
    assert.deepEqual(a4Names, ['CLIP STUDIO PAINT_seal.png']);
  });

  test('a full SMC-PAD and 27 FM-1 controls share one postcard', () => {
    const used = new Set(['btn.ENV', 'btn.LFO', 'btn.EDIT', 'btn.GLO', 'btn.HOME', 'btn.REC', 'btn.OCT−', 'btn.OCT+']);
    const keys = fm1Layout.controls.filter(c => c.kind === 'key');
    const upper = keys.filter(c => c.y < 400).slice(0, 9);
    const lower = keys.filter(c => c.y >= 400).slice(0, 10);
    for (const c of [...upper, ...lower]) used.add(c.id);
    const display = key => ({ tap: key, long: null, icon: null, longIcon: null });
    const entries = [
      { device: { id: 'fm1', name: 'FM-1', layout: 'fm1' }, layout: fm1Layout, assigned: key => (used.has(key) ? display(key) : null) },
      { device: { id: 'smc-1', name: 'SMC-PAD', layout: 'smc-pad-pocket' }, layout: smcLayout, assigned: display },
    ];
    for (const shape of ['round', 'rect']) {
      for (const order of [entries, [...entries].reverse()]) {
        const pages = layoutSealPages(order, 'postcard', { shape });
        assert.equal(pages.length, 1, `${shape} fits one postcard`);
        assert.equal(pages[0].tiles.length, 27 + 16);
        assertNoOverlapAndInBounds(pages);
        const tile = id => pages[0].tiles.find(t => t.controlId === id);
        assert.equal(tile('btn.OCT+').y, tile('btn.ENV').y, 'octave buttons sit beside the small buttons');
        assert.ok(tile('btn.OCT−').x > tile('btn.GLO').x + tile('btn.GLO').w);
      }
    }
  });

  test('renders color vs mono sheets, the printed size, and rounded key clipping', () => {
    const imgUrl = 'data:image/png;base64,iVBORw0KGgo=';
    const entries = [
      {
        device: { id: 'fm1', name: 'FM-1', layout: 'fm1' },
        layout: fm1Layout,
        assigned: key => {
          if (key === 'key.53') {
            return { tap: 'ペン', long: '鉛筆', icon: 'pen', longIcon: 'pencil', iconImage: null, longIconImage: null };
          }
          if (key === 'btn.FX') {
            return { tap: 'クリスタ', long: null, icon: null, longIcon: null, iconImage: imgUrl, longIconImage: null };
          }
          return null;
        },
      },
    ];
    const pages = layoutSealPages(entries, 'postcard');
    assert.equal(pages.length, 1);

    // Color SVG: no header, cut lines #D4D4D4, no grayscale filter
    const colorSvg = buildSealPageSvg({
      page: pages[0],
      colorMode: 'color',
      printSizing: false,
      idPrefix: 'col-0-',
    });
    assert.equal(walk(colorSvg, e => e.tag === 'filter').length, 0, 'color seal must not apply grayscale filter');
    const colorStyle = walk(colorSvg, e => e.tag === 'style')[0].textContent;
    assert.ok(colorStyle.includes('#D4D4D4'));
    assert.ok(colorStyle.includes('#EFEFEF'));

    // Long-press key shading must use the full-width rounded outer clipPath
    const faceLong = walk(colorSvg, e => hasClass(e, 'face-long'))[0];
    assert.ok(faceLong, 'key.53 has face-long');
    const clipRef = faceLong.getAttribute('clip-path') ?? '';
    const clipMatch = /^url\(#(.+)\)$/.exec(clipRef);
    assert.ok(clipMatch && clipMatch[1].endsWith('-outer-clip'), `expected outer rounded clipPath, got ${clipRef}`);
    const outerClip = walk(colorSvg, e => e.tag === 'clipPath' && e.getAttribute('id') === clipMatch[1])[0];
    assert.ok(outerClip);
    const clipRect = outerClip.children[0];
    assert.equal(Number(clipRect.getAttribute('rx')), 23.5, 'key outer clipPath rx must be half-width (semicircle)');

    // Mono SVG at its printed size
    const monoPages = buildSealPages({
      pages,
      colorMode: 'mono',
      printSizing: true,
      idPrefixBase: 'mono',
    });
    const monoSvg = monoPages[0].children[0];
    assert.equal(monoSvg.style.width, '100mm');
    assert.equal(monoSvg.style.height, '147.9mm');
    assert.equal(monoSvg.getAttribute('viewBox'), '0 0 100 147.9');
    const monoStyle = walk(monoSvg, e => e.tag === 'style')[0].textContent;
    assert.ok(monoStyle.includes('#C4C4C4'));
    assert.ok(monoStyle.includes('.face-long { fill: #FFFFFF; }'));
    assert.ok(walk(monoSvg, e => e.tag === 'filter').length >= 1, 'mono seal must grayscale custom images via SVG filter');
  });

  test('every seal stays inside the printed SVG bounds', () => {
    const fullEntry = (id, name, layout) => ({
      device: { id, name, layout: layout.id },
      layout,
      assigned: key => ({ tap: key, long: null, icon: null, longIcon: null }),
    });

    const datasets = [
      { sizeId: 'a4', entries: [fullEntry('smc-1', 'SMC #1', smcLayout), fullEntry('smc-2', 'SMC #2', smcLayout), fullEntry('fm1', 'FM-1', fm1Layout)] },
      { sizeId: 'postcard', entries: [fullEntry('smc-1', 'SMC #1', smcLayout), fullEntry('fm1', 'FM-1', fm1Layout)] },
    ];

    for (const { sizeId, entries } of datasets) {
      const pages = layoutSealPages(entries, sizeId);
      assert.ok(pages.length >= 1);
      for (const page of pages) {
        const viewH = page.heightMm - SEAL_PRINT_HEIGHT_TRIM_MM;
        for (const t of page.tiles) {
          const right = t.x + t.w;
          const bottom = t.y + t.h;
          assert.ok(
            right <= page.widthMm - 0.1,
            `${sizeId} page ${page.pageIndex} ${t.controlId} right (${right.toFixed(2)}mm) exceeds ${page.widthMm}mm`,
          );
          assert.ok(
            bottom <= viewH - 0.1,
            `${sizeId} page ${page.pageIndex} ${t.controlId} bottom (${bottom.toFixed(2)}mm) exceeds ${viewH}mm`,
          );
        }
      }
    }
  });

  test('SMC-PAD wrapLongText centres icon+label like screen and aligns icon Y across different label lengths', () => {
    const imgUrl = 'data:image/png;base64,iVBORw0KGgo=';
    const assigned = key => {
      if (key === 'pad.1') return { tap: '保存', icon: 'save' };
      if (key === 'pad.2') return { tap: 'スポイト長め', icon: 'pipette' }; // 1 line, shrunk font
      if (key === 'pad.3') return { tap: '写真', iconImage: imgUrl };
      if (key === 'pad.4') return { tap: 'クリップスタジオ', iconImage: imgUrl }; // 1 line, shrunk font
      if (key === 'pad.5') return { tap: 'ペン', long: '鉛筆', icon: 'pen', longIcon: 'pencil' };
      return null;
    };

    const screenSvg = renderLayout(smcLayout, assigned, { wrapLongText: false, idPrefix: 'scr-' });
    const printSvg = renderLayout(smcLayout, assigned, { wrapLongText: true, idPrefix: 'prt-' });

    const iconY = (svg, ctrlId) => {
      const g = walk(svg, e => e.tag === 'g' && e.getAttribute('data-control') === ctrlId)[0];
      const ic = walk(g, e => hasClass(e, 'assign-icon'))[0];
      return Number(ic.getAttribute('y'));
    };

    // Single-line icon pad in wrapLongText matches screen icon Y (centred, not top-pinned)
    assert.ok(
      Math.abs(iconY(printSvg, 'pad.1') - iconY(screenSvg, 'pad.1')) < 0.01,
      `pad.1 icon Y should match screen (${iconY(printSvg, 'pad.1')} vs ${iconY(screenSvg, 'pad.1')})`,
    );
    // Different 1-line title lengths keep identical icon Y for both line icons and images
    assert.ok(
      Math.abs(iconY(printSvg, 'pad.1') - iconY(printSvg, 'pad.2')) < 0.01,
      `pad.1 and pad.2 icon Y should align (${iconY(printSvg, 'pad.1')} vs ${iconY(printSvg, 'pad.2')})`,
    );
    assert.ok(
      Math.abs(iconY(printSvg, 'pad.3') - iconY(printSvg, 'pad.4')) < 0.01,
      `pad.3 and pad.4 image icon Y should align (${iconY(printSvg, 'pad.3')} vs ${iconY(printSvg, 'pad.4')})`,
    );
    // Long-press pad icon stays in the upper half (its layout was not altered)
    const pad5 = smcLayout.controls.find(c => c.id === 'pad.5');
    assert.ok(
      iconY(printSvg, 'pad.5') >= pad5.y && iconY(printSvg, 'pad.5') < pad5.y + pad5.h / 2,
      'long-press pad icon stays in the upper half',
    );
  });

  test('rect seal shape uses 5.6x9.7mm keys, rx=0 on all controls, rectangular clipPath, and tighter row packing', () => {
    assert.equal(DEFAULT_SEAL_SHAPE, 'round');
    assert.deepEqual(SEAL_SHAPES.map(s => s.id), ['round', 'rect']);

    // Dimensions: keys use inscribed 5.6x9.7mm rectangle; others keep w/h with rx=0
    const padRect = sealSpecForControl('smc-pad-pocket', smcLayout.controls[0], 'rect');
    assert.equal(padRect.wMm, 19);
    assert.equal(padRect.hMm, 19);
    assert.equal(padRect.rxMm, 0);
    assert.equal(padRect.r, 0);

    const btnRect = sealSpecForControl('fm1', fm1Layout.controls.find(c => c.id === 'btn.FX'), 'rect');
    assert.equal(btnRect.wMm, 7.6);
    assert.equal(btnRect.hMm, 7.6);
    assert.equal(btnRect.rxMm, 0);

    const octRect = sealSpecForControl('fm1', fm1Layout.controls.find(c => c.id === 'btn.OCT+'), 'rect');
    assert.equal(octRect.wMm, 9.1);
    assert.equal(octRect.hMm, 5.4);
    assert.equal(octRect.rxMm, 0);

    const keyRect = sealSpecForControl('fm1', fm1Layout.controls.find(c => c.id === 'key.53'), 'rect');
    assert.equal(keyRect.wMm, 5.6);
    assert.equal(keyRect.hMm, 9.7);
    assert.equal(keyRect.rxMm, 0);
    assert.equal(keyRect.halfRound, false);

    // Row packing uses the shorter 9.7mm key height and narrower 5.6mm width (fewer/shorter rows than round)
    const fm1Full = {
      device: { id: 'fm1', name: 'FM-1', layout: 'fm1' },
      layout: fm1Layout,
      assigned: key => (key === 'key.53'
        ? { tap: 'ペン', long: '鉛筆', icon: 'pen', longIcon: 'pencil', iconImage: null, longIconImage: null }
        : { tap: '保存', long: null, icon: null, longIcon: null, iconImage: null, longIconImage: null }),
    };
    const roundPage = layoutSealPages([fm1Full], 'postcard', { shape: 'round' })[0];
    const rectPage = layoutSealPages([fm1Full], 'postcard', { shape: 'rect' })[0];
    assertNoOverlapAndInBounds([rectPage]);
    const maxBottom = p => Math.max(...p.tiles.map(t => t.y + t.h));
    assert.ok(maxBottom(rectPage) < maxBottom(roundPage) - 15, 'rect keys pack shorter vertically than round keys');

    // Long-press key clipPath and cut-lines have rx=0 / ry=0
    const rectSvg = buildSealPageSvg({ page: rectPage, colorMode: 'color', idPrefix: 'rect-0-' });
    for (const cut of walk(rectSvg, e => hasClass(e, 'seal-cut'))) {
      assert.equal(Number(cut.getAttribute('rx')), 0);
      assert.equal(Number(cut.getAttribute('ry')), 0);
    }
    const faceLong = walk(rectSvg, e => hasClass(e, 'face-long'))[0];
    const clipMatch = /^url\(#(.+)\)$/.exec(faceLong.getAttribute('clip-path') ?? '');
    assert.ok(clipMatch);
    const clipRect = walk(rectSvg, e => e.tag === 'clipPath' && e.getAttribute('id') === clipMatch[1])[0].children[0];
    assert.equal(Number(clipRect.getAttribute('rx')), 0);
    assert.equal(Number(clipRect.getAttribute('ry')), 0);
  });

  test('seal sheets render label highlights across round/rect and color/mono for the 3 real examples', () => {
    const entries = [
      {
        device: { id: 'fm1', name: 'FM-1', layout: 'fm1' },
        layout: fm1Layout,
        assigned: key => {
          if (key === 'key.54') return { tap: 'レイヤーモードモノクロ', highlight: '#000000', highlightBold: true, highlightStart: 7, highlightEnd: 11 };
          if (key === 'key.56') return { tap: 'レイヤーモードグレー', highlight: '#808080', highlightStart: 7, highlightEnd: 10 };
          if (key === 'key.58') return { tap: 'レイヤーモードカラー', highlight: '#FF8800', highlightStart: 7, highlightEnd: 10 };
          if (key === 'key.60') return { tap: 'レイヤーモード白', highlight: '#FFFFFF', highlightStart: 7, highlightEnd: 8 };
          return null;
        },
      },
      {
        device: { id: 'smc-1', name: 'SMC-PAD Pocket', layout: 'smc-pad-pocket' },
        layout: smcLayout,
        assigned: key => (key === 'pad.1' ? { tap: 'レイヤーモードカラー', highlight: '#FF8800', highlightBold: true, highlightStart: 7, highlightEnd: 10 } : null),
      },
    ];

    for (const shape of ['round', 'rect']) {
      const pages = layoutSealPages(entries, 'a4', { shape });
      assertNoOverlapAndInBounds(pages);

      const colorSvg = buildSealPageSvg({ page: pages[0], colorMode: 'color', idPrefix: `hl-c-${shape}-` });
      const colorRects = walk(colorSvg, e => e.tag === 'rect' && hasClass(e, 'assign-hl-bg'));
      const colorBgs = colorRects.map(e => e.getAttribute('fill'));
      assert.ok(colorBgs.includes('#000000'));
      assert.ok(colorBgs.includes('#808080'));
      assert.ok(colorBgs.includes('#FF8800'));
      assert.ok(colorBgs.includes('#FFFFFF'));
      // On white seal surface, only the white band gets a subtle gray border
      const whiteBand = colorRects.find(e => e.getAttribute('fill') === '#FFFFFF');
      assert.equal(whiteBand.getAttribute('stroke'), '#999999');
      const blackBand = colorRects.find(e => e.getAttribute('fill') === '#000000');
      assert.equal(blackBand.getAttribute('stroke'), null);
      for (const t of walk(colorSvg, e => e.tag === 'text' && hasClass(e, 'assign'))) {
        assert.ok(!t.textContent.includes('[') && !t.textContent.includes(']'));
      }

      const monoSvg = buildSealPageSvg({ page: pages[0], colorMode: 'mono', idPrefix: `hl-m-${shape}-` });
      const monoBgs = walk(monoSvg, e => e.tag === 'rect' && hasClass(e, 'assign-hl-bg')).map(e => e.getAttribute('fill'));
      assert.ok(monoBgs.includes('#000000'));
      assert.ok(monoBgs.includes('#808080'));
      assert.ok(monoBgs.includes('#979797'), `mono seal must convert #FF8800 to #979797, got ${JSON.stringify(monoBgs)}`);
      assert.ok(!monoBgs.includes('#FF8800'));
    }
  });
});
