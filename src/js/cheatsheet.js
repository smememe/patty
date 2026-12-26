// Builds unified self-contained cheat sheet page SVGs shared by the preview modal,
// OS printing, and 300dpi PNG export.

import { untitledIcon } from './actions-ui.js';
import { deviceThemesForLayout, resolveDeviceTheme } from './device-themes.js';
import { ICONS } from './icon-data.js';
import { fit, renderLayout, textWidth, wrapTextLines } from './render.js';

const SVG_NS = 'http://www.w3.org/2000/svg';

/** Sentinel bodyColor value meaning "match the device's on-screen colour theme" (task 59). */
export const SCREEN_BODY_COLOR = 'screen';

/** Prefix of bodyColor values that name one device colour theme, e.g. `theme:white-mint`. */
export const THEME_BODY_COLOR_PREFIX = 'theme:';

export const EXPORT_DPI = 300;

/** Long edge in pixels for device-only transparent PNG exports (single source). */
export const DEVICE_PNG_LONG_EDGE_PX = 3000;

export const PAPER_SIZES = [
  { id: 'a4', label: 'A4', shortMm: 210, longMm: 297 },
  { id: 'b5', label: 'B5', shortMm: 182, longMm: 257 },
  { id: 'a5', label: 'A5', shortMm: 148, longMm: 210 },
  { id: 'postcard', label: 'はがき', shortMm: 100, longMm: 148 },
];

export const DEFAULT_PAPER_SIZE = 'b5';

const FONT_STACK = 'system-ui, -apple-system, "Hiragino Sans", "Yu Gothic UI", "Meiryo", sans-serif';
const NAME_FONT_URL = new URL('../fonts/fredoka/Fredoka-ASCII.woff2', import.meta.url);
/** The names on the device, as in styles.css. */
const nameCss = s => `
${s} .control :is(.name, .caption) { font-family: 'Fredoka', ${FONT_STACK}; font-weight: 600; letter-spacing: 0; }
${s} .control .name { font-size: 14px; }
${s} .control .caption { font-size: 14px; }
${s} .control .caption.key-name { font-size: 13.5px; }
${s} .control .caption.key-number { font-size: 15px; letter-spacing: .03em; }
`.trim();
const WIN_RESERVED = /^(con|prn|aux|nul|com[1-9]|lpt[1-9])$/i;

/** Picks landscape when any device layout is wider than tall, otherwise portrait. */
export function resolveOrientation(layouts) {
  return layouts.some(l => l && l.width > l.height) ? 'landscape' : 'portrait';
}

/** Returns concrete page dimensions in millimetres for a paper id and orientation. */
export function paperDimensions(sizeId, orientation) {
  const paper = PAPER_SIZES.find(p => p.id === sizeId)
    ?? PAPER_SIZES.find(p => p.id === DEFAULT_PAPER_SIZE);
  const isLandscape = orientation === 'landscape';
  return {
    paper,
    orientation: isLandscape ? 'landscape' : 'portrait',
    widthMm: isLandscape ? paper.longMm : paper.shortMm,
    heightMm: isLandscape ? paper.shortMm : paper.longMm,
  };
}

/** Pixel dimensions at the given DPI (default 300dpi). */
export function paperPixels(sizeId, orientation, dpi = EXPORT_DPI) {
  const { widthMm, heightMm } = paperDimensions(sizeId, orientation);
  return {
    widthPx: Math.round((widthMm / 25.4) * dpi),
    heightPx: Math.round((heightMm / 25.4) * dpi),
    widthMm,
    heightMm,
  };
}

/**
 * Tight bounding box around the device body shape (with `strokePad` headroom so the
 * outer border stroke is never clipped). Falls back to the full layout bounds when no
 * `style: 'body'` rect exists.
 */
export function deviceBodyBounds(layout, strokePad = 2, deviceTheme = null) {
  const bodyDepth = deviceTheme?.bodyDepth ?? 0;
  const body = (layout?.shapes ?? []).find(s => s && s.type === 'rect' && s.style === 'body');
  if (!body) {
    return { x: 0, y: 0, width: layout.width, height: layout.height + bodyDepth };
  }
  return {
    x: body.x - strokePad,
    y: body.y - strokePad,
    width: body.w + strokePad * 2,
    height: body.h + strokePad * 2 + bodyDepth,
  };
}

/** Computes output pixel dimensions with the longer edge fixed to `longEdgePx`. */
export function deviceExportPixels(layout, longEdgePx = DEVICE_PNG_LONG_EDGE_PX, deviceTheme = null) {
  const { width, height } = deviceBodyBounds(layout, 2, deviceTheme);
  if (width >= height) {
    return {
      widthPx: longEdgePx,
      heightPx: Math.max(1, Math.round((longEdgePx * height) / width)),
    };
  }
  return {
    widthPx: Math.max(1, Math.round((longEdgePx * width) / height)),
    heightPx: longEdgePx,
  };
}

/** CSS @page rule matching the selected paper size and orientation. */
export function buildPageRule(sizeId, orientation, marginMm = 0) {
  const { widthMm, heightMm } = paperDimensions(sizeId, orientation);
  return `@page { size: ${widthMm}mm ${heightMm}mm; margin: ${marginMm}mm; }`;
}

/** Colours of the black-and-white sheet, for printing. */
const MONO_PALETTE = {
  bodyFill: '#FFFFFF',
  bodyStroke: '#222222',
  onBody: '#000000',
  onBodyMuted: '#333333',
  groupStroke: '#999999',
  dashedStroke: '#777777',
  unassignedFill: '#FFFFFF',
  unassignedStroke: '#BBBBBB',
  inactiveStroke: '#CCCCCC',
};

/**
 * Formats a binding for the printed cheat sheet.
 * Controls with only a label/icon and no assigned action are left blank on paper.
 */
export function printDisplayEntry(binding, actionTextFn, resolveIconImage = null, { textOnly = false } = {}) {
  if (!binding) return null;
  const iconImage = binding.press && binding.iconImage && resolveIconImage
    ? (resolveIconImage(binding.iconImage) ?? null)
    : null;
  const tapMark = textOnly ? null : untitledIcon(binding.press, binding.label, binding.icon, iconImage);
  const tap = binding.press && !tapMark ? (binding.label || actionTextFn(binding.press)) : null;
  const icon = !iconImage && binding.press && binding.icon && Object.hasOwn(ICONS, binding.icon)
    ? binding.icon
    : tapMark;
  const longIconImage = binding.longPress && binding.longIconImage && resolveIconImage
    ? (resolveIconImage(binding.longIconImage) ?? null)
    : null;
  const longMark = textOnly ? null : untitledIcon(binding.longPress, binding.longLabel, binding.longIcon, longIconImage);
  const long = binding.longPress && !longMark ? (binding.longLabel || actionTextFn(binding.longPress)) : null;
  const longIcon = !longIconImage && binding.longPress && binding.longIcon && Object.hasOwn(ICONS, binding.longIcon)
    ? binding.longIcon
    : longMark;
  if (!tap && !icon && !iconImage && !long && !longIcon && !longIconImage) return null;
  const hasTapLabel = Boolean(binding.press && binding.label);
  const hasLongLabel = Boolean(binding.longPress && binding.longLabel);
  const highlight = hasTapLabel && binding.highlight ? binding.highlight : null;
  const highlightStart = hasTapLabel && Number.isInteger(binding.highlightStart) ? binding.highlightStart : null;
  const highlightEnd = hasTapLabel && Number.isInteger(binding.highlightEnd) ? binding.highlightEnd : null;
  const longHighlight = hasLongLabel && binding.longHighlight ? binding.longHighlight : null;
  const longHighlightStart = hasLongLabel && Number.isInteger(binding.longHighlightStart) ? binding.longHighlightStart : null;
  const longHighlightEnd = hasLongLabel && Number.isInteger(binding.longHighlightEnd) ? binding.longHighlightEnd : null;
  return {
    tap,
    long,
    icon,
    longIcon,
    iconImage,
    longIconImage,
    highlight,
    highlightStart,
    highlightEnd,
    longHighlight,
    longHighlightStart,
    longHighlightEnd,
  };
}

/** Sanitizes a profile or device name segment for safe cross-platform filenames. */
export function sanitizeFilePart(raw, fallback = 'untitled') {
  let s = String(raw ?? '')
    // eslint-disable-next-line no-control-regex
    .replace(/[\u0000-\u001f\u007f]/g, '')
    .replace(/[/\\:*?"<>|]/g, '_')
    .replace(/\s+/g, ' ')
    .trim()
    .replace(/^[.\s]+|[.\s]+$/g, '');
  if (!s) s = fallback;
  if (WIN_RESERVED.test(s)) s = `_${s}`;
  return s;
}

/**
 * Generates `<profile>_<device>[suffix].png` filenames, adding `_01`, `_02` when the same
 * device model appears 2+ times or when sanitized base names collide.
 * Guarantees all emitted filenames are unique case-insensitively.
 */
export function buildExportFilenames(profileName, entries, { suffix = '' } = {}) {
  const layoutCounts = new Map();
  const baseCounts = new Map();
  const bases = entries.map(entry => {
    const prof = sanitizeFilePart(entry.title ?? profileName, 'profile');
    const devName = sanitizeFilePart(entry.device.name || entry.layout.name, 'device');
    const base = `${prof}_${devName}${suffix}`;
    layoutCounts.set(entry.device.layout, (layoutCounts.get(entry.device.layout) ?? 0) + 1);
    baseCounts.set(base.toLowerCase(), (baseCounts.get(base.toLowerCase()) ?? 0) + 1);
    return { base, layout: entry.device.layout };
  });

  const used = new Set();
  const result = new Array(bases.length);
  // Reserve non-numbered filenames first so numbered suffixes skip any pre-existing match.
  bases.forEach(({ base, layout }, i) => {
    const needsSeq = (layoutCounts.get(layout) ?? 0) > 1 || (baseCounts.get(base.toLowerCase()) ?? 0) > 1;
    if (!needsSeq) {
      const name = `${base}.png`;
      result[i] = name;
      used.add(name.toLowerCase());
    }
  });

  const seqByKey = new Map();
  bases.forEach(({ base, layout }, i) => {
    if (result[i]) return;
    const key = (baseCounts.get(base.toLowerCase()) ?? 0) > 1 ? `b:${base.toLowerCase()}` : `l:${layout}`;
    let n = seqByKey.get(key) ?? 1;
    let name = `${base}_${String(n).padStart(2, '0')}.png`;
    while (used.has(name.toLowerCase())) {
      n += 1;
      name = `${base}_${String(n).padStart(2, '0')}.png`;
    }
    seqByKey.set(key, n + 1);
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

function buildEmbeddedCss(scopeId) {
  const palette = MONO_PALETTE;
  const s = `#${scopeId}`;
  return `
${s} { font-family: ${FONT_STACK}; -webkit-print-color-adjust: exact; print-color-adjust: exact; }
${s} .cs-profile { fill: #000000; font-weight: 700; }
${s} .cs-device { fill: #444444; font-weight: 500; }
${s} .cs-divider { stroke: #222222; stroke-width: 3.5; }
${s} .shape { fill: none; }
${s} .shape.body { fill: ${palette.bodyFill}; stroke: ${palette.bodyStroke}; stroke-width: 2; }
${s} .shape.group { fill: none; stroke: ${palette.groupStroke}; stroke-width: 1; }
${s} .shape.vent { fill: none; stroke: none; }
${s} .shape.dashed { fill: none; stroke: ${palette.dashedStroke}; stroke-dasharray: 6 4; stroke-width: 1.2; }
${s} .shape-text { fill: ${palette.onBody}; font-size: 13px; }
${s} .control { cursor: default; }
${s} .control:not(.inactive):hover { filter: none; }
${s} .control .face, ${s} .control:not(.inactive):hover .face { fill: ${palette.unassignedFill}; stroke: ${palette.unassignedStroke}; stroke-width: 1.2; }
${s} .control.knob .face, ${s} .control.knob:not(.inactive):hover .face { fill: #FFFFFF; stroke: #111111; stroke-width: 1.5; }
${s} .control.assigned .face, ${s} .control.assigned:not(.inactive):hover .face { fill: #FFFFFF; stroke: #111111; stroke-width: 1.8; }
${s} .control.has-long .face, ${s} .control.has-long:not(.inactive):hover .face, ${s} .control.has-long.tap-empty .face { fill: #FFFFFF; stroke: none; }
${s} .control.has-long .face-long, ${s} .control.has-long:not(.inactive):hover .face-long { fill: #EFEFEF; }
${s} .control.has-long .split-line { stroke: #888888; stroke-width: 1; }
${s} .control.has-long .face-border, ${s} .control.has-long:not(.inactive):hover .face-border { fill: none; stroke: #111111; stroke-width: 1.8; }
${s} .control .assign, ${s} .control.assigned .assign { fill: #000000; font-weight: 700; }
${s} .control.knob .assign, ${s} .control.knob.assigned .assign { fill: ${palette.onBody}; font-weight: 700; }
${s} .control.assigned .assign.long { fill: #111111; font-weight: 600; }
${s} .control .assign-icon { color: #000000; }
${s} .control .pointer, ${s} .control.assigned .pointer { stroke: #111111; stroke-width: 2; }
${s} .control .name { fill: ${palette.onBodyMuted}; }
${nameCss(s)}
${s} .control.inactive .face { fill: #FFFFFF; stroke: ${palette.inactiveStroke}; stroke-dasharray: 3 3; }
`.trim();
}

/** Returns the device colour theme a `'screen'` or `'theme:<id>'` value points at, or null for any other value. */
export function cheatsheetTheme(bodyColor, entry) {
  if (bodyColor === SCREEN_BODY_COLOR) {
    return resolveDeviceTheme(entry?.layout?.id, entry?.device?.color);
  }
  if (typeof bodyColor !== 'string' || !bodyColor.startsWith(THEME_BODY_COLOR_PREFIX)) return null;
  const id = bodyColor.slice(THEME_BODY_COLOR_PREFIX.length);
  return deviceThemesForLayout(entry?.layout?.id).find(t => t.id === id) ?? null;
}

/** Validates a saved body-colour value for `entry` (`null`, `'screen'` or `'theme:<id>'`). */
export function resolveCheatsheetBodyColor(rawColor, entry) {
  return cheatsheetTheme(rawColor, entry) ? rawColor : null;
}

function buildEmbeddedScreenCss(scopeId, t) {
  const s = `#${scopeId}`;
  return `
${s} { font-family: ${FONT_STACK}; -webkit-print-color-adjust: exact; print-color-adjust: exact; }
${s} .cs-profile { fill: #000000; font-weight: 700; }
${s} .cs-device { fill: #444444; font-weight: 500; }
${s} .cs-divider { stroke: #222222; stroke-width: 3.5; }
${s} .shape-side.body-side { fill: ${t.bodySide}; stroke: none; }
${s} .shape { fill: none; stroke: none; }
${s} .shape.body-bevel { fill: ${t.bodyBevel || t.body}; stroke: none; }
${s} .shape.body { fill: ${t.body}; stroke: none; }
${s} .shape.group { fill: ${t.panel || 'none'}; stroke: none; }
${s} .shape.vent { fill: #000; fill-opacity: .45; stroke: none; }
${s} .shape.dashed { fill: ${t.screen || '#3A3533'}; stroke: ${t.bezel || '#57514E'}; stroke-width: 34; stroke-dasharray: none; }
${s} .shape-text { fill: ${t.ink}; font-size: 13px; }
${s} .control { cursor: default; }
${s} .control .face-side { fill: ${t.offSide}; stroke: none; }
${s} .control.assigned .face-side { fill: ${t.assignedSide}; }
${s} .control.knob .face-side { fill: ${t.knobSide || '#35302E'}; }
${s} .control .face { fill: ${t.off}; stroke: none; }
${s} .control.assigned .face { fill: ${t.key}; stroke: none; }
${s} .control.knob .face { fill: ${t.knob || '#57514E'}; stroke: none; }
${s} .control.has-long .face { fill: ${t.key}; stroke: none; }
${s} .control.has-long .face-long { fill: ${t.key}; }
${s} .control.has-long .split-line { stroke: ${t.splitLine}; stroke-width: 1.5; }
${s} .control .face-border { fill: none; stroke: ${t.assignedBorder || 'none'}; stroke-width: 1.2; }
${s} .control.assigned .assign { fill: ${t.at}; font-weight: 700; }
${s} .control.assigned .assign.long { fill: ${t.at}; font-weight: 600; }
${s} .control.knob.assigned .assign { fill: ${t.ink}; font-weight: 700; }
${s} .control.knob .pointer { stroke: #FFFFFF; stroke-width: 2; }
${s} .control .assign-icon, ${s} .control .assign-icon.long { color: ${t.at}; }
${s} .select-ring { display: none; }
${s} .control .name { fill: ${t.ink}; }
${s} .control .name.dim { fill: ${t.ink}; opacity: .7; }
${s} .control .caption { fill: ${t.offInk}; }
${s} .control .assign { fill: ${t.at}; font-weight: 700; }
${s} .control .assign.empty { fill: ${t.ink}; font-weight: 400; opacity: .75; }
${s} .control.knob .caption { display: none; }
${nameCss(s)}
${s} .control.inactive { opacity: .55; }
${s} .control.inactive .face { fill: ${t.knob || '#57514E'}; stroke: none; }
`.trim();
}

/**
 * Builds one self-contained page `<svg>` (white paper + header + embedded styles + device SVG).
 * Used identically for the preview modal, OS printing, and 300dpi PNG export.
 */
export function buildCheatsheetPageSvg({
  profileName,
  entry,
  sizeId,
  orientation,
  bodyColor = null,
  idPrefix = 'print-0-',
}) {
  const { widthMm, heightMm } = paperDimensions(sizeId, orientation);
  const scale = 10; // 10 SVG units per mm
  const W = Math.round(widthMm * scale);
  const H = Math.round(heightMm * scale);
  const margin = 60; // 6 mm
  const compact = Math.min(widthMm, heightMm) <= 120; // postcard
  const profileFont = compact ? 36 : 52;
  const deviceFont = compact ? 24 : 34;
  const boardW = W - margin * 2;
  const headerGap = compact ? 28 : 40;
  const devName = entry.device.name || entry.layout.name;
  const devFit = fit(devName, boardW * 0.35, deviceFont, compact ? 16 : 22);
  const devW = textWidth(devFit.text, devFit.size);
  const maxProfileW = Math.max(boardW * 0.45, boardW - devW - headerGap);
  const profileFit = wrapTextLines(
    profileName,
    maxProfileW,
    profileFont,
    2,
    compact ? 20 : 28,
  );
  const profileLineH = Math.round(profileFit.size * 1.2);
  const headerTextH = profileFit.lines.length * profileLineH;
  const headerBottom = margin + headerTextH + (compact ? 18 : 24);
  const boardTop = headerBottom + (compact ? 22 : 34);
  const boardH = Math.max(100, H - margin - boardTop);

  const scopeId = `cs-svg-${idPrefix.replace(/[^a-zA-Z0-9_-]/g, '')}`;
  const screenTheme = cheatsheetTheme(bodyColor, entry);

  const root = svgEl('svg', {
    xmlns: SVG_NS,
    id: scopeId,
    class: 'cheatsheet-svg',
    viewBox: `0 0 ${W} ${H}`,
    role: 'img',
    'aria-label': `${profileName} - ${devName}`,
  });

  const style = svgEl('style', {}, screenTheme
    ? buildEmbeddedScreenCss(scopeId, screenTheme)
    : buildEmbeddedCss(scopeId));
  root.append(style);

  // Paper background
  root.append(svgEl('rect', { x: 0, y: 0, width: W, height: H, fill: '#FFFFFF' }));

  // Header (profile name on left, device name on right, divider below; fitted so they never collide)
  profileFit.lines.forEach((line, idx) => {
    const t = svgEl('text', {
      x: margin,
      y: margin + profileFit.size + idx * profileLineH,
      'font-size': profileFit.size,
      class: 'cs-profile',
    }, line);
    if (idx === 0 && profileFit.truncated) t.append(svgEl('title', {}, profileName));
    root.append(t);
  });
  const devText = svgEl('text', {
    x: W - margin,
    y: margin + headerTextH - Math.round((profileLineH - devFit.size) / 2),
    'font-size': devFit.size,
    'text-anchor': 'end',
    class: 'cs-device',
  }, devFit.text);
  if (devFit.text !== devName) devText.append(svgEl('title', {}, devName));
  root.append(devText);
  root.append(svgEl('line', {
    x1: margin,
    y1: headerBottom,
    x2: W - margin,
    y2: headerBottom,
    class: 'cs-divider',
  }));

  // Device drawing nested inside the printable area
  const deviceSvg = renderLayout(entry.layout, entry.assigned, screenTheme
    ? {
        deviceTheme: screenTheme,
        hideUnassignedCaptions: false,
        wrapLongText: true,
        monochromeHighlight: false,
        highlightSurface: { tap: screenTheme.key, long: screenTheme.key, knob: screenTheme.body },
        idPrefix,
        knob: entry.knob,
      }
    : {
        hideUnassignedCaptions: true,
        wrapLongText: true,
        monochromeHighlight: true,
        highlightSurface: { tap: '#FFFFFF', long: '#EFEFEF', knob: MONO_PALETTE.bodyFill },
        idPrefix,
        knob: entry.knob,
      });
  deviceSvg.setAttribute('x', String(margin));
  deviceSvg.setAttribute('y', String(boardTop));
  deviceSvg.setAttribute('width', String(boardW));
  deviceSvg.setAttribute('height', String(boardH));
  deviceSvg.setAttribute('preserveAspectRatio', 'xMidYMid meet');
  root.append(deviceSvg);

  return root;
}

/** The buttons 1, 2 and 3 of the action sets (A-07), small, in the free strip above the controls. `floatHits` finds them by `data-set`. */
function appendSets(root, layout, sets, theme) {
  const body = layout.shapes.find(s => s.style === 'body'), W = 22, H = 15, R = 4, last = sets.length - 1;
  // Where they are drawn: a theme can make the pads larger.
  const faces = [...root.querySelectorAll('[data-control] .face')].map(f => {
    const n = name => Number(f.getAttribute(name));
    return f.tagName === 'circle' ? { x: n('cx') - n('r'), y: n('cy') - n('r') } : { x: n('x'), y: n('y') };
  });
  // A little inside the edge of the pad, whose corner is round.
  const x = Math.min(...faces.map(f => f.x)) + 4, y = (body.y + (theme.bodyBevelWidth ?? 0) + Math.min(...faces.map(f => f.y)) - H) / 2;
  root.append(svgEl('rect', { x, y, width: W * sets.length, height: H, rx: R, fill: theme.ink, 'fill-opacity': 0.14 }));
  sets.forEach(({ side, number, used }, i) => {
    // Like the tabs in the window, only the ends of the row are round.
    const l = i === 0 ? R : 0, r = i === last ? R : 0;
    if (used) root.append(svgEl('path', { d: `M${x + W * i + l} ${y}h${W - l - r}a${r} ${r} 0 0 1 ${r} ${r}v${H - 2 * r}a${r} ${r} 0 0 1 ${-r} ${r}h${l + r - W}a${l} ${l} 0 0 1 ${-l} ${-l}v${2 * l - H}a${l} ${l} 0 0 1 ${l} ${-l}z`, fill: theme.ink, 'fill-opacity': 0.8 }));
    root.append(svgEl('rect', { 'data-set': side, x: x + W * i, y, width: W, height: H, fill: theme.ink, 'fill-opacity': 0 }));
    const t = svgEl('text', { x: x + W * (i + 0.5), y: y + H / 2, 'text-anchor': 'middle', 'dominant-baseline': 'central', 'font-size': 11, 'font-weight': 700, fill: used ? theme.body : theme.ink });
    t.textContent = number;
    root.append(t);
  });
}

/**
 * Builds a device-only self-contained `<svg>` with no paper background, header, or margin.
 * Reuses the exact same `renderLayout` options and embedded styles as the full page.
 */
export function buildCheatsheetDeviceSvg({
  entry,
  bodyColor = null,
  idPrefix = 'device-0-',
  largeIcons = false,
  largeText = false,
}) {
  const screenTheme = cheatsheetTheme(bodyColor, entry);
  const bounds = deviceBodyBounds(entry.layout, 2, screenTheme);
  const scopeId = `cs-svg-${idPrefix.replace(/[^a-zA-Z0-9_-]/g, '')}`;

  const root = svgEl('svg', {
    xmlns: SVG_NS,
    id: scopeId,
    class: 'cheatsheet-svg cheatsheet-device-svg',
    viewBox: `${bounds.x} ${bounds.y} ${bounds.width} ${bounds.height}`,
    role: 'img',
    'aria-label': entry.device.name || entry.layout.name,
  });

  root.append(svgEl('style', {}, screenTheme
    ? buildEmbeddedScreenCss(scopeId, screenTheme)
    : buildEmbeddedCss(scopeId)));

  const deviceSvg = renderLayout(entry.layout, entry.assigned, screenTheme
    ? {
        deviceTheme: screenTheme,
        hideUnassignedCaptions: false,
        wrapLongText: true,
        monochromeHighlight: false,
        highlightSurface: { tap: screenTheme.key, long: screenTheme.key, knob: screenTheme.body },
        idPrefix,
        knob: entry.knob,
        largeIcons,
        largeText,
      }
    : {
        hideUnassignedCaptions: true,
        wrapLongText: true,
        monochromeHighlight: true,
        highlightSurface: { tap: '#FFFFFF', long: '#EFEFEF', knob: MONO_PALETTE.bodyFill },
        idPrefix,
        knob: entry.knob,
        largeIcons,
        largeText,
      });
  deviceSvg.setAttribute('x', String(bounds.x));
  deviceSvg.setAttribute('y', String(bounds.y));
  deviceSvg.setAttribute('width', String(bounds.width));
  deviceSvg.setAttribute('height', String(bounds.height));
  deviceSvg.setAttribute('viewBox', `${bounds.x} ${bounds.y} ${bounds.width} ${bounds.height}`);
  root.append(deviceSvg);
  if (entry.sets && screenTheme) appendSets(root, entry.layout, entry.sets, screenTheme);

  return root;
}

/**
 * Builds one `<section class="cheatsheet-page">` per device entry, wrapping the
 * unified self-contained page SVG.
 */
export function buildCheatsheetPages({
  profileName,
  entries,
  sizeId = DEFAULT_PAPER_SIZE,
  orientation = null,
  bodyColors = {},
  idPrefixBase = 'print',
}) {
  const resolvedOrient = orientation ?? resolveOrientation(entries.map(e => e.layout));
  return entries.map((entry, idx) => {
    const page = document.createElement('section');
    page.className = 'cheatsheet-page';
    page.dataset.deviceId = entry.device.id;
    const validColor = resolveCheatsheetBodyColor(bodyColors[entry.device.id] ?? null, entry);
    const svg = buildCheatsheetPageSvg({
      profileName: entry.title ?? profileName,
      entry,
      sizeId,
      orientation: resolvedOrient,
      bodyColor: validColor,
      idPrefix: `${idPrefixBase}-${idx}-`,
    });
    page.append(svg);
    return page;
  });
}

function bytesToBase64(bytes) {
  let bin = '';
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    bin += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(bin);
}

function waitTwoFrames() {
  if (typeof requestAnimationFrame !== 'function') return Promise.resolve();
  // A hidden window gets no animation frames, so do not wait for them forever.
  return new Promise(r => {
    const timer = setTimeout(r, 300);
    requestAnimationFrame(() => requestAnimationFrame(() => { clearTimeout(timer); r(); }));
  });
}

/**
 * Pre-decodes every embedded `<image href="data:...">` inside `root` and waits two frames
 * so WKWebView / WebView2 finishes rasterizing nested images before printing or canvas export.
 */
export async function waitForEmbeddedImages(root) {
  if (!root || typeof Image !== 'function') return;
  const nodes = typeof root.querySelectorAll === 'function' ? [...root.querySelectorAll('image')] : [];
  const urls = new Set();
  for (const n of nodes) {
    const href = n.getAttribute('href') || n.getAttribute('xlink:href');
    if (href && href.startsWith('data:image/')) urls.add(href);
  }
  await Promise.all([...urls].map(url => new Promise(resolve => {
    const img = new Image();
    img.onload = () => {
      if (typeof img.decode === 'function') img.decode().catch(() => {}).finally(resolve);
      else resolve();
    };
    img.onerror = resolve;
    img.src = url;
  })));
  await waitTwoFrames();
}

let nameFontCss = null;

/** An SVG drawn as an image cannot use the page's fonts, so the font goes inside it. */
function embeddedNameFont() {
  nameFontCss ??= (async () => {
    const res = await fetch(NAME_FONT_URL);
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    const data = bytesToBase64(new Uint8Array(await res.arrayBuffer()));
    return `@font-face { font-family: 'Fredoka'; font-weight: 600; src: url('data:font/woff2;base64,${data}') format('woff2'); }`;
  })().catch(e => {
    console.warn('could not embed the font of the names:', e);
    nameFontCss = null;
    return '';
  });
  return nameFontCss;
}

/**
 * Renders a self-contained `<svg>` to PNG and returns its base64 string.
 * Uses `data:image/svg+xml;base64,...` so WKWebView (macOS) and WebView2 (Windows)
 * never taint the canvas. When `transparent` is false (default), fills a white background.
 */
export async function renderPageSvgToPngBase64(svgNode, widthPx, heightPx, { transparent = false } = {}) {
  await waitForEmbeddedImages(svgNode);
  const clone = svgNode.cloneNode(true);
  clone.setAttribute('xmlns', SVG_NS);
  clone.setAttribute('width', String(widthPx));
  clone.setAttribute('height', String(heightPx));
  const fontStyle = document.createElementNS(SVG_NS, 'style');
  fontStyle.textContent = await embeddedNameFont();
  clone.prepend(fontStyle);
  const xml = new XMLSerializer().serializeToString(clone);
  const svgUrl = 'data:image/svg+xml;base64,' + bytesToBase64(new TextEncoder().encode(xml));

  const img = new Image();
  await new Promise((resolve, reject) => {
    img.onload = resolve;
    img.onerror = () => reject(new Error('SVG画像の読み込みに失敗しました'));
    img.src = svgUrl;
  });
  if (typeof img.decode === 'function') {
    await img.decode().catch(() => {});
  }
  await waitTwoFrames();

  const canvas = document.createElement('canvas');
  canvas.width = widthPx;
  canvas.height = heightPx;
  const ctx = canvas.getContext('2d');
  if (!transparent) {
    ctx.fillStyle = '#FFFFFF';
    ctx.fillRect(0, 0, widthPx, heightPx);
  }
  ctx.drawImage(img, 0, 0, widthPx, heightPx);

  const blob = await new Promise((resolve, reject) => {
    canvas.toBlob(b => (b ? resolve(b) : reject(new Error('PNGデータの生成に失敗しました'))), 'image/png');
  });
  const buf = new Uint8Array(await blob.arrayBuffer());
  return bytesToBase64(buf);
}
