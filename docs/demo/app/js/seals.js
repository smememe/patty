// Builds actual-size (1:1 mm) printable sticker/seal sheets for supported devices.
// Pure layout math is separated from SVG DOM assembly for unit testing.

import { EXPORT_DPI, sanitizeFilePart } from './cheatsheet.js?v=c09bd06f';
import { renderLayout } from './render.js?v=c09bd06f';
import { tr } from './i18n.js?v=c09bd06f';

const SVG_NS = 'http://www.w3.org/2000/svg';
const FONT_STACK = 'system-ui, -apple-system, "Hiragino Sans", "Yu Gothic UI", "Meiryo", sans-serif';

export const SEAL_PAPER_SIZES = [
  { id: 'a4', label: 'A4', widthMm: 210, heightMm: 297 },
  { id: 'postcard', label: tr('はがき'), widthMm: 100, heightMm: 148 },
];

export const DEFAULT_SEAL_PAPER = 'a4';

export const SEAL_SHAPES = [
  { id: 'round', label: tr('ボタン形状') },
  { id: 'rect', label: tr('四角') },
];

export const DEFAULT_SEAL_SHAPE = 'round';

/** Margin on every edge (mm); common inkjet and laser printers leave 3 to 5 mm unprinted. */
export const SEAL_MARGIN_MM = 5;
/** Minimum gap between adjacent seals in millimetres. */
export const SEAL_GAP_MM = 2;
/** Extra vertical gap between distinct control groups on the same device. */
export const SEAL_GROUP_GAP_MM = 3;
/** Extra vertical gap between devices on the same page, added to the seal gap. */
export const SEAL_DEVICE_GAP_MM = 5;
export const SEAL_POSTCARD_DEVICE_GAP_MM = 1;
/** Trims 0.1mm from printed SVG height so rounding never spills an extra blank page. */
export const SEAL_PRINT_HEIGHT_TRIM_MM = 0.1;

const SEAL_LAYOUT_SPECS = {
  'smc-pad-pocket': {
    groupOrder: ['pad'],
    resolve(control) {
      if (control?.kind === 'pad') {
        return {
          group: 'pad',
          controlKind: 'pad',
          wMm: 19,
          hMm: 19,
          u: 97,
          r: 4,
          halfRound: false,
          insMm: 0.8,
        };
      }
      return null;
    },
  },
  fm1: {
    groupOrder: ['btn', 'oct', 'key'],
    resolve(control) {
      if (!control || control.kind === 'knob') return null;
      if (control.id === 'btn.OCT−' || control.id === 'btn.OCT+') {
        return {
          group: 'oct',
          controlKind: 'button',
          wMm: 9.1,
          hMm: 5.4,
          u: 68,
          r: 8,
          halfRound: false,
          insMm: 0.3,
        };
      }
      if (control.kind === 'button') {
        return {
          group: 'btn',
          controlKind: 'button',
          wMm: 7.6,
          hMm: 7.6,
          u: 49,
          r: 8,
          halfRound: false,
          insMm: 0.3,
        };
      }
      if (control.kind === 'key') {
        return {
          group: 'key',
          controlKind: 'key',
          wMm: 6.5,
          hMm: 12.9,
          u: 47,
          r: 23.5,
          halfRound: true,
          insMm: 0.3,
        };
      }
      return null;
    },
  },
};

/** Returns true when physical seal dimensions are defined for `layoutId`. */
export function supportsSeals(layoutId) {
  return Boolean(layoutId && Object.hasOwn(SEAL_LAYOUT_SPECS, layoutId));
}

/** Returns the seal specification for a control, or null if excluded (e.g. knobs, unsupported models). */
export function sealSpecForControl(layoutId, control, shape = DEFAULT_SEAL_SHAPE) {
  if (!supportsSeals(layoutId) || !control || control.inactive) return null;
  const spec = SEAL_LAYOUT_SPECS[layoutId].resolve(control);
  if (!spec) return null;
  if (shape === 'rect') {
    if (spec.group === 'key') {
      // Largest axis-aligned rectangle inscribed in the 6.5x12.9mm rounded key capsule (r=3.25mm).
      return {
        ...spec,
        wMm: 5.6,
        hMm: 9.7,
        r: 0,
        halfRound: false,
        rxMm: 0,
      };
    }
    return {
      ...spec,
      r: 0,
      halfRound: false,
      rxMm: 0,
    };
  }
  const scale = spec.wMm / spec.u;
  const rxMm = spec.halfRound ? spec.wMm / 2 : spec.r * scale;
  return { ...spec, rxMm };
}

/** Concrete portrait paper dimensions for a seal paper id. */
export function sealPaperDimensions(sizeId) {
  return SEAL_PAPER_SIZES.find(p => p.id === sizeId)
    ?? SEAL_PAPER_SIZES.find(p => p.id === DEFAULT_SEAL_PAPER);
}

/** Pixel dimensions at the given DPI (default 300dpi) for PNG export. */
export function sealPaperPixels(sizeId, dpi = EXPORT_DPI) {
  const { widthMm, heightMm } = sealPaperDimensions(sizeId);
  return {
    widthPx: Math.round((widthMm / 25.4) * dpi),
    heightPx: Math.round((heightMm / 25.4) * dpi),
    widthMm,
    heightMm,
  };
}

/** CSS @page rule for portrait seal printing with zero margins. */
export function buildSealPageRule(sizeId) {
  const { widthMm, heightMm } = sealPaperDimensions(sizeId);
  return `@page { size: ${widthMm}mm ${heightMm}mm; margin: 0mm; }`;
}

/**
 * Splits a list of controls into physical hardware rows by Y coordinate (top-to-bottom),
 * with each row sorted left-to-right by X coordinate.
 */
function splitPhysicalRows(controls) {
  const sorted = [...controls].sort((a, b) => (a.y - b.y) || (a.x - b.x));
  const rows = [];
  for (const c of sorted) {
    const last = rows[rows.length - 1];
    if (last && Math.abs(c.y - last[0].y) <= 4) {
      last.push(c);
    } else {
      rows.push([c]);
    }
  }
  for (const row of rows) {
    row.sort((a, b) => a.x - b.x);
  }
  return rows;
}

/**
 * Collects assigned controls for one device, grouped by control type and structured into
 * physical hardware rows:
 * - Grid groups (`pad` 4x4, `btn` 6x2, `oct` 2x1): preserve column slots so unassigned
 *   positions stay blank, while omitting completely empty rows.
 * - Packed-row groups (`key` upper black-key row, lower white-key row): keep upper/lower
 *   rows separate and pack assigned keys left-to-right within each row.
 */
export function orderedSealGroupsForDevice(entry, shape = DEFAULT_SEAL_SHAPE) {
  const layoutId = entry?.layout?.id;
  if (!supportsSeals(layoutId)) return [];
  const def = SEAL_LAYOUT_SPECS[layoutId];
  const controlsByGroup = new Map(def.groupOrder.map(g => [g, []]));

  for (const control of entry.layout.controls ?? []) {
    const spec = sealSpecForControl(layoutId, control, shape);
    if (!spec) continue;
    controlsByGroup.get(spec.group)?.push({ control, spec });
  }

  const groups = [];
  for (const groupName of def.groupOrder) {
    const allInGroup = controlsByGroup.get(groupName);
    if (!allInGroup || allInGroup.length === 0) continue;
    const spec = allInGroup[0].spec;
    const preserveSlots = groupName !== 'key';
    const physicalRows = splitPhysicalRows(allInGroup.map(x => x.control));
    const rows = [];
    for (const pRow of physicalRows) {
      const cells = [];
      for (let col = 0; col < pRow.length; col += 1) {
        const control = pRow[col];
        const display = entry.assigned(control.id);
        if (!display) continue;
        cells.push({
          col: preserveSlots ? col : cells.length,
          control,
          spec,
          entry: display,
        });
      }
      if (cells.length > 0) {
        rows.push(cells);
      }
    }
    if (rows.length > 0) {
      groups.push({ group: groupName, spec, preserveSlots, rows });
    }
  }
  return groups;
}

/**
 * Breaks one device into horizontal lines of seals: `{ hMm, gapMm, cells: [{ cell, dx }] }`.
 * Grid groups keep their blank slots; key rows wrap when wider than the page.
 * `compact` puts the FM-1 octave buttons to the right of its small buttons instead of below them.
 */
function sealLinesForDevice(groups, contentW, compact) {
  const lines = [];
  let buttonLines = null;
  for (const { group, spec, preserveSlots, rows } of groups) {
    const pitch = spec.wMm + SEAL_GAP_MM;
    if (compact && group === 'oct' && buttonLines) {
      const right = Math.max(...buttonLines.flatMap(l => l.cells.map(c => c.dx + c.cell.spec.wMm)));
      const base = right + SEAL_GROUP_GAP_MM;
      buttonLines[0].cells.push(...rows.flat().map(cell => ({ cell, dx: base + cell.col * pitch })));
      continue;
    }
    const maxCols = preserveSlots ? Infinity : Math.max(1, Math.floor((contentW + SEAL_GAP_MM) / pitch));
    const groupLines = [];
    for (const row of rows) {
      for (let idx = 0; idx < row.length; idx += maxCols) {
        groupLines.push({
          hMm: spec.hMm,
          gapMm: SEAL_GAP_MM,
          cells: row.slice(idx, idx + maxCols)
            .map((cell, i) => ({ cell, dx: (preserveSlots ? cell.col : i) * pitch })),
        });
      }
    }
    if (lines.length > 0) lines.at(-1).gapMm = SEAL_GROUP_GAP_MM;
    if (group === 'btn') buttonLines = groupLines;
    lines.push(...groupLines);
  }
  return lines;
}

/**
 * Computes exact 1:1 mm positions and page breaks for all selected devices.
 * - A4 packs devices one after another; a postcard holds several only when each fits whole.
 * - Unassigned controls and devices without seal dimensions are omitted.
 * - Lines never split a seal across pages.
 */
export function layoutSealPages(entries, sizeId = DEFAULT_SEAL_PAPER, { shape = DEFAULT_SEAL_SHAPE } = {}) {
  const paper = sealPaperDimensions(sizeId);
  const contentW = paper.widthMm - 2 * SEAL_MARGIN_MM;
  const contentBottom = paper.heightMm - SEAL_MARGIN_MM;
  const isPostcard = paper.id === 'postcard';
  const deviceGap = isPostcard ? SEAL_POSTCARD_DEVICE_GAP_MM : SEAL_DEVICE_GAP_MM;

  const pages = [];
  let current = null;
  let cursorY = SEAL_MARGIN_MM;

  const startPage = () => {
    current = {
      pageIndex: pages.length,
      sizeId: paper.id,
      shape,
      widthMm: paper.widthMm,
      heightMm: paper.heightMm,
      deviceIds: [],
      tiles: [],
    };
    pages.push(current);
    cursorY = SEAL_MARGIN_MM;
  };
  const overflows = h => cursorY + h > contentBottom + 1e-9;

  for (const deviceEntry of entries ?? []) {
    const { device } = deviceEntry;
    const lines = sealLinesForDevice(orderedSealGroupsForDevice(deviceEntry, shape), contentW, isPostcard);
    if (lines.length === 0) continue;

    if (!current) {
      startPage();
    } else {
      cursorY += deviceGap;
      const height = lines.reduce((sum, l) => sum + l.hMm + l.gapMm, -lines.at(-1).gapMm);
      if (isPostcard && overflows(height)) startPage();
    }

    for (const { hMm, gapMm, cells } of lines) {
      if (overflows(hMm) && current.tiles.length > 0) startPage();
      if (!current.deviceIds.includes(device.id)) current.deviceIds.push(device.id);
      for (const { cell, dx } of cells) {
        current.tiles.push({
          deviceId: device.id,
          controlId: cell.control.id,
          spec: cell.spec,
          entry: cell.entry,
          x: Number((SEAL_MARGIN_MM + dx).toFixed(4)),
          y: Number(cursorY.toFixed(4)),
          w: cell.spec.wMm,
          h: cell.spec.hMm,
          rx: Number(cell.spec.rxMm.toFixed(4)),
        });
      }
      cursorY += hMm + gapMm;
    }
  }

  return pages;
}

/** Generates unique PNG filenames for exported seal pages. */
export function buildSealExportFilenames(profileName, pages, entries) {
  const prof = sanitizeFilePart(profileName, 'profile');
  const devById = new Map((entries ?? []).map(e => [e.device.id, e]));
  const baseNames = pages.map(p => {
    if (p.deviceIds.length === 1) {
      const devEntry = devById.get(p.deviceIds[0]);
      if (devEntry) {
        const devName = sanitizeFilePart(devEntry.device.name || devEntry.layout.name, 'device');
        return `${prof}_${devName}_seal`;
      }
    }
    return `${prof}_seal`;
  });

  const counts = new Map();
  for (const b of baseNames) {
    const k = b.toLowerCase();
    counts.set(k, (counts.get(k) ?? 0) + 1);
  }
  const used = new Set();
  const result = new Array(baseNames.length);
  baseNames.forEach((base, i) => {
    if ((counts.get(base.toLowerCase()) ?? 0) === 1) {
      const name = `${base}.png`;
      result[i] = name;
      used.add(name.toLowerCase());
    }
  });
  const seq = new Map();
  baseNames.forEach((base, i) => {
    if (result[i]) return;
    const key = base.toLowerCase();
    let n = seq.get(key) ?? 1;
    let name = `${base}_${String(n).padStart(2, '0')}.png`;
    while (used.has(name.toLowerCase())) {
      n += 1;
      name = `${base}_${String(n).padStart(2, '0')}.png`;
    }
    seq.set(key, n + 1);
    used.add(name.toLowerCase());
    result[i] = name;
  });
  return result;
}

function svgEl(tag, attrs = {}, text = null) {
  const node = document.createElementNS(SVG_NS, tag);
  for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, String(v));
  if (text != null) node.textContent = text;
  return node;
}

function walkNodes(root, pred, out = []) {
  if (!root) return out;
  if (pred(root)) out.push(root);
  const children = root.children ?? root.childNodes ?? [];
  for (let i = 0; i < children.length; i += 1) {
    walkNodes(children[i], pred, out);
  }
  return out;
}

function nodeHasClass(node, cls) {
  if (!node || typeof node.getAttribute !== 'function') return false;
  return (node.getAttribute('class') ?? '').split(/\s+/).includes(cls);
}

function buildSealCss(scopeId, mono) {
  const s = `#${scopeId}`;
  return `
${s} { font-family: ${FONT_STACK}; -webkit-print-color-adjust: exact; print-color-adjust: exact; }
${s} .face { fill: #FFFFFF; stroke: none; }
${s} .face-long { fill: ${mono ? '#FFFFFF' : '#EFEFEF'}; }
${s} .split-line { stroke: #000000; stroke-width: 1; }
${s} .face-border { fill: none; stroke: none; }
${s} text { font-family: ${FONT_STACK}; fill: #000000; text-anchor: middle; dominant-baseline: central; }
${s} .assign { font-weight: 700; }
${s} .assign.long { font-weight: 600; }
${s} .assign-icon { color: #000000; }
${s} .seal-cut { fill: none; stroke: ${mono ? '#C4C4C4' : '#D4D4D4'}; stroke-width: 0.1; }
`.trim();
}

/**
 * Builds one self-contained seal page `<svg>` in 1:1 millimetre coordinates.
 * When `printSizing` is true, trims height by 0.1mm and sets explicit `mm` dimensions
 * so browser/WebKit printing preserves exact physical scale without spilling a blank page.
 */
export function buildSealPageSvg({
  page,
  colorMode = 'color',
  printSizing = false,
  idPrefix = 'seal-0-',
}) {
  const mono = colorMode === 'mono';
  const viewH = printSizing
    ? Number((page.heightMm - SEAL_PRINT_HEIGHT_TRIM_MM).toFixed(2))
    : page.heightMm;
  const scopeId = `seal-svg-${idPrefix.replace(/[^a-zA-Z0-9_-]/g, '')}`;

  const root = svgEl('svg', {
    xmlns: SVG_NS,
    id: scopeId,
    class: 'seal-svg',
    viewBox: `0 0 ${page.widthMm} ${viewH}`,
    role: 'img',
    'aria-label': tr`ラベル ${page.pageIndex + 1}`,
  });
  if (printSizing) {
    root.style.width = `${page.widthMm}mm`;
    root.style.height = `${viewH}mm`;
  }

  root.append(svgEl('style', {}, buildSealCss(scopeId, mono)));
  root.append(svgEl('rect', { x: 0, y: 0, width: page.widthMm, height: viewH, fill: '#FFFFFF' }));

  const contentG = svgEl('g', { class: 'seal-content' });
  for (let i = 0; i < page.tiles.length; i += 1) {
    const tile = page.tiles[i];
    const { spec } = tile;
    const s = spec.wMm / spec.u;
    const H = spec.hMm / s;
    const ins = spec.insMm / s;
    const rr = spec.halfRound ? spec.u / 2 : spec.r;
    const tileId = `${idPrefix}t${i}`;

    const miniLayout = {
      id: tileId,
      name: tileId,
      width: spec.u + 28,
      height: H + 28,
      shapes: [],
      controls: [{
        id: 'c',
        kind: spec.controlKind,
        label: '',
        x: 14 + ins,
        y: 14,
        w: spec.u - 2 * ins,
        h: H,
        r: rr,
      }],
    };

    const tileSvg = renderLayout(miniLayout, () => tile.entry, {
      hideUnassignedCaptions: true,
      wrapLongText: true,
      monochromeImages: mono,
      monochromeHighlight: mono,
      highlightSurface: { tap: '#FFFFFF', long: mono ? '#FFFFFF' : '#EFEFEF', knob: '#FFFFFF' },
      idPrefix: `${tileId}-`,
    });
    tileSvg.setAttribute('x', String(tile.x));
    tileSvg.setAttribute('y', String(tile.y));
    tileSvg.setAttribute('width', String(tile.w));
    tileSvg.setAttribute('height', String(tile.h));
    tileSvg.setAttribute('viewBox', `14 14 ${spec.u} ${H}`);

    // Clip full-width backgrounds/split-lines to the exact outer rounded seal contour
    // using an SVG <clipPath> so long-press shading never bleeds outside rounded key ends.
    const outerClipId = `${tileId}-outer-clip`;
    let defs = walkNodes(tileSvg, n => (n.tagName || n.tag)?.toLowerCase() === 'defs')[0];
    if (!defs) {
      defs = svgEl('defs');
      tileSvg.prepend(defs);
    }
    const outerClip = svgEl('clipPath', { id: outerClipId });
    outerClip.append(svgEl('rect', {
      x: 14,
      y: 14,
      width: spec.u,
      height: H,
      rx: rr,
      ry: rr,
    }));
    defs.append(outerClip);

    for (const face of walkNodes(tileSvg, n => nodeHasClass(n, 'face'))) {
      face.setAttribute('x', '14');
      face.setAttribute('width', String(spec.u));
      face.setAttribute('rx', String(rr));
      face.setAttribute('ry', String(rr));
    }
    for (const fl of walkNodes(tileSvg, n => nodeHasClass(n, 'face-long'))) {
      fl.setAttribute('x', '14');
      fl.setAttribute('width', String(spec.u));
      fl.setAttribute('clip-path', `url(#${outerClipId})`);
    }
    for (const sl of walkNodes(tileSvg, n => nodeHasClass(n, 'split-line'))) {
      sl.setAttribute('x1', '14');
      sl.setAttribute('x2', String(14 + spec.u));
      sl.setAttribute('clip-path', `url(#${outerClipId})`);
    }

    contentG.append(tileSvg);
    contentG.append(svgEl('rect', {
      class: 'seal-cut',
      'data-control': tile.controlId,
      'data-device': tile.deviceId,
      x: tile.x,
      y: tile.y,
      width: tile.w,
      height: tile.h,
      rx: tile.rx,
      ry: tile.rx,
    }));
  }

  root.append(contentG);
  return root;
}

/** Wraps seal page SVGs into `<section class="seal-page">` nodes for preview or printing. */
export function buildSealPages({
  pages,
  colorMode = 'color',
  printSizing = false,
  idPrefixBase = 'seal',
}) {
  return pages.map((page, idx) => {
    const section = document.createElement('section');
    section.className = 'seal-page';
    section.dataset.pageIndex = String(idx);
    section.append(buildSealPageSvg({
      page,
      colorMode,
      printSizing,
      idPrefix: `${idPrefixBase}-${idx}-`,
    }));
    return section;
  });
}
