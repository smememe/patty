// node --test tests/render.test.mjs
import { describe, test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  adjustHighlightRange, autoHighlightTextColor, remapHighlightRangeForTrim, fit,
  hexToGrayscale, iconNode, KNOB_ACTIONS, renderLayout, resolveHighlightRange, resolveHighlightStyle,
  textWidth, utf16ToCodePointOffset, wrapTextLines } from '../src/js/render.js';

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
    this.style = { setProperty() {} };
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
  setAttribute(k, v) { this.attrs.set(k, String(v)); }
  getAttribute(k) { return this.attrs.has(k) ? this.attrs.get(k) : null; }
  append(...nodes) { this.children.push(...nodes); }
  prepend(...nodes) { this.children.unshift(...nodes); }
}

const fakeDocument = {
  createElementNS(ns, tag) {
    return new FakeElement(ns, tag);
  },
};

function hasClass(el, name) {
  return (el.getAttribute('class') ?? '').split(/\s+/).includes(name);
}

function makeLayout(controls) {
  return { id: 'test', name: 'Test', width: 400, height: 300, shapes: [], controls };
}

function findControl(svg, id) {
  const g = svg.children.find(c => c.tag === 'g' && c.getAttribute('data-control') === id);
  assert.ok(g, `control group ${id} should exist`);
  return g;
}

function findIcon(g) {
  return g.children.find(c => c.tag === 'svg' && hasClass(c, 'assign-icon')) ?? null;
}

function findAssignTexts(g) {
  return g.children.filter(c => c.tag === 'text' && hasClass(c, 'assign'));
}

function num(el, attr) {
  return Number(el.getAttribute(attr));
}

function assertClose(actual, expected, eps = 1e-6, message = '') {
  assert.ok(
    Math.abs(actual - expected) <= eps,
    `${message ? message + ': ' : ''}expected ${actual} to be within ${eps} of ${expected}`,
  );
}

describe('render.js icon and label layout', () => {
  let hadDocument = false;
  let prevDocument;

  before(() => {
    hadDocument = Object.hasOwn(globalThis, 'document');
    prevDocument = globalThis.document;
    globalThis.document = fakeDocument;
  });

  after(() => {
    if (hadDocument) {
      globalThis.document = prevDocument;
    } else {
      delete globalThis.document;
    }
  });

  test('the box of a highlight makes room for wide Latin letters and stays on the button', () => {
    const key = fm1Layout.controls.find(c => c.id === 'key.54');
    const boxOf = text => {
      const svg = renderLayout(fm1Layout, k => (k === 'key.54' ? { tap: text, highlight: '#FFFFFF', highlightStart: 0, highlightEnd: text.length } : null), { wrapLongText: true });
      return findControl(svg, 'key.54').children.filter(e => e.tag === 'rect' && hasClass(e, 'assign-hl-bg'));
    };
    const [wide] = boxOf('B&W'), [plain] = boxOf('Bit');
    assert.ok(num(wide, 'width') > num(plain, 'width'));
    for (const box of boxOf('WWWWMMMM')) {
      assert.ok(num(box, 'x') >= key.x - 0.5 && num(box, 'x') + num(box, 'width') <= key.x + key.w + 0.5);
    }
  });

  test('icon and text form a vertically centred block with ~2px gap, even on a tall key', () => {
    const controls = [
      { id: 'pad.1', kind: 'pad', label: 'Pad 1', x: 64, y: 100, w: 97, h: 97, r: 4 },
      { id: 'btn.1', kind: 'button', label: 'FX', x: 200, y: 100, w: 49, h: 49, r: 8 },
      { id: 'key.1', kind: 'key', label: 'C4', x: 280, y: 100, w: 47, h: 104, r: 20 },
      { id: 'key.2', kind: 'key', label: 'D4', x: 340, y: 100, w: 47, h: 104, r: 20 },
    ];
    const svg = renderLayout(makeLayout(controls), id => {
      if (id === 'key.2') return { tap: null, icon: 'pen' };
      return { tap: 'ペン', icon: 'pen' };
    });

    for (const c of controls.slice(0, 3)) {
      const g = findControl(svg, c.id);
      const ic = findIcon(g);
      const texts = findAssignTexts(g);
      assert.ok(ic, `${c.id} should render an icon`);
      assert.equal(texts.length, 1, `${c.id} should render 1 line of text`);

      const iconTop = num(ic, 'y');
      const iconH = num(ic, 'height');
      const iconBottom = iconTop + iconH;
      const fontSize = num(texts[0], 'font-size');
      const textY = num(texts[0], 'y');
      const textTop = textY - fontSize * 0.6;
      const textBottom = textY + fontSize * 0.6;

      assertClose(textTop - iconBottom, 2, 1e-6, `${c.id} gap between icon and text`);
      assertClose((iconTop + textBottom) / 2, c.y + c.h / 2, 1e-6, `${c.id} block vertical centre`);
    }

    // Icon without text is centred vertically in the control.
    const keyOnly = controls[3];
    const gOnly = findControl(svg, keyOnly.id);
    const icOnly = findIcon(gOnly);
    assert.ok(icOnly);
    assert.equal(findAssignTexts(gOnly).length, 0);
    assertClose(num(icOnly, 'y') + num(icOnly, 'height') / 2, keyOnly.y + keyOnly.h / 2, 1e-6);
  });

  test('titles without an icon are larger (24 on pad, 15 on small) than with one (18, 12) and fit shrinks or truncates when narrow', () => {
    const controls = [
      { id: 'pad.icon', kind: 'pad', label: 'Pad 1', x: 20, y: 20, w: 97, h: 97 },
      { id: 'pad.plain', kind: 'pad', label: 'Pad 2', x: 130, y: 20, w: 97, h: 97 },
      { id: 'btn.icon', kind: 'button', label: 'B1', x: 240, y: 20, w: 49, h: 49 },
      { id: 'btn.plain', kind: 'button', label: 'B2', x: 300, y: 20, w: 49, h: 49 },
      { id: 'btn.narrow', kind: 'button', label: 'B3', x: 240, y: 90, w: 49, h: 49 },
    ];
    const svg = renderLayout(makeLayout(controls), id => {
      if (id === 'pad.icon') return { tap: '保存', icon: 'save' };
      if (id === 'pad.plain') return { tap: '保存' };
      if (id === 'btn.icon') return { tap: '保存', icon: 'save' };
      if (id === 'btn.plain') return { tap: '保存' };
      if (id === 'btn.narrow') return { tap: 'コピー済', icon: 'copy' };
      return null;
    });

    assert.equal(num(findAssignTexts(findControl(svg, 'pad.icon'))[0], 'font-size'), 18);
    assert.equal(num(findAssignTexts(findControl(svg, 'pad.plain'))[0], 'font-size'), 24);
    assert.equal(num(findAssignTexts(findControl(svg, 'btn.icon'))[0], 'font-size'), 12);
    assert.equal(num(findAssignTexts(findControl(svg, 'btn.plain'))[0], 'font-size'), 15);

    // fit() unit checks: unchanged when fitting, shrinks to minSize, then truncates with ellipsis.
    assert.deepEqual(fit('保存', 43, 12), { text: '保存', size: 12 });
    const shrunk = fit('左右反転', 43, 12, 9);
    assert.equal(shrunk.text, '左右反転');
    assert.equal(shrunk.size, 10);
    assert.ok(textWidth(shrunk.text, shrunk.size) <= 43);

    const cut = fit('とても長いラベル文字列', 43, 12, 9);
    assert.equal(cut.size, 9);
    assert.ok(cut.text.endsWith('…'));
    assert.ok(textWidth(cut.text, cut.size) <= 43);

    // Narrow 1-line label that fits after shrinking stays 1 line with smaller font-size.
    const narrowTexts = findAssignTexts(findControl(svg, 'btn.narrow'));
    assert.equal(narrowTexts.length, 1);
    assert.equal(narrowTexts[0].textContent, 'コピー済');
    assert.ok(num(narrowTexts[0], 'font-size') < 12);
  });

  test('both lines of a two-line title without an icon have the same size', () => {
    const svg = renderLayout(makeLayout([{ id: 'k', kind: 'key', label: '1', x: 20, y: 20, w: 45, h: 92 }]), () => ({
      tap: 'レイヤー白黒', highlightStart: 4, highlightEnd: 6, highlight: '#ffffff',
    }));
    const sizes = findAssignTexts(findControl(svg, 'k')).map(node => num(node, 'font-size'));
    assert.ok(sizes.length >= 2);
    assert.equal(new Set(sizes).size, 1);
  });

  test('printed titles without an icon never grow into more lines than at the smaller size', () => {
    const c = { id: 'k', kind: 'key', label: '1', x: 20, y: 20, w: 45, h: 92 };
    const lines = tap => findAssignTexts(findControl(
      renderLayout(makeLayout([c]), () => ({ tap }), { wrapLongText: true }), 'k'));
    for (const tap of ['スパッタリング', 'レイヤーコピー', '描き文字', '髪ハイライト', '移動']) {
      const base = wrapTextLines(tap, c.w - 6, 12, 4, 7, c.h - 8, { proportionalOneLineMin: true });
      assert.ok(lines(tap).length <= base.lines.length, tap);
    }
    assert.equal(num(lines('移動')[0], 'font-size'), 15);
  });

  test('label that cannot fit on one line wraps into two lines with lowered font size', () => {
    const controls = [
      { id: 'pad.wrap', kind: 'pad', label: 'Pad 1', x: 20, y: 20, w: 97, h: 97 },
      { id: 'btn.wrap', kind: 'button', label: 'B1', x: 140, y: 20, w: 49, h: 49 },
      { id: 'key.wrap', kind: 'key', label: 'C4', x: 210, y: 20, w: 47, h: 104 },
    ];
    const padLabel = '新しいラスターレイヤーを作成';
    const smallLabel = '左右に回転する';
    const svg = renderLayout(makeLayout(controls), id => {
      if (id === 'pad.wrap') return { tap: padLabel, icon: 'layers' };
      return { tap: smallLabel, icon: 'rotate-cw' };
    });

    // Pad (big): textSize 18 -> lineSize 17 (or smaller if fit shrinks a line), lh = 20.
    const padG = findControl(svg, 'pad.wrap');
    const padTexts = findAssignTexts(padG);
    assert.equal(padTexts.length, 2);
    assert.ok(num(padTexts[0], 'font-size') <= 17);
    assert.ok(num(padTexts[1], 'font-size') <= 17);
    assertClose(num(padTexts[1], 'y') - num(padTexts[0], 'y'), 20);
    assert.ok(padTexts[0].children.some(ch => ch.tag === 'title' && ch.textContent === padLabel));

    // Small button and tall key: textSize 12 -> lineSize <= 11, lh = 13.
    for (const c of controls.slice(1)) {
      const g = findControl(svg, c.id);
      const ic = findIcon(g);
      const texts = findAssignTexts(g);
      assert.ok(ic);
      assert.equal(texts.length, 2);
      assert.ok(num(texts[0], 'font-size') <= 11);
      assert.ok(num(texts[1], 'font-size') <= 11);
      assertClose(num(texts[1], 'y') - num(texts[0], 'y'), 13);
      assert.ok(texts[0].children.some(ch => ch.tag === 'title' && ch.textContent === smallLabel));

      // Icon and 2-line text block stays vertically centred with a 2px gap above line 1.
      const iconTop = num(ic, 'y');
      const iconBottom = iconTop + num(ic, 'height');
      const lineSize = 11;
      const line1Top = num(texts[0], 'y') - lineSize * 0.6;
      const line2Bottom = num(texts[1], 'y') + lineSize * 0.6;
      assertClose(line1Top - iconBottom, 2, 1e-6, `${c.id} 2-line gap`);
      assertClose((iconTop + line2Bottom) / 2, c.y + c.h / 2, 1e-6, `${c.id} 2-line vertical centre`);
    }
  });

  test('icon stays inside normal controls and clamps to minimum size 6 on tiny controls', () => {
    const normalControls = [
      { id: 'pad.1', kind: 'pad', label: 'Pad 1', x: 20, y: 20, w: 97, h: 97 },
      { id: 'btn.1', kind: 'button', label: 'B1', x: 140, y: 20, w: 49, h: 49 },
      { id: 'btn.2line', kind: 'button', label: 'B2', x: 200, y: 20, w: 49, h: 49 },
      { id: 'key.1', kind: 'key', label: 'C4', x: 260, y: 20, w: 47, h: 104 },
    ];
    const svgNormal = renderLayout(makeLayout(normalControls), id => {
      if (id === 'btn.2line') return { tap: '左右に回転する', icon: 'rotate-cw' };
      return { tap: 'ペン', icon: 'pen' };
    });

    for (const c of normalControls) {
      const ic = findIcon(findControl(svgNormal, c.id));
      assert.ok(ic, `${c.id} should have an icon`);
      const x = num(ic, 'x');
      const y = num(ic, 'y');
      const w = num(ic, 'width');
      const h = num(ic, 'height');
      assert.equal(w, h);
      assert.ok(w >= 6, `${c.id} iconSize >= 6`);
      assert.ok(x >= c.x && x + w <= c.x + c.w, `${c.id} icon horizontally within control`);
      assert.ok(y >= c.y && y + h <= c.y + c.h, `${c.id} icon vertically within control`);
    }

    // Tiny controls: iconSize clamps at 6 (both via narrow width and via negative iconRoom).
    const tinyControls = [
      { id: 'tiny.narrow', kind: 'button', label: 'N', x: 10, y: 10, w: 16, h: 40 },
      { id: 'tiny.short', kind: 'button', label: 'S', x: 40, y: 10, w: 49, h: 24 },
    ];
    const svgTiny = renderLayout(makeLayout(tinyControls), id => {
      if (id === 'tiny.narrow') return { tap: null, icon: 'pen' };
      return { tap: '左右に回転する', icon: 'pen' };
    });

    for (const c of tinyControls) {
      const ic = findIcon(findControl(svgTiny, c.id));
      assert.ok(ic, `${c.id} should still render an icon`);
      assert.equal(num(ic, 'width'), 6, `${c.id} icon width clamped to 6`);
      assert.equal(num(ic, 'height'), 6, `${c.id} icon height clamped to 6`);
    }
  });

  test('unknown icon name falls back to text-only rendering without an icon node', () => {
    assert.equal(iconNode('no-such-icon', 20, 20, 12), null);
    assert.equal(iconNode('toString', 20, 20, 12), null);
    assert.equal(iconNode('', 20, 20, 12), null);

    const controls = [
      { id: 'btn.unknown', kind: 'button', label: 'B1', x: 20, y: 20, w: 49, h: 49 },
      { id: 'btn.proto', kind: 'button', label: 'B2', x: 80, y: 20, w: 49, h: 49 },
    ];
    const svg = renderLayout(makeLayout(controls), id => {
      if (id === 'btn.unknown') return { tap: '保存', icon: 'no-such-icon' };
      return { tap: '保存', icon: 'toString' };
    });

    for (const c of controls) {
      const g = findControl(svg, c.id);
      assert.equal(findIcon(g), null, `${c.id} should not render an icon`);
      const texts = findAssignTexts(g);
      assert.equal(texts.length, 1);
      assert.equal(texts[0].textContent, '保存');
      assert.equal(num(texts[0], 'font-size'), 15);
      assertClose(num(texts[0], 'y'), c.y + c.h / 2, 1e-6, `${c.id} text centred vertically`);
    }
  });

  test('long-press control shows both icon and tap title in the upper half', () => {
    const controls = [
      { id: 'pad.1', kind: 'pad', label: 'Pad 1', x: 20, y: 20, w: 97, h: 97 },
      { id: 'btn.1', kind: 'button', label: 'B1', x: 140, y: 20, w: 49, h: 49 },
      { id: 'key.1', kind: 'key', label: 'C4', x: 210, y: 20, w: 47, h: 104 },
    ];
    const svg = renderLayout(makeLayout(controls), () => ({ tap: 'ペン', long: '鉛筆', icon: 'pen' }));

    for (const c of controls) {
      const g = findControl(svg, c.id);
      const ic = findIcon(g);
      const [name, long] = findAssignTexts(g);
      assert.ok(ic, `${c.id} should render an icon`);
      assert.equal(name.textContent, 'ペン');
      assert.equal(long.textContent, '鉛筆');
      const half = num(name, 'font-size') * 0.6;
      assert.ok(num(ic, 'y') >= c.y, `${c.id} icon inside the top edge`);
      assert.ok(num(ic, 'y') + num(ic, 'height') <= num(name, 'y') - half, `${c.id} icon above title`);
      assert.ok(num(name, 'y') + half <= c.y + c.h / 2, `${c.id} title stays in the upper half`);
    }
  });

  test('a title without a tap action is shown but marked as having no action', () => {
    const controls = [
      { id: 'key.1', kind: 'key', label: 'C4', x: 20, y: 20, w: 47, h: 104 },
      { id: 'key.2', kind: 'key', label: 'D4', x: 80, y: 20, w: 47, h: 104 },
    ];
    const svg = renderLayout(makeLayout(controls), id => (id === 'key.1'
      ? { tap: 'スパッタリング', long: 'きわふわ', icon: 'pen', tapNoAction: true }
      : { tap: 'カケアミ', icon: 'pen', tapNoAction: true }));
    for (const c of controls) {
      const g = findControl(svg, c.id);
      assert.ok(hasClass(g, 'tap-no-action'), `${c.id} marked`);
      assert.ok(findIcon(g), `${c.id} icon`);
      assert.ok(findAssignTexts(g).length >= 1, `${c.id} title shown`);
    }
  });

  test('long-press icon stacks vertically on pads and keys and sits side-by-side on small buttons without overflow', () => {
    const controls = [
      { id: 'pad.1', kind: 'pad', label: 'Pad 1', x: 20, y: 20, w: 97, h: 97 },
      { id: 'key.1', kind: 'key', label: 'C4', x: 140, y: 20, w: 47, h: 104 },
      { id: 'btn.1', kind: 'button', label: 'B1', x: 210, y: 20, w: 49, h: 49 },
    ];
    const svg = renderLayout(makeLayout(controls), id => {
      if (id === 'btn.1') return { tap: '保存', icon: 'save', long: '別名で保存', longIcon: 'copy' };
      return { tap: 'ペン', icon: 'pen', long: '鉛筆', longIcon: 'pencil' };
    });

    // Pad and tall key: lower half stacks icon above title vertically, inside lower half.
    for (const c of controls.slice(0, 2)) {
      const g = findControl(svg, c.id);
      const icons = g.children.filter(ch => ch.tag === 'svg' && hasClass(ch, 'assign-icon'));
      const longIc = icons.find(ch => hasClass(ch, 'long'));
      const longText = findAssignTexts(g).find(t => hasClass(t, 'long'));
      assert.ok(longIc, `${c.id} should render a long-press icon`);
      assert.ok(longText, `${c.id} should render a long-press title`);

      const midY = c.y + c.h / 2;
      const icY = num(longIc, 'y');
      const icH = num(longIc, 'height');
      const icX = num(longIc, 'x');
      const icW = num(longIc, 'width');
      const halfText = num(longText, 'font-size') * 0.6;
      const textY = num(longText, 'y');

      assert.ok(icX >= c.x && icX + icW <= c.x + c.w, `${c.id} long icon horizontally within control`);
      assert.ok(icY >= midY, `${c.id} long icon starts in lower half`);
      assert.ok(icY + icH <= textY - halfText, `${c.id} long icon stacked above title`);
      assert.ok(textY + halfText <= c.y + c.h, `${c.id} long title stays inside bottom edge`);
    }

    // Small button: lower half places icon to the left of truncated title on the same row.
    const btn = controls[2];
    const btnG = findControl(svg, btn.id);
    const btnLongIc = btnG.children.find(ch => ch.tag === 'svg' && hasClass(ch, 'assign-icon') && hasClass(ch, 'long'));
    const btnLongText = findAssignTexts(btnG).find(t => hasClass(t, 'long'));
    assert.ok(btnLongIc, 'btn.1 should render a long-press icon');
    assert.ok(btnLongText, 'btn.1 should render a long-press title');

    const midY = btn.y + btn.h / 2;
    const icX = num(btnLongIc, 'x');
    const icY = num(btnLongIc, 'y');
    const icW = num(btnLongIc, 'width');
    const icH = num(btnLongIc, 'height');
    const textX = num(btnLongText, 'x');
    const textY = num(btnLongText, 'y');
    const halfText = num(btnLongText, 'font-size') * 0.6;
    const textW = textWidth(btnLongText.textContent, num(btnLongText, 'font-size'));

    assertClose(icY + icH / 2, textY, 1e-6, 'btn.1 long icon and title share vertical centre');
    assert.ok(icX + icW < textX - textW / 2 + 1e-6, 'btn.1 long icon sits to the left of title');
    assert.ok(icX >= btn.x && textX + textW / 2 <= btn.x + btn.w, 'btn.1 side-by-side block stays within horizontal bounds');
    assert.ok(icY >= midY && icY + icH <= btn.y + btn.h, 'btn.1 long icon stays inside lower half');
    assert.ok(textY - halfText >= midY && textY + halfText <= btn.y + btn.h, 'btn.1 long title stays inside lower half');
    assert.ok(btnLongText.textContent.endsWith('…'), 'btn.1 long title truncates with ellipsis');
    assert.ok(btnLongText.children.some(ch => ch.tag === 'title' && ch.textContent === '別名で保存'), 'btn.1 full long title kept in <title>');
  });

  test('long-press icon handles icon-only, unknown name fallback, and longNoAction class', () => {
    const controls = [
      { id: 'btn.iconOnly', kind: 'button', label: 'B1', x: 20, y: 20, w: 49, h: 49 },
      { id: 'btn.unknown', kind: 'button', label: 'B2', x: 80, y: 20, w: 49, h: 49 },
    ];
    const svg = renderLayout(makeLayout(controls), id => (id === 'btn.iconOnly'
      ? { tap: 'ペン', long: null, longIcon: 'eraser', longNoAction: true }
      : { tap: 'ペン', long: '鉛筆', longIcon: 'no-such-icon' }));

    const gOnly = findControl(svg, 'btn.iconOnly');
    assert.ok(hasClass(gOnly, 'has-long'));
    assert.ok(hasClass(gOnly, 'long-no-action'));
    const icOnly = gOnly.children.find(ch => ch.tag === 'svg' && hasClass(ch, 'assign-icon') && hasClass(ch, 'long'));
    assert.ok(icOnly);
    assert.equal(findAssignTexts(gOnly).filter(t => hasClass(t, 'long')).length, 0);

    const gUnk = findControl(svg, 'btn.unknown');
    assert.equal(gUnk.children.filter(ch => ch.tag === 'svg' && hasClass(ch, 'long')).length, 0);
    const unkText = findAssignTexts(gUnk).find(t => hasClass(t, 'long'));
    assert.ok(unkText);
    assert.equal(unkText.textContent, '鉛筆');

    // Unknown longIcon alone (with no long label) must not split the control into has-long.
    const svgOnlyUnk = renderLayout(makeLayout([
      { id: 'btn.unkOnly', kind: 'button', label: 'B3', x: 20, y: 20, w: 49, h: 49 },
    ]), () => ({ tap: 'ペン', long: null, longIcon: 'no-such-icon' }));
    const gUnkOnly = findControl(svgOnlyUnk, 'btn.unkOnly');
    assert.ok(!hasClass(gUnkOnly, 'has-long'));
    assert.equal(gUnkOnly.children.filter(ch => hasClass(ch, 'split-line')).length, 0);
  });

  test('custom iconImage renders on tap, long-press, both, image-only, and falls back when missing', () => {
    const imgUrl = 'data:image/png;base64,iVBORw0KGgo=';
    const controls = [
      { id: 'pad.tapImg', kind: 'pad', label: 'P1', x: 20, y: 20, w: 97, h: 97 },
      { id: 'pad.imgOnly', kind: 'pad', label: 'P2', x: 130, y: 20, w: 97, h: 97 },
      { id: 'pad.both', kind: 'pad', label: 'P3', x: 240, y: 20, w: 97, h: 97 },
      { id: 'pad.missing', kind: 'pad', label: 'P4', x: 350, y: 20, w: 97, h: 97 },
      { id: 'pad.ref', kind: 'pad', label: 'P5', x: 20, y: 130, w: 97, h: 97 },
    ];
    const svg = renderLayout(makeLayout(controls), id => {
      if (id === 'pad.tapImg') return { tap: 'クリスタ', iconImage: imgUrl };
      if (id === 'pad.imgOnly') return { tap: null, iconImage: imgUrl };
      if (id === 'pad.both') return { tap: 'クリスタ', iconImage: imgUrl, long: '保存', longIconImage: imgUrl };
      if (id === 'pad.missing') return { tap: '欠損', iconImage: null };
      if (id === 'pad.ref') return { tap: 'クリスタ', icon: 'brush' };
      return null;
    });

    // Tap custom image is larger than the built-in line icon, while built-in iconNode keeps its legacy size
    const gTap = findControl(svg, 'pad.tapImg');
    const gRef = findControl(svg, 'pad.ref');
    const tapImg = gTap.children.find(ch => ch.tag === 'image' && hasClass(ch, 'assign-icon-img'));
    const refSvg = gRef.children.find(ch => ch.tag === 'svg' && hasClass(ch, 'assign-icon'));
    assert.ok(tapImg && refSvg);
    assert.equal(tapImg.getAttribute('href'), imgUrl);
    assert.equal(tapImg.getAttribute('preserveAspectRatio'), 'xMidYMid meet');
    assert.ok(num(tapImg, 'width') > num(refSvg, 'width'), 'custom image should be larger than line icon');
    assert.equal(num(tapImg, 'width'), num(tapImg, 'height'));
    assert.equal(num(refSvg, 'width'), 26, 'built-in line icon keeps legacy size');

    // Image-only control is marked assigned with no text and capped on pads
    const gOnly = findControl(svg, 'pad.imgOnly');
    assert.ok(hasClass(gOnly, 'assigned'));
    const onlyImgs = gOnly.children.filter(ch => ch.tag === 'image');
    assert.equal(onlyImgs.length, 1);
    assert.equal(findAssignTexts(gOnly).length, 0);
    assert.ok(num(onlyImgs[0], 'width') <= 57, 'pad image-only size is capped near titled size');
    assert.ok(num(onlyImgs[0], 'width') >= num(tapImg, 'width') - 1e-6);

    // Both tap and long-press images render in their respective halves
    const gBoth = findControl(svg, 'pad.both');
    assert.ok(hasClass(gBoth, 'has-long'));
    const imgs = gBoth.children.filter(ch => ch.tag === 'image');
    assert.equal(imgs.length, 2);
    assert.ok(!hasClass(imgs[0], 'long'));
    assert.ok(hasClass(imgs[1], 'long'));

    // Missing image (null) renders title cleanly without an <image> node
    const gMiss = findControl(svg, 'pad.missing');
    assert.equal(gMiss.children.filter(ch => ch.tag === 'image').length, 0);
    assert.equal(findAssignTexts(gMiss)[0]?.textContent, '欠損');
  });

  test('custom iconImage stays inside bounds, avoids text overlap, and is never smaller than legacy across FM-1 and SMC-PAD Pocket', () => {
    const imgUrl = 'data:image/png;base64,iVBORw0KGgo=';
    const cases = [
      { name: 'single image-only', entry: { tap: null, iconImage: imgUrl } },
      { name: 'single image + short title', entry: { tap: '保存', iconImage: imgUrl } },
      { name: 'single image + long title', entry: { tap: 'ブラシ縮小', iconImage: imgUrl } },
      { name: 'long image-only both', entry: { tap: null, iconImage: imgUrl, long: null, longIconImage: imgUrl } },
      { name: 'long image + short titles', entry: { tap: '保存', iconImage: imgUrl, long: '別名', longIconImage: imgUrl } },
      { name: 'long image + long titles', entry: { tap: 'ブラシ縮小', iconImage: imgUrl, long: 'カラー設定', longIconImage: imgUrl } },
    ];

    const checkRectInBox = (img, box, label) => {
      const x = num(img, 'x');
      const y = num(img, 'y');
      const w = num(img, 'width');
      const h = num(img, 'height');
      assert.ok(w > 0 && h > 0 && Math.abs(w - h) < 1e-6, `${label}: square positive size`);
      assert.ok(x >= box.x - 1e-6 && x + w <= box.x + box.w + 1e-6, `${label}: horizontal bounds (${x}..${x + w} vs ${box.x}..${box.x + box.w})`);
      assert.ok(y >= box.y - 1e-6 && y + h <= box.y + box.h + 1e-6, `${label}: vertical bounds (${y}..${y + h} vs ${box.y}..${box.y + box.h})`);
    };

    const checkNoOverlap = (img, texts, label) => {
      const ix1 = num(img, 'x');
      const iy1 = num(img, 'y');
      const ix2 = ix1 + num(img, 'width');
      const iy2 = iy1 + num(img, 'height');
      for (const t of texts) {
        const fs = num(t, 'font-size');
        const tw = textWidth(t.textContent, fs);
        const tx = num(t, 'x');
        const ty = num(t, 'y');
        const tx1 = tx - tw / 2;
        const tx2 = tx + tw / 2;
        const ty1 = ty - fs * 0.55;
        const ty2 = ty + fs * 0.55;
        const separatedX = ix2 <= tx1 + 0.5 || tx2 <= ix1 + 0.5;
        const separatedY = iy2 <= ty1 + 0.5 || ty2 <= iy1 + 0.5;
        assert.ok(separatedX || separatedY, `${label}: image (${ix1},${iy1}-${ix2},${iy2}) overlaps text "${t.textContent}" (${tx1},${ty1}-${tx2},${ty2})`);
      }
    };

    for (const layout of [fm1Layout, smcLayout]) {
      const nonKnobs = layout.controls.filter(c => c.kind !== 'knob');
      for (const tc of cases) {
        const svg = renderLayout(layout, () => tc.entry);
        const hasLong = Boolean(tc.entry.long || tc.entry.longIconImage);
        for (const c of nonKnobs) {
          const g = findControl(svg, c.id);
          const imgs = g.children.filter(ch => ch.tag === 'image' && hasClass(ch, 'assign-icon-img'));
          const tapImg = imgs.find(ch => !hasClass(ch, 'long'));
          const longImg = imgs.find(ch => hasClass(ch, 'long'));
          const tapTexts = findAssignTexts(g).filter(t => !hasClass(t, 'long'));
          const longTexts = findAssignTexts(g).filter(t => hasClass(t, 'long'));
          const label = `${layout.id}/${c.id} [${tc.name}]`;

          assert.ok(tapImg, `${label}: tap image missing`);
          if (!hasLong) {
            checkRectInBox(tapImg, c, label);
            checkNoOverlap(tapImg, tapTexts, label);
            const big = c.kind === 'pad';
            const legacySize = tc.entry.tap
              ? Math.max(6, Math.min(c.w * 0.32, c.h - 24, big ? 26 : 14))
              : Math.max(6, Math.min(c.w * 0.32, c.h - 14, big ? 26 : 14));
            assert.ok(num(tapImg, 'width') >= legacySize - 1e-6, `${label}: ${num(tapImg, 'width')} < legacy ${legacySize}`);
            if (c.kind === 'pad') {
              assert.ok(num(tapImg, 'width') <= 57, `${label}: pad single image capped`);
            }
          } else {
            const halfH = c.h / 2;
            const upperBox = { x: c.x, y: c.y, w: c.w, h: halfH };
            const lowerBox = { x: c.x, y: c.y + halfH, w: c.w, h: halfH };
            checkRectInBox(tapImg, upperBox, `${label} upper`);
            checkNoOverlap(tapImg, tapTexts, `${label} upper`);
            assert.ok(longImg, `${label}: long image missing`);
            checkRectInBox(longImg, lowerBox, `${label} lower`);
            checkNoOverlap(longImg, longTexts, `${label} lower`);

            const big = c.kind === 'pad';
            const legacyTap = Math.min(c.h * 0.23, big ? 17 : 11);
            assert.ok(num(tapImg, 'width') >= legacyTap - 1e-6, `${label} upper: ${num(tapImg, 'width')} < legacy ${legacyTap}`);
            const legacyLong = halfH >= 36
              ? Math.min(c.h * 0.23, big ? 17 : 11)
              : Math.max(6, Math.min(halfH * 0.5, 10));
            assert.ok(num(longImg, 'width') >= legacyLong - 1e-6, `${label} lower: ${num(longImg, 'width')} < legacy ${legacyLong}`);
            if (c.kind === 'pad') {
              assert.ok(num(tapImg, 'width') <= 26.5 && num(longImg, 'width') <= 26.5, `${label}: pad long-press image capped near 26px`);
            }
            if (c.kind === 'key' && tc.entry.tap) {
              assert.ok(num(tapImg, 'width') <= 24.5 && num(longImg, 'width') <= 24.5, `${label}: key long-press titled image <= 24px`);
            }
          }
        }
      }
    }
  });

  test('monochromeImages applies SVG feColorMatrix filter to images, and noAction images always get grayscale + opacity', () => {
    const imgUrl = 'data:image/png;base64,iVBORw0KGgo=';
    const controls = [
      { id: 'pad.1', kind: 'pad', label: 'P1', x: 20, y: 20, w: 97, h: 97 },
      { id: 'pad.2', kind: 'pad', label: 'P2', x: 130, y: 20, w: 97, h: 97 },
    ];
    const findFilters = root => {
      const out = [];
      const stack = [root];
      while (stack.length) {
        const node = stack.pop();
        if (node.tag === 'filter') out.push(node);
        for (const ch of node.children ?? []) stack.push(ch);
      }
      return out;
    };

    // Monochrome ON: filter added in <defs> and applied to all <image> nodes
    const monoSvg = renderLayout(
      makeLayout(controls),
      () => ({ tap: 'クリスタ', iconImage: imgUrl }),
      { monochromeImages: true },
    );
    const monoFilters = findFilters(monoSvg);
    assert.equal(monoFilters.length, 1);
    assert.equal(monoFilters[0].getAttribute('color-interpolation-filters'), 'sRGB');
    assert.equal(monoFilters[0].children[0]?.tag, 'feColorMatrix');
    assert.equal(monoFilters[0].children[0]?.getAttribute('type'), 'saturate');
    assert.equal(monoFilters[0].children[0]?.getAttribute('values'), '0');
    const filterId = monoFilters[0].getAttribute('id');
    const monoImg = findControl(monoSvg, 'pad.1').children.find(ch => ch.tag === 'image');
    assert.equal(monoImg.getAttribute('filter'), `url(#${filterId})`);
    assert.equal(monoImg.getAttribute('opacity'), null);

    // Monochrome OFF (default): normal image has no filter, but noAction image gets SVG filter + opacity 0.45
    const colorSvg = renderLayout(makeLayout(controls), id => (id === 'pad.1'
      ? { tap: 'クリスタ', iconImage: imgUrl }
      : { tap: '無効', iconImage: imgUrl, tapNoAction: true, long: '無効長', longIconImage: imgUrl, longNoAction: true }));
    const colorFilters = findFilters(colorSvg);
    assert.equal(colorFilters.length, 1);
    const colorFilterId = colorFilters[0].getAttribute('id');
    const normalImg = findControl(colorSvg, 'pad.1').children.find(ch => ch.tag === 'image');
    assert.equal(normalImg.getAttribute('filter'), null);
    assert.equal(normalImg.getAttribute('opacity'), null);

    const noActImgs = findControl(colorSvg, 'pad.2').children.filter(ch => ch.tag === 'image');
    assert.equal(noActImgs.length, 2);
    for (const img of noActImgs) {
      assert.equal(img.getAttribute('filter'), `url(#${colorFilterId})`);
      assert.equal(img.getAttribute('opacity'), '0.45');
    }

    // Monochrome OFF with only normal images: no <filter> created at all
    const pureColorSvg = renderLayout(makeLayout([controls[0]]), () => ({ tap: 'クリスタ', iconImage: imgUrl }));
    assert.equal(findFilters(pureColorSvg).length, 0);
  });

  test('wrapTextLines handles 4 real-world examples, number+unit binding, kinsoku, orphan prevention, manual spaces, and fallback without Intl.Segmenter', () => {
    const dict = {
      カラーモードグレー: ['カラー', 'モード', 'グレー'],
      トーン: ['トーン'],
      線を1ピクセル太く: ['線', 'を', '1', 'ピクセル', '太', 'く'],
      レイヤーロックオンオフ: ['レ', 'イヤー', 'ロック', 'オン', 'オフ'],
      レイヤーロック: ['レ', 'イヤー', 'ロック'],
      オンオフ: ['オン', 'オフ'],
      '10px拡大': ['10', 'px', '拡大'],
      CmdShift保存: ['Cmd', 'Shift', '保存'],
    };
    const mockSeg = text => dict[text] ?? [...text];

    // 1) 「カラーモードグレー」: never starts a line with 「ー」
    const ex1 = wrapTextLines('カラーモードグレー', 43, 12, 4, 7, 45, { segmenter: mockSeg });
    assert.equal(ex1.truncated, false);
    assert.equal(ex1.lines.join(''), 'カラーモードグレー');
    for (const l of ex1.lines) {
      assert.ok(!l.startsWith('ー'), `line "${l}" must not start with ー`);
    }

    // 2) 「トーン」: never leaves 1 character alone on the last line
    const ex2 = wrapTextLines('トーン', 24, 12, 4, 7, 45, { segmenter: mockSeg });
    assert.equal(ex2.truncated, false);
    assert.equal(ex2.lines.join(''), 'トーン');
    if (ex2.lines.length >= 2) {
      assert.ok([...ex2.lines.at(-1)].length >= 2, 'last line must have >= 2 chars');
    } else {
      assert.deepEqual(ex2.lines, ['トーン']);
    }

    // 3) 「線を1ピクセル太く」: keeps "1" and "ピクセル" together on the same line (never splits 1|ピクセル)
    const ex3 = wrapTextLines('線を1ピクセル太く', 43, 12, 4, 7, 60, { segmenter: mockSeg });
    assert.equal(ex3.truncated, false);
    assert.equal(ex3.lines.join(''), '線を1ピクセル太く');
    assert.ok(
      ex3.lines.some(l => l.includes('1ピクセル')),
      `expected "1ピクセル" intact on one line, got ${JSON.stringify(ex3.lines)}`,
    );
    assert.ok(
      !ex3.lines.some(l => l.endsWith('1')),
      `"1" must not be stranded at end of line: ${JSON.stringify(ex3.lines)}`,
    );

    // 4) 「レイヤーロックオンオフ」: merges 1-char "レ" + "イヤー" and never splits "ロック"
    const ex4 = wrapTextLines('レイヤーロックオンオフ', 55, 12, 4, 7, 60, { segmenter: mockSeg });
    assert.equal(ex4.truncated, false);
    assert.equal(ex4.lines.join(''), 'レイヤーロックオンオフ');
    assert.ok(ex4.lines.some(l => l.includes('ロック')), `expected "ロック" intact, got ${JSON.stringify(ex4.lines)}`);
    assert.ok([...ex4.lines.at(-1)].length >= 2, `last line must not be 1 char: ${JSON.stringify(ex4.lines)}`);

    // Number+unit & ASCII runs stay intact
    const numUnit = wrapTextLines('10px拡大', 38, 12, 3, 7, 50, { segmenter: mockSeg });
    assert.ok(numUnit.lines.some(l => l.includes('10px')), `got ${JSON.stringify(numUnit.lines)}`);
    const asciiRun = wrapTextLines('CmdShift保存', 42, 12, 3, 7, 50, { segmenter: mockSeg });
    assert.ok(asciiRun.lines.some(l => l.includes('Cmd')), `got ${JSON.stringify(asciiRun.lines)}`);
    assert.ok(asciiRun.lines.some(l => l.includes('Shift')), `got ${JSON.stringify(asciiRun.lines)}`);

    // Kinsoku: no line-start forbidden chars and no line-end opening brackets
    const kinStart = wrapTextLines('保存（確定）する', 40, 12, 4, 7, 60, { segmenter: null });
    assert.equal(kinStart.truncated, false);
    for (let i = 0; i < kinStart.lines.length; i += 1) {
      const l = kinStart.lines[i];
      if (i > 0) assert.ok(!/^[ーぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮ、。，．・：；？！゛゜々）」』】〉》]/.test(l), `bad start: "${l}"`);
      if (i < kinStart.lines.length - 1) assert.ok(!/[（「『【〈《]$/.test(l), `bad end: "${l}"`);
    }

    // Manual space break: fits on 1 line -> keeps space; wraps -> breaks at space & trims
    const spOne = wrapTextLines('ペン 鉛筆', 80, 12, 3, 7, 50, { segmenter: mockSeg });
    assert.deepEqual(spOne.lines, ['ペン 鉛筆']);

    const spWrap = wrapTextLines('レイヤーロック オンオフ', 60, 12, 3, 7, 50, { segmenter: mockSeg });
    assert.deepEqual(spWrap.lines, ['レイヤーロック', 'オンオフ']);

    const fwSpWrap = wrapTextLines('レイヤーロック　オンオフ', 60, 12, 3, 7, 50, { segmenter: mockSeg });
    assert.deepEqual(fwSpWrap.lines, ['レイヤーロック', 'オンオフ']);

    // Single chunk wider than maxWidth falls back to character wrap with kinsoku
    const longWord = wrapTextLines('スーパーロングワード', 36, 12, 4, 7, 60, {
      segmenter: t => [t],
    });
    assert.equal(longWord.truncated, false);
    assert.equal(longWord.lines.join(''), 'スーパーロングワード');
    assert.ok(longWord.lines.length >= 2);
    for (let i = 1; i < longWord.lines.length; i += 1) {
      assert.ok(!longWord.lines[i].startsWith('ー'), `char wrap must still obey kinsoku: ${JSON.stringify(longWord.lines)}`);
    }

    // Fallback when Intl.Segmenter is unavailable (`segmenter: null`): still obeys kinsoku & no 1-char last line
    const noSeg = wrapTextLines('カラーモードグレー', 43, 12, 4, 7, 60, { segmenter: null });
    assert.equal(noSeg.truncated, false);
    assert.equal(noSeg.lines.join(''), 'カラーモードグレー');
    for (let i = 1; i < noSeg.lines.length; i += 1) {
      assert.ok(!noSeg.lines[i].startsWith('ー'));
    }
    if (noSeg.lines.length >= 2) {
      assert.ok([...noSeg.lines.at(-1)].length >= 2);
    }

    // Fallback path (truncated at minSize, e.g. long-press half height boxH=17) still obeys kinsoku and chunk boundaries
    const fb26 = wrapTextLines('レイヤーロックオンオフ', 26, 12, 2, 7, 17, { segmenter: mockSeg });
    assert.equal(fb26.truncated, true);
    assert.equal(fb26.lines.length, 2);
    assert.ok(!/^[ーぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮ]/.test(fb26.lines[1]), `fb26 bad start: ${JSON.stringify(fb26.lines)}`);

    const fb38 = wrapTextLines('レイヤーロックオンオフ', 38, 12, 2, 7, 17, { segmenter: mockSeg });
    assert.equal(fb38.truncated, true);
    assert.deepEqual(fb38.lines, ['レイヤー', 'ロック…']);

    const fb42 = wrapTextLines('レイヤーロックオンオフ', 42, 12, 2, 7, 17, { segmenter: mockSeg });
    assert.equal(fb42.truncated, true);
    assert.deepEqual(fb42.lines, ['レイヤー', 'ロックオン…']);
  });

  test('big pad wraps カラーモードグレー into 3 lines at >= 9pt while cheatsheet header keeps 1-line threshold', () => {
    // 1) SMC-PAD big pad (both text-only and with line icon): カラーモードグレー renders in 3 lines at >= 9pt
    for (const entry of [
      { tap: 'カラーモードグレー' },
      { tap: 'カラーモードグレー', icon: 'brush' },
    ]) {
      const svg = renderLayout(smcLayout, k => (k === 'pad.1' ? entry : null), { wrapLongText: true });
      const g = findControl(svg, 'pad.1');
      const texts = findAssignTexts(g);
      assert.equal(texts.length, 3, `expected 3 lines on big pad, got ${texts.map(t => t.textContent).join('|')}`);
      assert.equal(texts.map(t => t.textContent).join(''), 'カラーモードグレー');
      assert.ok(num(texts[0], 'font-size') >= 9, `expected >= 9pt, got ${num(texts[0], 'font-size')}`);
    }

    // 2) Cheatsheet header call (without proportionalOneLineMin) keeps the d204ed1 1-line result
    const hdr = wrapTextLines('クリップスタジオペイント', 360, 52, 2, 28);
    assert.deepEqual(hdr.lines, ['クリップスタジオペイント']);
    assert.equal(hdr.size, 30);
    assert.equal(hdr.truncated, false);
  });

  test('resolveHighlightRange, adjustHighlightRange, and resolveHighlightStyle handle ranges, edits, brackets, and monochrome', () => {
    // 1) Explicit code-point range validation; brackets are plain characters
    assert.deepEqual(resolveHighlightRange('レイヤーモードモノクロ', 7, 11, '#000000'), { start: 7, end: 11 });
    assert.deepEqual(resolveHighlightRange('[テスト]', 0, 5, '#FF8800'), { start: 0, end: 5 });
    assert.equal(resolveHighlightRange('レイヤーモード[モノクロ]', null, null, '#000000'), null);
    assert.equal(resolveHighlightRange('あいう', 2, 2, '#FF8800'), null);
    assert.equal(resolveHighlightRange('あいう', 3, 1, '#FF8800'), null);
    assert.equal(resolveHighlightRange('あいう', 0, 4, '#FF8800'), null);
    assert.equal(resolveHighlightRange('あいう', -1, 2, '#FF8800'), null);
    assert.equal(resolveHighlightRange('あいう', 0, 2, null), null);

    // 2) Range tracking when editing the title
    const r = { start: 7, end: 10 }; // 'カラー' in 'レイヤーモードカラー'
    // Edit before range -> shift
    assert.deepEqual(adjustHighlightRange('レイヤーモードカラー', '新レイヤーモードカラー', r), { start: 8, end: 11 });
    assert.deepEqual(adjustHighlightRange('レイヤーモードカラー', 'モードカラー', r), { start: 3, end: 6 });
    // Edit inside range -> expand / shrink
    assert.deepEqual(adjustHighlightRange('レイヤーモードカラー', 'レイヤーモードカ1ラー', r), { start: 7, end: 11 });
    assert.deepEqual(adjustHighlightRange('レイヤーモードカラー', 'レイヤーモードカラ', r), { start: 7, end: 9 });
    // Edit after range -> unchanged
    assert.deepEqual(adjustHighlightRange('レイヤーモードカラー', 'レイヤーモードカラー2', r), { start: 7, end: 10 });
    // Deleting all highlighted characters -> null
    assert.equal(adjustHighlightRange('レイヤーモードカラー', 'レイヤーモード', r), null);
    assert.equal(adjustHighlightRange('レイヤーモードカラー', '', r), null);
    // Partial boundary overlaps
    assert.deepEqual(adjustHighlightRange('レイヤーモードカラー', 'レイヤーラー', r), { start: 4, end: 6 });
    // Surrogate-pair emoji (1 code point, 2 UTF-16 code units)
    assert.deepEqual(adjustHighlightRange('色カラー', '🎨色カラー', { start: 1, end: 4 }), { start: 2, end: 5 });
    assert.equal(utf16ToCodePointOffset('🎨色カラー', 2), 1);

    // 3) Auto contrast in color vs monochrome mode (text is always auto, no bold)
    assert.equal(autoHighlightTextColor('#000000'), '#FFFFFF');
    assert.equal(autoHighlightTextColor('#FFFFFF'), '#000000');
    assert.equal(hexToGrayscale('#FF8800'), '#979797');

    const colorAuto = resolveHighlightStyle({ bg: '#FF8800', monochrome: false });
    assert.deepEqual(colorAuto, { bg: '#FF8800', text: '#000000', border: null });

    // Surface contrast border: added only when band color is close to surface (< 1.5:1)
    assert.equal(resolveHighlightStyle({ bg: '#000000', surfaceBg: '#050505' }).border, '#A0A0A0');
    assert.equal(resolveHighlightStyle({ bg: '#000000', surfaceBg: '#2B2930' }).border, '#A0A0A0');
    assert.equal(resolveHighlightStyle({ bg: '#808080', surfaceBg: '#050505' }).border, null);
    assert.equal(resolveHighlightStyle({ bg: '#FF8800', surfaceBg: '#050505' }).border, null);
    assert.equal(resolveHighlightStyle({ bg: '#FFFFFF', surfaceBg: '#FFFFFF' }).border, '#999999');
    assert.equal(resolveHighlightStyle({ bg: '#F0F0F0', surfaceBg: '#FFFFFF' }).border, '#999999');
    assert.equal(resolveHighlightStyle({ bg: '#000000', surfaceBg: '#FFFFFF' }).border, null);
    assert.equal(resolveHighlightStyle({ bg: '#808080', surfaceBg: '#FFFFFF' }).border, null);

    // Monochrome converts bg to grayscale and picks auto contrast text
    const monoOrange = resolveHighlightStyle({ bg: '#FF8800', monochrome: true });
    assert.deepEqual(monoOrange, { bg: '#979797', text: '#000000', border: null });
    const monoBlack = resolveHighlightStyle({ bg: '#000000', monochrome: true });
    assert.deepEqual(monoBlack, { bg: '#000000', text: '#FFFFFF', border: null });
  });

  test('wrapTextLines prioritizes breaking before highlight and splits oversized highlight across lines', () => {
    const wrapped = wrapTextLines('レイヤーモードモノクロ', 55, 12, 3, 7, 60, {
      proportionalOneLineMin: true,
      highlightRange: { start: 7, end: 11 },
    });
    assert.equal(wrapped.truncated, false);
    assert.equal(wrapped.lines.join(''), 'レイヤーモードモノクロ');
    // The highlighted chunk "モノクロ" stays intact on its own line
    const hlLineIdx = wrapped.hlSpans.findIndex(Boolean);
    assert.ok(hlLineIdx >= 0);
    const span = wrapped.hlSpans[hlLineIdx];
    assert.equal([...wrapped.lines[hlLineIdx]].slice(span.start, span.end).join(''), 'モノクロ');

    // Oversized highlight span wider than line splits across lines, with a span on each covered line
    const split = wrapTextLines('前スーパーロングハイライト', 36, 12, 4, 7, 80, {
      proportionalOneLineMin: true,
      highlightRange: { start: 1, end: 13 },
    });
    assert.equal(split.truncated, false);
    assert.equal(split.lines.join(''), '前スーパーロングハイライト');
    const coveredLines = split.hlSpans.filter(Boolean).length;
    assert.ok(coveredLines >= 2, `oversized highlight should span >= 2 lines, got ${coveredLines}`);
  });

  test('label highlights render cleanly for the 3 real examples and treat [ ] as literal text', () => {
    const cases = [
      { plain: 'レイヤーモードモノクロ', bg: '#000000', start: 7, end: 11, hl: 'モノクロ' },
      { plain: 'レイヤーモードグレー', bg: '#808080', start: 7, end: 10, hl: 'グレー' },
      { plain: 'レイヤーモードカラー', bg: '#FF8800', start: 7, end: 10, hl: 'カラー' },
    ];
    const key54 = fm1Layout.controls.find(c => c.id === 'key.54');
    const pad1 = smcLayout.controls.find(c => c.id === 'pad.1');

    for (const tc of cases) {
      const scenarios = [
        { wrapLongText: true, entry: { tap: tc.plain, highlight: tc.bg, highlightBold: true, highlightStart: tc.start, highlightEnd: tc.end }, minRects: 1 },
        { wrapLongText: true, entry: { tap: tc.plain, icon: 'layers', highlight: tc.bg, highlightStart: tc.start, highlightEnd: tc.end }, minRects: 1 },
        {
          wrapLongText: true,
          entry: {
            tap: tc.plain,
            long: tc.plain,
            highlight: tc.bg,
            highlightStart: tc.start,
            highlightEnd: tc.end,
            longHighlight: tc.bg,
            longHighlightText: '#FFFFFF',
            longHighlightStart: tc.start,
            longHighlightEnd: tc.end,
          },
          minRects: 2,
        },
        { wrapLongText: false, entry: { tap: tc.plain, highlight: tc.bg, highlightBold: true, highlightStart: tc.start, highlightEnd: tc.end }, minRects: 1 },
        { wrapLongText: false, entry: { tap: tc.plain, icon: 'layers', highlight: tc.bg, highlightStart: tc.start, highlightEnd: tc.end }, minRects: 1 },
        {
          wrapLongText: false,
          entry: {
            tap: tc.hl,
            long: tc.hl,
            highlight: tc.bg,
            highlightStart: 0,
            highlightEnd: [...tc.hl].length,
            longHighlight: tc.bg,
            longHighlightStart: 0,
            longHighlightEnd: [...tc.hl].length,
          },
          minRects: 2,
        },
      ];
      for (const { wrapLongText, entry, minRects } of scenarios) {
        const svg = renderLayout(fm1Layout, k => (k === 'key.54' ? entry : null), { wrapLongText });
        const g = findControl(svg, 'key.54');
        const texts = findAssignTexts(g);
        assert.ok(texts.length >= 1);
        const hlBgs = g.children.filter(e => e.tag === 'rect' && hasClass(e, 'assign-hl-bg'));
        assert.ok(hlBgs.length >= minRects, `missing highlight rect for ${tc.plain} (wrap=${wrapLongText})`);
        for (const rect of hlBgs) {
          assert.equal(rect.getAttribute('fill'), tc.bg);
          const rx = num(rect, 'x');
          const rw = num(rect, 'width');
          assert.ok(rx >= key54.x - 0.5 && rx + rw <= key54.x + key54.w + 0.5, `highlight rect out of key.54 bounds`);
        }
      }

      // SMC-PAD big pad
      const padSvg = renderLayout(
        smcLayout,
        k => (k === 'pad.1' ? { tap: tc.plain, highlight: tc.bg, highlightStart: tc.start, highlightEnd: tc.end } : null),
        { wrapLongText: true },
      );
      const padG = findControl(padSvg, 'pad.1');
      const padTexts = findAssignTexts(padG);
      assert.equal(padTexts.map(t => t.textContent).join(''), tc.plain);
      const padHlText = padTexts.find(t => (t.getAttribute('class') ?? '').includes('assign-hl-text'));
      assert.ok(padHlText);
      assert.equal(padHlText.textContent, tc.hl);
      assert.ok(!(padHlText.getAttribute('style') ?? '').includes('font-weight'));
      const padHlBg = padG.children.find(e => e.tag === 'rect' && hasClass(e, 'assign-hl-bg'));
      assert.ok(padHlBg);
      assert.ok(num(padHlBg, 'x') >= pad1.x && num(padHlBg, 'x') + num(padHlBg, 'width') <= pad1.x + pad1.w);
      if (tc.bg === '#000000') {
        assert.equal(padHlBg.getAttribute('stroke'), '#A0A0A0', 'black band on dark screen pad gets light border');
        assert.equal(padHlBg.getAttribute('stroke-width'), '0.7');
      } else {
        assert.equal(padHlBg.getAttribute('stroke'), null, `${tc.bg} band on dark screen pad needs no border`);
      }
    }

    // Brackets [ ] are always literal characters (even if a highlight colour is set without range)
    for (const entry of [{ tap: '[テスト]' }, { tap: '[テスト]', highlight: '#FF8800' }]) {
      const literalSvg = renderLayout(smcLayout, k => (k === 'pad.1' ? entry : null), { wrapLongText: true });
      const literalG = findControl(literalSvg, 'pad.1');
      assert.equal(findAssignTexts(literalG).map(t => t.textContent).join(''), '[テスト]');
      assert.equal(literalG.children.filter(e => e.tag === 'rect' && hasClass(e, 'assign-hl-bg')).length, 0);
    }
  });

  test('task 58: highlight text is white when contrast against white >= 3.0, else black', () => {
    assert.equal(autoHighlightTextColor('#E63B7A'), '#FFFFFF');
    for (const bg of ['#F4A4C0', '#D6D6D6', '#FF8A3D', '#FFE066', '#5BC0EB']) {
      assert.equal(autoHighlightTextColor(bg), '#000000', bg);
    }
  });

  test('task 58 (4-e): trimming leading and trailing spaces keeps a select-all highlight', () => {
    // adjustHighlightRange (single edit span) lost this range; the trim remap keeps it.
    assert.equal(adjustHighlightRange(' あいう ', 'あいう', { start: 0, end: 5 }), null);
    assert.deepEqual(remapHighlightRangeForTrim(' あいう ', { start: 0, end: 5 }), { start: 0, end: 3 });
    assert.deepEqual(remapHighlightRangeForTrim('  あいう', { start: 0, end: 5 }), { start: 0, end: 3 });
    assert.deepEqual(remapHighlightRangeForTrim(' あいう ', { start: 2, end: 3 }), { start: 1, end: 2 });
    assert.equal(remapHighlightRangeForTrim('  あいう', { start: 0, end: 2 }), null);
    assert.equal(remapHighlightRangeForTrim('   ', { start: 0, end: 3 }), null);
  });

  test('the MASTER knob has nothing to set, and is drawn like the controls that have not', () => {
    const g = findControl(renderLayout(fm1Layout, () => ({ tap: 'A' })), 'knob.MASTER');
    assert.ok(hasClass(g, 'inactive'));
    assert.equal(findAssignTexts(g).length, 0);
  });

  test('the MASTER knob is drawn as it is turned once it can be used', () => {
    const pointer = turn => findControl(renderLayout(fm1Layout, () => null, { knob: { turn } }), 'knob.MASTER');
    assert.ok(!hasClass(pointer(63), 'inactive'));
    const angle = turn => pointer(turn).children.find(c => hasClass(c, 'master')).getAttribute('transform').match(/rotate\((\S+)/)[1];
    assert.deepEqual([0, 14, 63, 112, 127, null].map(angle), ['-142', '-90', '0', '90', '142', '0']);
  });

  test('what the MASTER knob sets stands under it in two lines, dashes while it sets nothing', () => {
    const lines = options => findAssignTexts(findControl(renderLayout(fm1Layout, () => null, options), 'knob.MASTER')).map(t => t.textContent);
    assert.deepEqual(lines({ knob: { turn: 0, sets: ['A', 'B'] } }), ['A', 'B']);
    assert.deepEqual(lines({ knob: { turn: 0, sets: null } }), ['—', '—']);
    assert.deepEqual(lines({}), []);
  });

  test('task 70: knobs omit side triangle arrows while keeping CW/CCW label lines', () => {
    const knob = fm1Layout.controls.find(c => c.kind === 'knob' && !c.inactive);
    assert.ok(knob);
    const svg = renderLayout(fm1Layout, k => {
      if (k === `${knob.id}:cw`) return { tap: '拡大' };
      if (k === `${knob.id}:ccw`) return { tap: '縮小' };
      return null;
    });
    const knobEl = findControl(svg, knob.id);
    assert.ok(knobEl);
    const arrows = knobEl.children.filter(c => hasClass(c, 'arrow'));
    assert.equal(arrows.length, 0, 'knob should not render .arrow triangles');
    const texts = findAssignTexts(knobEl).map(t => t.textContent);
    assert.ok(texts.some(t => t.includes('↻') && t.includes('拡大')));
    assert.ok(texts.some(t => t.includes('↺') && t.includes('縮小')));
  });
});

test('a very long text is wrapped quickly and cut with an ellipsis', () => {
  const started = performance.now();
  const out = wrapTextLines('いつもお世話になっております。'.repeat(700), 120, 14, 4, 7, 60);
  assert.ok(performance.now() - started < 500);
  assert.equal(out.truncated, true);
  assert.ok(out.lines.length <= 4 && out.lines.at(-1).endsWith('…'));
});

describe('largeText: names on the device drawing', () => {
  let prevDocument;
  before(() => { prevDocument = globalThis.document; globalThis.document = fakeDocument; });
  after(() => { globalThis.document = prevDocument; });

  const texts = (control, entry, options) => {
    const g = findControl(renderLayout(makeLayout([control]), () => entry, { largeIcons: true, ...options }), control.id);
    return g.children.filter(c => c.tag === 'text' && hasClass(c, 'assign'))
      .map(c => ({ text: c.textContent, size: Number(c.getAttribute('font-size')), long: hasClass(c, 'long') }));
  };
  const key = { id: 'k', kind: 'key', x: 0, y: 0, w: 50, h: 102, r: 25, label: '1' };
  const low = { id: 'b', kind: 'button', x: 0, y: 0, w: 64, h: 30, label: 'B' };

  test('both halves of a split key take more lines to be larger', () => {
    const entry = { tap: '⬆線1px', long: '⬇線1px' };
    const before = texts(key, entry, {});
    const after = texts(key, entry, { largeText: true });
    assert.deepEqual(after.map(t => t.text), ['⬆線', '1px', '⬇線', '1px']);
    assert.ok(Math.min(...after.map(t => t.size)) > Math.max(...before.map(t => t.size)));
    assert.deepEqual(after.map(t => t.long), [false, false, true, true]);
  });

  test('a name is broken after a _ and never cut inside a word that fits', () => {
    const lines = texts(key, { tap: 'レイヤカラー_リセット', icon: 'layers' }, { largeText: true });
    assert.deepEqual(lines.map(t => t.text), ['レイヤ', 'カラー_', 'リセット']);
  });

  test('a low button with an icon keeps its one line as large as before', () => {
    const entry = { tap: '太く', icon: 'pencil' };
    assert.deepEqual(texts(low, entry, { largeText: true }), texts(low, entry, {}));
  });

  test('the icons of the keys, and the names below them, start at the same height', () => {
    const starts = ['Enter', 'グレー⇔トーン', 'レイヤカラー_リセット'].map(tap => {
      const g = findControl(renderLayout(makeLayout([key]), () => ({ tap, icon: 'layers' }), { largeIcons: true, largeText: true }), 'k');
      const icon = findIcon(g), first = findAssignTexts(g)[0];
      const below = num(first, 'y') - Number(first.getAttribute('font-size')) * 0.59 - num(icon, 'y') - num(icon, 'height');
      return { icon: num(icon, 'y'), below };
    });
    for (const s of starts) {
      assertClose(s.icon, starts[0].icon);
      assertClose(s.below, 2, 0.01);
    }
  });

  test('a name near the round end of a key keeps off it', () => {
    const g = findControl(renderLayout(makeLayout([key]), () => ({ tap: 'トーン領域表示', icon: 'grip', long: 'トーンずらす', longIcon: 'grip' }), { largeIcons: true, largeText: true }), 'k');
    for (const line of findAssignTexts(g)) {
      const size = Number(line.getAttribute('font-size'));
      const nearest = Math.min(num(line, 'y'), key.h - num(line, 'y')) - size * 0.42;
      const into = Math.max(0, key.r - nearest);
      assert.ok(textWidth(line.textContent, size) / 2 < Math.sqrt(key.r ** 2 - into ** 2), line.textContent);
    }
  });

  test('on a large pad a name has a largest size', () => {
    const pad = { id: 'p', kind: 'pad', x: 0, y: 0, w: 97, h: 97, label: 'Pad 1' };
    for (const entry of [{ tap: '⮕線1px' }, { tap: '太く', icon: 'pencil' }, { tap: '上', long: '下' }]) {
      for (const line of texts(pad, entry, { largeText: true })) assert.equal(line.size, 17, line.text);
    }
  });

  test('a very long name stays inside, on four lines at most', () => {
    const lines = texts(key, { tap: 'とても長い名前'.repeat(40) }, { largeText: true });
    assert.ok(lines.length <= 4 && lines.at(-1).text.endsWith('…'));
    for (const line of lines) assert.ok(textWidth(line.text, line.size) <= key.w - 6);
  });

  test('without the name of a knob its actions are larger, and stay within their room', () => {
    const knob = { id: 'k', kind: 'knob', label: 'KNOB1', x: 100, y: 100, r: 20 };
    const texts = (names, options) => {
      const svg = renderLayout({ id: 'fm1', name: 'x', width: 200, height: 200, shapes: [], controls: [knob] }, k => names[k.slice(2)] ?? null, options);
      return findControl(svg, 'k').children.filter(e => e.tag === 'text').map(e => [e.textContent, Number(e.getAttribute('font-size')) || null]);
    };
    const names = { cw: '拡大', ccw: '縮小' };
    assert.deepEqual(texts(names), [['KNOB1', null], ['↻ 拡大', 11], ['↺ 縮小', 11]]);
    assert.deepEqual(texts(names, { knobNames: false }), [['↻ 拡大', 15], ['↺ 縮小', 15]]);
    assert.deepEqual(texts({}, { knobNames: false }), []);
    assert.deepEqual(texts({ ccw: '縮小' }, { knobNames: false }), [['↺ 縮小', 15]]);
    const [[, a], [, b]] = texts({ cw: 'ブラシ大きく', ccw: '小' }, { knobNames: false });
    assert.ok(a < 15 && a >= 9 && b === 15); // a long name does not make the other small
    assert.ok(textWidth('↻ ブラシ大きく', a) <= KNOB_ACTIONS.width);
  });
});
