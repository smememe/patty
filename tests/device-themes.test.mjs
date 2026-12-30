// node --test tests/device-themes.test.mjs
import { describe, test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  DEFAULT_DEVICE_COLOR,
  DEVICE_THEMES,
  darkenHex,
  deviceThemesForLayout,
  resolveDeviceTheme,
} from '../src/js/device-themes.js';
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
    this.style = {
      props: new Map(),
      setProperty(k, v) { this.props.set(k, String(v)); },
      getPropertyValue(k) { return this.props.get(k) ?? ''; },
    };
    this.classList = {
      add: (...names) => {
        const cur = new Set((this.attrs.get('class') ?? '').split(/\s+/).filter(Boolean));
        for (const n of names) if (n) cur.add(n);
        this.attrs.set('class', [...cur].join(' '));
      },
    };
  }
  setAttribute(k, v) { this.attrs.set(k, String(v)); }
  getAttribute(k) { return this.attrs.has(k) ? this.attrs.get(k) : null; }
  append(...nodes) { this.children.push(...nodes); }
  prepend(...nodes) { this.children.unshift(...nodes); }
}

describe('device themes (task 56)', () => {
  test('defines 8 FM-1 themes and 3 SMC-PAD themes with exact defaults, slab darkening, and fallback', () => {
    assert.equal(DEVICE_THEMES.fm1.length, 8);
    assert.equal(DEVICE_THEMES['smc-pad-pocket'].length, 3);
    assert.equal(DEFAULT_DEVICE_COLOR.fm1, 'orange-orange');
    assert.equal(DEFAULT_DEVICE_COLOR['smc-pad-pocket'], 'white-white');

    // Missing or unknown colour ID falls back to layout default
    assert.equal(resolveDeviceTheme('fm1', null).id, 'orange-orange');
    assert.equal(resolveDeviceTheme('fm1', 'no-such-color').id, 'orange-orange');
    assert.equal(resolveDeviceTheme('smc-pad-pocket', undefined).id, 'white-white');
    assert.equal(resolveDeviceTheme('smc-pad-pocket', 'bogus').id, 'white-white');
    assert.equal(resolveDeviceTheme('unknown-layout', 'white-white'), null);

    // Slab darkening formulas & task 59 colours
    const oo = resolveDeviceTheme('fm1', 'orange-orange');
    assert.equal(oo.bodyDepth, 14);
    assert.equal(oo.keyDepth, 4);
    assert.equal(oo.key, '#FF9965');
    assert.equal(oo.bodySide, darkenHex('#FF6A2B', 0.78));
    assert.equal(oo.assignedSide, darkenHex('#FF8A3D', 0.46));
    assert.equal(oo.offSide, darkenHex('#EE9A78', 0.6));
    assert.equal(oo.knob, '#57514E');
    assert.equal(oo.knobSide, '#35302E');
    assert.equal(oo.splitLine, 'rgba(74, 27, 6, 0.35)');
    assert.equal(oo.hoverOpacity, 0.8);

    const pp = resolveDeviceTheme('fm1', 'pink-purple');
    assert.equal(pp.panel, '#A470D5');
    assert.equal(pp.key, '#CE9FED');
    assert.equal(pp.at, '#32104B');
    assert.equal(pp.assignedSide, darkenHex('#B463F2', 0.46));
    assert.equal(pp.splitLine, 'rgba(50, 16, 75, 0.35)');
    assert.equal(pp.bodySelectRing, '#A470D5');
    assert.equal(pp.hoverOpacity, 0.45);

    const wp = resolveDeviceTheme('fm1', 'white-purple');
    assert.equal(wp.panel, '#A470D5');
    assert.equal(wp.key, '#CE9FED');
    assert.equal(wp.at, '#32104B');
    assert.equal(wp.assignedSide, darkenHex('#B463F2', 0.46));
    assert.equal(wp.bodySelectRing, '#A470D5');

    const wm = resolveDeviceTheme('fm1', 'white-mint');
    assert.equal(wm.panel, '#3FC79A');
    assert.equal(wm.key, '#7CE3BF');
    assert.equal(wm.assignedSide, '#3E6457');
    assert.equal(wm.off, '#8FD0B8');
    assert.equal(wm.offSide, darkenHex('#8FD0B8', 0.6));
    assert.equal(wm.bodySelectRing, '#3FC79A');

    const bm = resolveDeviceTheme('fm1', 'black-mint');
    assert.equal(bm.panel, '#3FC79A');
    assert.equal(bm.key, '#7CE3BF');
    assert.equal(bm.assignedSide, '#3E6457');
    assert.equal(bm.off, '#8FD0B8');
    assert.equal(bm.offSide, darkenHex('#8FD0B8', 0.6));
    assert.equal(bm.bodySelectRing, '#FFFFFF');

    const wb = resolveDeviceTheme('fm1', 'white-black');
    assert.equal(wb.panel, '#6A625E');
    assert.equal(wb.off, '#857E78');
    assert.equal(wb.offSide, darkenHex('#857E78', 0.6));
    assert.equal(wb.bodySelectRing, '#8A827C');
    assert.equal(wb.bodyUnassignedSelectRing, '#3A2E24');
    assert.equal(pp.bodySelectRing, pp.panel);
    assert.equal(wp.bodySelectRing, wp.panel);
    assert.equal(wm.bodySelectRing, wm.panel);
    const wbl = resolveDeviceTheme('fm1', 'white-blue');
    assert.equal(wbl.key, '#7C99BB');
    assert.equal(wbl.off, '#9AACBA');
    assert.equal(wbl.bodySelectRing, '#4C7090');
    assert.equal(oo.bodySelectRing, '#FFFFFF');

    // SMC-PAD white-white & black-white overrides (task 59)
    const sww = resolveDeviceTheme('smc-pad-pocket', 'white-white');
    assert.equal(sww.bodyDepth, 18);
    assert.equal(sww.bodyBevelWidth, 8.4);
    assert.deepEqual(sww.bodyFaces, { top: '#F7F4EF', right: '#EEE9E3', bottom: '#E7E3DB', left: '#F2EEE9' });
    assert.equal(sww.bodySide, '#D4D0C8');
    assert.equal(sww.keyDepth, 7);
    assert.equal(sww.padRadius, 10);
    assert.equal(sww.body, '#FDFDFA');
    assert.equal(sww.key, '#FFFFFE');
    assert.equal(sww.assignedBorder, '#D4CFC6');
    assert.equal(sww.assignedSide, '#C4C0B8');
    assert.equal(sww.off, '#E2E6EA');
    assert.equal(sww.offSide, '#B5BBC1');
    assert.equal(sww.selectRing, '#8A827C');
    assert.deepEqual(sww.padGrid, { x0: 52.5, y0: 52.5, w: 107.25, h: 107.625, gap: 14 });

    const sbw = resolveDeviceTheme('smc-pad-pocket', 'black-white');
    assert.equal(sbw.off, '#E2E6EA');
    assert.equal(sbw.offSide, '#B5BBC1');
    assert.equal(sbw.selectRing, '#7FD3EE');

    const sbb = resolveDeviceTheme('smc-pad-pocket', 'black-black');
    assert.equal(sbb.selectRing, '#FFFFFF');
  });

  test('renderLayout applies themed slab geometry and SMC pad radius 10 only when deviceTheme is passed', () => {
    const prevDoc = globalThis.document;
    globalThis.document = { createElementNS: (ns, tag) => new FakeElement(ns, tag) };
    try {
      // Unthemed (print / cheatsheet / seal): SMC pad keeps layout JSON rx=4 & 97x97, no slab or select rings
      const plain = renderLayout(smcLayout, k => (k === 'pad.1' ? { tap: '保存', long: '別名' } : null));
      assert.equal(plain.getAttribute('viewBox'), `14 14 ${smcLayout.width - 28} ${smcLayout.height - 28}`);
      const plainPad = plain.children.find(c => c.tag === 'g' && c.getAttribute('data-control') === 'pad.1');
      assert.equal(plainPad.children.find(c => c.getAttribute('class') === 'face').getAttribute('rx'), '4');
      assert.equal(plainPad.children.find(c => c.getAttribute('class') === 'face').getAttribute('width'), '97');
      assert.equal(plainPad.children.find(c => c.getAttribute('class') === 'face-side'), undefined);

      // Themed (screen): viewBox extended by bodyDepth, pad 107.25x107.625 & rx=10, single-line select ring in top layer
      const theme = resolveDeviceTheme('smc-pad-pocket', 'white-white');
      const themed = renderLayout(smcLayout, k => (k === 'pad.1' ? { tap: '保存', long: '別名' } : null), { deviceTheme: theme });
      assert.equal(themed.getAttribute('viewBox'), `14 14 ${smcLayout.width - 28} ${smcLayout.height - 28 + 18}`);
      assert.ok(themed.children.some(c => c.getAttribute('class') === 'shape-side body-side'));
      assert.ok(themed.children.some(c => c.getAttribute('class') === 'shape body-bevel'));
      const pad = themed.children.find(c => c.tag === 'g' && c.getAttribute('data-control') === 'pad.1');
      const padFace = pad.children.find(c => c.getAttribute('class') === 'face');
      assert.equal(padFace.getAttribute('rx'), '10');
      assert.equal(padFace.getAttribute('width'), '107.25');
      assert.equal(padFace.getAttribute('height'), '107.625');
      const pad13 = themed.children.find(c => c.tag === 'g' && c.getAttribute('data-control') === 'pad.13');
      const pad13Face = pad13.children.find(c => c.getAttribute('class') === 'face');
      assert.equal(pad13Face.getAttribute('x'), '52.5');
      assert.equal(pad13Face.getAttribute('y'), '52.5');
      assert.equal(pad.children.find(c => c.getAttribute('class') === 'face-side').getAttribute('rx'), '10');
      assert.equal(pad.children.find(c => c.getAttribute('class') === 'face-border').getAttribute('rx'), '10');
      const ringLayer = themed.children[themed.children.length - 1];
      assert.equal(ringLayer.getAttribute('class'), 'select-ring-layer');
      const padRing = ringLayer.children.find(c => c.getAttribute('data-ring-for') === 'pad.1');
      assert.equal(padRing.getAttribute('class'), 'select-ring on-pad');
      assert.equal(padRing.getAttribute('rx'), '10');
      assert.equal(padRing.getAttribute('width'), '107.25');
      const defs = themed.children.find(c => c.tag === 'defs');
      const clipRect = defs.children[0].children[0];
      assert.equal(clipRect.getAttribute('rx'), '10');

      // FM-1 themed: all 8 themes render without error, keys and OCT use on-panel ring & knobs use on-body ring
      for (const t of deviceThemesForLayout('fm1')) {
        const svg = renderLayout(fm1Layout, k => (k === 'key.54' ? { tap: 'ペン' } : null), { deviceTheme: t });
        assert.equal(svg.style.getPropertyValue('--dev-body'), t.body);
        assert.equal(svg.style.getPropertyValue('--dev-hover-opacity'), String(t.hoverOpacity));
        assert.ok(svg.children.some(c => c.getAttribute('class') === 'shape-side body-side'));
        const fm1RingLayer = svg.children[svg.children.length - 1];
        assert.equal(fm1RingLayer.getAttribute('class'), 'select-ring-layer');
        const keyRing = fm1RingLayer.children.find(c => c.getAttribute('data-ring-for') === 'key.54');
        assert.equal(keyRing.getAttribute('class'), 'select-ring on-panel');
        const key54 = fm1Layout.controls.find(c => c.id === 'key.54');
        assert.ok(Math.abs(Number(keyRing.getAttribute('x')) - (key54.x - 1.7)) < 1e-6);
        assert.ok(Math.abs(Number(keyRing.getAttribute('height')) - (key54.h + 3.4)) < 1e-6);
        const octRing = fm1RingLayer.children.find(c => c.getAttribute('data-ring-for') === 'btn.OCT+');
        assert.equal(octRing.getAttribute('class'), 'select-ring on-panel');
        const svgAssignedOct = renderLayout(fm1Layout, k => (k === 'btn.OCT+' ? { tap: '拡大' } : null), { deviceTheme: t });
        const assignedOctRing = svgAssignedOct.children[svgAssignedOct.children.length - 1].children.find(c => c.getAttribute('data-ring-for') === 'btn.OCT+');
        assert.equal(assignedOctRing.getAttribute('class'), 'select-ring on-panel');
        const knobRing = fm1RingLayer.children.find(c => c.getAttribute('data-ring-for') === 'knob.SELECT');
        assert.equal(knobRing.tag, 'circle');
        assert.equal(knobRing.getAttribute('class'), 'select-ring on-body');
        const knobSel = fm1Layout.controls.find(c => c.id === 'knob.SELECT');
        assert.ok(Math.abs(Number(knobRing.getAttribute('r')) - (knobSel.r + 1.7)) < 1e-6);
        // MASTER knob keeps its label but omits 'MIDIなし' (task 60)
        const masterG = svg.children.find(c => c.tag === 'g' && c.getAttribute('data-control') === 'knob.MASTER');
        const masterTexts = masterG.children.filter(c => c.tag === 'text').map(c => c.textContent);
        assert.ok(masterTexts.includes('MASTER'));
        assert.ok(!masterTexts.includes('MIDIなし'));
      }
    } finally {
      if (prevDoc === undefined) delete globalThis.document;
      else globalThis.document = prevDoc;
    }
  });

  test('the colour of a taken button can be read and stands apart from the other buttons', () => {
    const luminance = hex => {
      const [r, g, b] = [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16) / 255)
        .map(v => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
      return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    };
    const contrast = (a, b) => (Math.max(luminance(a), luminance(b)) + 0.05) / (Math.min(luminance(a), luminance(b)) + 0.05);
    for (const theme of Object.values(DEVICE_THEMES).flat()) {
      assert.ok(contrast(theme.takenInk, theme.taken) >= 4.5, `${theme.id}: text`);
      assert.ok(contrast(theme.off, theme.taken) >= 2, `${theme.id}: the side that is not taken`);
      assert.ok(contrast(theme.key, theme.taken) >= 1.3, `${theme.id}: the other buttons`);
    }
  });
});
