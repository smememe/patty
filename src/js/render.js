// Draws a layout as SVG. Every control gets data-control (its id).
// Like the Stream Deck app, what a control does is written on the control itself, because the
// FM-1 has too many keys for a list to be readable.

import { ICONS } from './icon-data.js';
import { darkenHex } from './device-themes.js';
import { MASTER, SIDES } from './preset.js';

const NS = 'http://www.w3.org/2000/svg';
/** Lucide draws at 2; a little heavier reads better on the small controls. */
export const ICON_STROKE = 2.5;

/** The four faces of a chamfer of width `bw` along a rounded rect, mitred in the middle of its corners. */
function bevelFaces({ x, y, w, h, r = 0 }, bw) {
  const inner = Math.max(0, r - bw);
  const n = v => Math.round(v * 100) / 100;
  // Each face is drawn as the top one, then turned: `at` maps its (along, inward) to the page.
  const face = (length, at) => {
    const p = (along, inward) => at(along, inward).map(n).join(' ');
    const o = r * (1 - Math.SQRT1_2);
    const i = Math.max(r, bw) - inner * Math.SQRT1_2;
    const e = Math.max(r, bw);
    return `M${p(o, o)}A${r} ${r} 0 0 1 ${p(r, 0)}L${p(length - r, 0)}A${r} ${r} 0 0 1 ${p(length - o, o)}`
      + `L${p(length - i, i)}A${n(inner)} ${n(inner)} 0 0 0 ${p(length - e, bw)}L${p(e, bw)}A${n(inner)} ${n(inner)} 0 0 0 ${p(i, i)}Z`;
  };
  return {
    top: face(w, (a, d) => [x + a, y + d]),
    right: face(h, (a, d) => [x + w - d, y + a]),
    bottom: face(w, (a, d) => [x + w - a, y + h - d]),
    left: face(h, (a, d) => [x + d, y + h - a]),
  };
}

function el(name, attrs, text) {
  const e = document.createElementNS(NS, name);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, String(v));
  if (text != null) e.textContent = text;
  return e;
}

function label(x, y, text, cls) {
  return el('text', { x, y, class: cls, 'text-anchor': 'middle', 'dominant-baseline': 'central' }, text);
}

/** Rough text width: CJK and symbols are about one em, Latin about 0.6 em. */
export function textWidth(s, size) {
  let w = 0;
  for (const ch of s) w += /[\u0000-ɏ]/.test(ch) ? 0.6 : 1;
  return w * size;
}

/** The start of `s` up to where what is drawn, spaces aside, becomes wider than `limit`; all of `s` when it never does. */
function clipToWidth(s, size, limit) {
  let w = 0;
  let end = 0;
  for (const ch of s) {
    end += ch.length;
    if (ch !== ' ' && ch !== '\u3000') w += textWidth(ch, size);
    if (w > limit) return s.slice(0, end);
  }
  return s;
}

/** Shrinks the font down to minSize, then cuts the text with an ellipsis, to fit maxWidth. */
export function fit(s, maxWidth, size, minSize = 9) {
  let z = size;
  while (z > minSize && textWidth(s, z) > maxWidth) z -= 1;
  if (textWidth(s, z) <= maxWidth) return { text: s, size: z };
  let t = clipToWidth(s, z, maxWidth);
  while (t.length > 1 && textWidth(t + '…', z) > maxWidth) t = t.slice(0, -1);
  return { text: t + '…', size: z };
}

const HEX_COLOR_RE = /^#[0-9a-fA-F]{6}$/;

/** Returns true when `s` is a valid `#RRGGBB` hex colour string. */
export function isHexColor(s) {
  return typeof s === 'string' && HEX_COLOR_RE.test(s.trim());
}

function parseHexRgb(hex) {
  if (!isHexColor(hex)) return null;
  const n = parseInt(hex.trim().slice(1), 16);
  return { r: (n >> 16) & 0xff, g: (n >> 8) & 0xff, b: n & 0xff };
}

function relLuminance(hex) {
  const rgb = parseHexRgb(hex);
  if (!rgb) return 1;
  const lin = c => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
  };
  return 0.2126 * lin(rgb.r) + 0.7152 * lin(rgb.g) + 0.0722 * lin(rgb.b);
}

function hexContrastRatio(a, b) {
  const la = relLuminance(a);
  const lb = relLuminance(b);
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

/** Converts `#RRGGBB` to an sRGB luminance grayscale `#YYYYYY`. */
export function hexToGrayscale(hex) {
  const rgb = parseHexRgb(hex);
  if (!rgb) return null;
  const y = Math.max(0, Math.min(255, Math.round(0.2126 * rgb.r + 0.7152 * rgb.g + 0.0722 * rgb.b)));
  const h = y.toString(16).padStart(2, '0').toUpperCase();
  return `#${h}${h}${h}`;
}

/** Picks `#FFFFFF` when contrast against white is >= 3.0:1, otherwise `#000000`. */
export function autoHighlightTextColor(bgHex) {
  return hexContrastRatio(bgHex, '#FFFFFF') >= 3.0 ? '#FFFFFF' : '#000000';
}

/**
 * Resolves final `{ bg, text, border }` colours for a highlight band.
 * Text colour is always chosen automatically for highest WCAG contrast against `bg`.
 * In monochrome mode, converts `bg` to grayscale first.
 * When `surfaceBg` is provided and contrast between the resolved band colour and `surfaceBg`
 * is below 1.5:1, adds a subtle `border` colour so the band stays distinct from the surface.
 */
export function resolveHighlightStyle({ bg, monochrome = false, surfaceBg = null } = {}) {
  if (!isHexColor(bg)) return null;
  const cleanBg = bg.trim().toUpperCase();
  const cleanSurface = isHexColor(surfaceBg) ? surfaceBg.trim().toUpperCase() : null;
  const finalBg = monochrome ? hexToGrayscale(cleanBg) : cleanBg;
  const finalText = autoHighlightTextColor(finalBg);
  const border = cleanSurface && hexContrastRatio(finalBg, cleanSurface) < 1.5
    ? (relLuminance(cleanSurface) < 0.25 ? '#A0A0A0' : '#999999')
    : null;
  return { bg: finalBg, text: finalText, border };
}

/**
 * Validates an explicit code-point highlight range `[start, end)` against `text`.
 * Returns `{ start, end }` when `highlightBg` is a valid colour and `0 <= start < end <= chars.length`;
 * otherwise returns `null` (no highlight). Brackets `[` `]` are treated as ordinary characters.
 */
export function resolveHighlightRange(text, start, end, highlightBg) {
  if (typeof text !== 'string' || !text || !isHexColor(highlightBg)) return null;
  if (!Number.isInteger(start) || !Number.isInteger(end)) return null;
  const len = Array.from(text).length;
  if (start < 0 || start >= end || end > len) return null;
  return { start, end };
}

/** Converts a UTF-16 code-unit offset (e.g. `input.selectionStart`) into a Unicode code-point index. */
export function utf16ToCodePointOffset(str, utf16Offset) {
  const clamped = Math.max(0, Math.min(str.length, utf16Offset ?? 0));
  return Array.from(str.slice(0, clamped)).length;
}

/**
 * Adjusts a code-point highlight range `{ start, end }` after `oldText` is edited into `newText`.
 * - Edits before the range shift it.
 * - Edits inside the range expand or shrink it.
 * - Deleting all characters covered by the range removes the highlight (`null`).
 */
export function adjustHighlightRange(oldText, newText, range) {
  if (!range || !Number.isInteger(range.start) || !Number.isInteger(range.end)) return null;
  const oldChars = Array.from(oldText ?? '');
  const newChars = Array.from(newText ?? '');
  const { start: s, end: e } = range;
  if (s < 0 || s >= e || e > oldChars.length) return null;
  if (oldText === newText) return { start: s, end: e };

  const minLen = Math.min(oldChars.length, newChars.length);
  let prefix = 0;
  while (prefix < minLen && oldChars[prefix] === newChars[prefix]) prefix += 1;

  let suffix = 0;
  const maxSuffix = minLen - prefix;
  while (
    suffix < maxSuffix
    && oldChars[oldChars.length - 1 - suffix] === newChars[newChars.length - 1 - suffix]
  ) {
    suffix += 1;
  }

  const editStart = prefix;
  const oldEditEnd = oldChars.length - suffix;
  const newEditEnd = newChars.length - suffix;
  const delta = newEditEnd - oldEditEnd;

  let ns = s;
  let ne = e;
  if (oldEditEnd <= s) {
    ns = s + delta;
    ne = e + delta;
  } else if (editStart >= e) {
    // Edit is strictly after the range: keep unchanged.
  } else if (editStart <= s && oldEditEnd >= e) {
    // Entire highlighted span was replaced or deleted.
    return null;
  } else if (editStart >= s && oldEditEnd <= e) {
    // Edit strictly inside the range: expand or shrink.
    ne = e + delta;
  } else if (editStart < s) {
    // Overlap across the start boundary.
    ns = newEditEnd;
    ne = e + delta;
  } else {
    // Overlap across the end boundary.
    ne = editStart;
  }

  if (ns < 0 || ns >= ne || ne > newChars.length) return null;
  return { start: ns, end: ne };
}

/**
 * Remaps a code-point highlight range `{ start, end }` from `rawText` to `rawText.trim()`.
 * Unlike `adjustHighlightRange` (single-span edit), this handles leading and trailing spaces
 * being trimmed at the same time.
 */
export function remapHighlightRangeForTrim(rawText, range) {
  if (typeof rawText !== 'string' || !range || !Number.isInteger(range.start) || !Number.isInteger(range.end)) {
    return null;
  }
  const rawChars = Array.from(rawText);
  if (range.start < 0 || range.start >= range.end || range.end > rawChars.length) return null;
  const trimmed = rawText.trim();
  if (!trimmed) return null;
  const trimmedChars = Array.from(trimmed);
  const leadTrim = Array.from(rawText.slice(0, rawText.length - rawText.trimStart().length)).length;
  const ns = Math.max(0, range.start - leadTrim);
  const ne = Math.min(trimmedChars.length, range.end - leadTrim);
  return ns < ne ? { start: ns, end: ne } : null;
}

function appendHighlightedLine(g, cx, y, line, size, cls, hlSpan, hlStyle, maxWidth, fullTitle = null) {
  if (!hlSpan || !hlStyle || hlSpan.start >= hlSpan.end) {
    const t = label(cx, y, line, cls);
    t.setAttribute('font-size', size);
    if (fullTitle) t.append(el('title', {}, fullTitle));
    g.append(t);
    return;
  }
  const chars = [...line];
  const sIdx = Math.max(0, Math.min(chars.length, hlSpan.start));
  const eIdx = Math.max(sIdx, Math.min(chars.length, hlSpan.end));
  if (sIdx >= eIdx) {
    const t = label(cx, y, line, cls);
    t.setAttribute('font-size', size);
    if (fullTitle) t.append(el('title', {}, fullTitle));
    g.append(t);
    return;
  }
  const pre = chars.slice(0, sIdx).join('');
  const mid = chars.slice(sIdx, eIdx).join('');
  const post = chars.slice(eIdx).join('');
  const wPre = textWidth(pre, size);
  const wMid = textWidth(mid, size);
  const wPost = textWidth(post, size);
  const padX = Math.max(1.2, size * 0.14);
  const padY = Math.max(0.7, size * 0.08);
  const rectH = size * 1.06 + padY * 2;
  const rx = Math.min(3, rectH / 2);
  const gapLeft = pre ? padX : 0;
  const gapRight = post ? padX : 0;
  const totalW = wPre + gapLeft + wMid + gapRight + wPost;
  const x0 = cx - totalW / 2;

  if (pre) {
    const tPre = label(x0 + wPre / 2, y, pre, cls);
    tPre.setAttribute('font-size', size);
    if (fullTitle) tPre.append(el('title', {}, fullTitle));
    g.append(tPre);
  }

  const midLeft = x0 + wPre + gapLeft;
  const maxHalf = Number.isFinite(maxWidth) ? maxWidth / 2 : Infinity;
  const leftBound = cx - maxHalf;
  const rightBound = cx + maxHalf;
  const rectLeft = Math.max(leftBound, midLeft - padX);
  const rectRight = Math.min(rightBound, midLeft + wMid + padX);
  const rectW = Math.max(wMid, rectRight - rectLeft);
  const rectAttrs = {
    x: rectLeft,
    y: y - rectH / 2,
    width: rectW,
    height: rectH,
    rx,
    ry: rx,
    fill: hlStyle.bg,
    class: 'assign-hl-bg',
  };
  if (hlStyle.border) {
    rectAttrs.stroke = hlStyle.border;
    rectAttrs['stroke-width'] = 0.7;
  }
  g.append(el('rect', rectAttrs));

  const tMid = label(midLeft + wMid / 2, y, mid, `${cls} assign-hl-text`);
  tMid.setAttribute('font-size', size);
  tMid.setAttribute('fill', hlStyle.text);
  tMid.setAttribute('style', `fill:${hlStyle.text};`);
  if (!pre && fullTitle) tMid.append(el('title', {}, fullTitle));
  g.append(tMid);

  if (post) {
    const tPost = label(midLeft + wMid + gapRight + wPost / 2, y, post, cls);
    tPost.setAttribute('font-size', size);
    g.append(tPost);
  }
}

function appendFitted(g, cx, y, s, maxWidth, size, cls, minSize = 9, hlRange = null, hlStyle = null, fullTitle = null) {
  if (!hlRange || !hlStyle) {
    const t = fitted(cx, y, s, maxWidth, size, cls, minSize);
    if (fullTitle) t.append(el('title', {}, fullTitle));
    g.append(t);
    return;
  }
  const f = fit(s, maxWidth, size, minSize);
  let span = null;
  if (f.text === s) {
    span = hlRange;
  } else {
    const keptLen = [...f.text].length - 1; // exclude trailing `…`
    if (hlRange.start < keptLen) {
      span = { start: hlRange.start, end: Math.min(hlRange.end, keptLen) };
    }
  }
  appendHighlightedLine(g, cx, y, f.text, f.size, cls, span, hlStyle, maxWidth, fullTitle ?? (f.text !== s ? s : null));
}

/** The name of the action set below the MASTER knob: cut out of a band and larger, as it stands above the actions, whose names are
    below the other knobs. As wide as fits beside those: eight letters at the full size, all ten at the smallest. */
function appendKnobTitle(g, cx, top, s, deviceTheme) {
  const f = fit(s, 114, 14, 11), h = Math.round(f.size * 1.5), cy = top + h / 2;
  const w = textWidth(f.text, f.size) + (f.text.match(/[A-Z]/g)?.length ?? 0) * f.size * 0.15 + 8; // capitals are wider
  g.append(el('rect', { x: cx - w / 2, y: cy - h / 2, width: w, height: h, rx: 4, fill: deviceTheme?.ink ?? '#111111' }));
  const t = label(cx, cy, f.text, 'assign');
  t.setAttribute('font-size', f.size);
  t.style.fill = deviceTheme?.body ?? '#FFFFFF';
  t.style.fontWeight = 800;
  if (f.text !== s) t.append(el('title', {}, s));
  g.append(t);
}

function fitted(x, y, s, maxWidth, size, cls, minSize = 9) {
  const f = fit(s, maxWidth, size, minSize);
  const t = label(x, y, f.text, cls);
  t.setAttribute('font-size', f.size);
  if (f.text !== s) t.append(el('title', {}, s));
  return t;
}

const NO_LINE_START = new Set([...'ーぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮ、。，．・：；？！゛゜々）」』】〉》']);
const NO_LINE_END = new Set([...'（「『【〈《']);
const ATTACH_PREV_PARTICLES = new Set([...'のをにはがへとでやも']);
const NUMBER_RUN_RE = /^[0-9０-９.,]+$/;
const ASCII_WORD_RE = /^[A-Za-z]+$/;

let cachedJaSegmenter;
function defaultJaWordSegmenter(text) {
  if (cachedJaSegmenter === undefined) {
    cachedJaSegmenter = (typeof Intl !== 'undefined' && typeof Intl.Segmenter === 'function')
      ? new Intl.Segmenter('ja', { granularity: 'word' })
      : null;
  }
  if (!cachedJaSegmenter) return null;
  const out = [];
  for (const part of cachedJaSegmenter.segment(text)) {
    if (part.segment) out.push(part.segment);
  }
  return out;
}

/** Splits `text` into kinsoku-safe character atoms so no break violates start/end rules. */
function kinsokuCharAtoms(text) {
  const chars = [...text];
  const atoms = [];
  for (const ch of chars) {
    if (atoms.length > 0 && NO_LINE_START.has(ch)) {
      atoms[atoms.length - 1] += ch;
    } else if (atoms.length > 0 && NO_LINE_END.has([...atoms[atoms.length - 1]].at(-1))) {
      atoms[atoms.length - 1] += ch;
    } else {
      atoms.push(ch);
    }
  }
  return atoms;
}

/**
 * Merges raw word segments into natural Japanese wrap chunks:
 * - Keeps ASCII letter runs together (`Cmd`, `Shift`).
 * - Keeps number runs + immediately following unit/word together (`1ピクセル`, `10px`, `50%`).
 * - Enforces line-start / line-end kinsoku across chunk boundaries.
 * - Attaches 1-character chunks to an adjacent chunk (particles attach left; others attach right).
 */
function buildWordChunks(text, segmenterFn) {
  const raw = segmenterFn ? segmenterFn(text) : null;
  if (!raw) return null;

  // 1) Coalesce adjacent ASCII letter runs and adjacent number runs.
  const merged = [];
  for (const seg of raw) {
    if (!seg) continue;
    const prev = merged[merged.length - 1];
    if (prev && ASCII_WORD_RE.test(prev) && ASCII_WORD_RE.test(seg)) {
      merged[merged.length - 1] += seg;
    } else if (prev && NUMBER_RUN_RE.test(prev) && NUMBER_RUN_RE.test(seg)) {
      merged[merged.length - 1] += seg;
    } else {
      merged.push(seg);
    }
  }

  // 2) Bind number runs to their immediately following unit/word (e.g. `1` + `ピクセル` -> `1ピクセル`).
  const numBound = [];
  for (let i = 0; i < merged.length; i += 1) {
    const cur = merged[i];
    if (NUMBER_RUN_RE.test(cur) && i + 1 < merged.length) {
      numBound.push(cur + merged[i + 1]);
      i += 1;
    } else {
      numBound.push(cur);
    }
  }

  // 3) Apply kinsoku across chunk boundaries.
  const kinsoku = [];
  for (const seg of numBound) {
    const chars = [...seg];
    if (kinsoku.length > 0 && NO_LINE_START.has(chars[0])) {
      kinsoku[kinsoku.length - 1] += seg;
    } else if (kinsoku.length > 0 && NO_LINE_END.has([...kinsoku[kinsoku.length - 1]].at(-1))) {
      kinsoku[kinsoku.length - 1] += seg;
    } else {
      kinsoku.push(seg);
    }
  }

  // 4) Attach 1-char chunks to adjacent chunks so fragments like `レ|イヤー` or `太|く` stay together.
  const out = [];
  let i = 0;
  while (i < kinsoku.length) {
    const seg = kinsoku[i];
    if ([...seg].length === 1 && kinsoku.length > 1) {
      if (ATTACH_PREV_PARTICLES.has(seg) && out.length > 0) {
        out[out.length - 1] += seg;
        i += 1;
      } else if (i + 1 < kinsoku.length) {
        out.push(seg + kinsoku[i + 1]);
        i += 2;
      } else if (out.length > 0) {
        out[out.length - 1] += seg;
        i += 1;
      } else {
        out.push(seg);
        i += 1;
      }
    } else {
      out.push(seg);
      i += 1;
    }
  }
  return out;
}

/**
 * Finds the best balanced line split of `units` (`{ text, joinBefore, isSpaceBreak }`)
 * into `minLines..=maxLines` lines at font size `z`, preferring space breaks, fewer lines,
 * and even line widths while forbidding 1-character last lines and kinsoku violations.
 */
function findOptimalWrap(units, z, maxWidth, minLines, maxLines, boxH, lineHeightFactor, totalChars) {
  const n = units.length;
  if (n === 0) return null;

  // Build line string for units[start..end] (leading/trailing spaces are stripped on line breaks).
  const lineText = (start, end) => {
    let out = units[start].text;
    for (let i = start + 1; i < end; i += 1) {
      if (units[i].joinBefore) out += units[i].joinBefore;
      out += units[i].text;
    }
    return out;
  };

  const hasAnySpace = units.some(u => u.isSpaceBreak);
  const hasAnyHighlight = units.some(u => u.isHighlightStart);

  // dp[k][i] = best { cost, prev } partitioning units[0..i] into k lines.
  const maxK = Math.min(maxLines, n);
  const dp = Array.from({ length: maxK + 1 }, () => new Array(n + 1).fill(null));
  dp[0][0] = { cost: 0, prev: -1, widths: [] };

  for (let k = 1; k <= maxK; k += 1) {
    if (k * z * lineHeightFactor > boxH) break;
    for (let end = k; end <= n; end += 1) {
      let best = null;
      for (let start = k - 1; start < end; start += 1) {
        const prevState = dp[k - 1][start];
        if (!prevState) continue;
        const txt = lineText(start, end);
        const w = textWidth(txt, z);
        if (w > maxWidth) continue;
        const chars = [...txt];
        if (start > 0 && NO_LINE_START.has(chars[0])) continue;
        if (end < n && NO_LINE_END.has(chars[chars.length - 1])) continue;
        if (end === n && k >= 2 && totalChars >= 2 && chars.length < 2) continue;

        // Space breaks cost 0; non-space breaks incur a large penalty when manual spaces exist.
        const breakPenalty = (start > 0 && hasAnySpace && !units[start].isSpaceBreak) ? 1e9 : 0;
        // Prefer breaking right before a highlight span over breaking elsewhere.
        const hlPenalty = (start > 0 && hasAnyHighlight && !units[start].isHighlightStart && !units[start].isSpaceBreak) ? 5e4 : 0;
        const widths = [...prevState.widths, w];
        let balanceCost = 0;
        if (end === n) {
          const avg = widths.reduce((a, b) => a + b, 0) / widths.length;
          balanceCost = widths.reduce((a, b) => a + (b - avg) * (b - avg), 0);
        }
        const totalCost = prevState.cost + breakPenalty + hlPenalty + (end === n ? k * 1e6 + balanceCost : 0);
        if (!best || totalCost < best.cost) {
          best = { cost: totalCost, prev: start, widths };
        }
      }
      dp[k][end] = best;
    }
  }

  let bestK = -1;
  let bestFinal = null;
  for (let k = minLines; k <= maxK; k += 1) {
    const cand = dp[k][n];
    if (cand && (!bestFinal || cand.cost < bestFinal.cost)) {
      bestFinal = cand;
      bestK = k;
    }
  }
  if (bestK < 0) return null;

  const lines = new Array(bestK);
  const hlSpans = new Array(bestK);
  let curEnd = n;
  for (let k = bestK; k >= 1; k -= 1) {
    const start = dp[k][curEnd].prev;
    lines[k - 1] = lineText(start, curEnd);
    hlSpans[k - 1] = computeLineHlSpan(units, start, curEnd);
    curEnd = start;
  }
  return { lines, hlSpans };
}

function computeLineHlSpan(units, start, end) {
  let pos = 0;
  let hlStart = -1;
  let hlEnd = -1;
  for (let i = start; i < end; i += 1) {
    if (i > start && units[i].joinBefore) pos += [...units[i].joinBefore].length;
    const len = [...units[i].text].length;
    if (units[i].isHighlight) {
      if (hlStart < 0) hlStart = pos;
      hlEnd = pos + len;
    }
    pos += len;
  }
  return hlStart >= 0 && hlEnd > hlStart ? { start: hlStart, end: hlEnd } : null;
}

/**
 * Wraps `s` into up to `maxLines` lines within `maxWidth` and `boxH`:
 * 1) Prefers a single line at >= 9px whenever the full text fits on one line.
 * 2) Otherwise picks the largest font size from `size` down to `minSize` where
 *    lines respect manual spaces, Japanese word boundaries, kinsoku rules,
 *    no 1-character last line, `maxWidth`, and `boxH`.
 * 3) Truncates the last line with `…` only if it still does not fit at `minSize`.
 *
 * `opts.segmenter`: optional `(text: string) => string[] | null` override for testing
 * (pass `null` to simulate environments without `Intl.Segmenter`).
 * `opts.largest`: the largest text that fits, on as many lines as that takes. Words stay whole down to
 * WHOLE_WORDS_MIN; below that one is split instead.
 */
const WHOLE_WORDS_MIN = 9.5;
/** Of a name on a device drawing. A large pad has room for more, but that is harder to read at a glance. */
const LARGEST_NAME = 15;
/** Lowers the icon and the name of a key, so that a short name does not leave all the room below it. */
const EVEN_ROW_DROP = 5;
const LARGEST_PAD_NAME = 17;

/** Like the default, but a name can also be broken after a `_`. The same text is asked for at every size. */
function segmenterForLargest() {
  const known = new Map();
  return text => {
    if (!known.has(text)) known.set(text, defaultJaWordSegmenter(text)?.flatMap(s => s.split(/(?<=_)(?=[^_])/)) ?? null);
    return known.get(text);
  };
}

export function wrapTextLines(text, maxWidth, size, maxLines, minSize = 7, boxH = Infinity, opts = {}) {
  // A saved text can be thousands of characters long. What lies past one line more than can ever fit only costs time.
  const s = clipToWidth(text, minSize, maxWidth * (Math.max(1, maxLines) + 1));
  const lineHeightFactor = 1.18;
  // Scale single-line preference only for control labels (`proportionalOneLineMin: true`) so
  // cheatsheet headers keep their exact 1-line threshold while big pads wrap into larger 2-3 lines.
  const oneLineMin = opts.proportionalOneLineMin
    ? Math.max(minSize, 9, Math.min(size, Math.round(size * 0.75)))
    : Math.max(minSize, 9);
  const largest = Boolean(opts.largest);
  const segFn = Object.hasOwn(opts, 'segmenter') ? opts.segmenter : largest ? segmenterForLargest() : defaultJaWordSegmenter;
  const hlRange = opts.highlightRange && opts.highlightRange.end > opts.highlightRange.start
    ? opts.highlightRange
    : null;

  // 1) Prefer a single line at >= oneLineMin if it fits in width and height (spaces stay intact).
  for (let z = size; z >= (largest ? size : oneLineMin); z -= 1) {
    if (textWidth(s, z) <= maxWidth && z * lineHeightFactor <= boxH) {
      return { lines: [s], size: z, truncated: false, hlSpans: [hlRange] };
    }
  }

  if (maxLines <= 1) {
    const zMax = Number.isFinite(boxH) ? Math.min(size, Math.floor(boxH / lineHeightFactor)) : size;
    const f = fit(s, maxWidth, Math.max(minSize, zMax), minSize);
    let span = null;
    if (hlRange) {
      if (f.text === s) span = hlRange;
      else {
        const kept = [...f.text].length - 1;
        if (hlRange.start < kept) span = { start: hlRange.start, end: Math.min(hlRange.end, kept) };
      }
    }
    return { lines: [f.text], size: f.size, truncated: f.text !== s, hlSpans: [span] };
  }

  // Build sections with exact character offsets so `hlRange` maps cleanly onto units.
  const allChars = [...s];
  let leadSpaces = 0;
  while (leadSpaces < allChars.length && (allChars[leadSpaces] === ' ' || allChars[leadSpaces] === '\u3000')) leadSpaces += 1;
  let trailEnd = allChars.length;
  while (trailEnd > leadSpaces && (allChars[trailEnd - 1] === ' ' || allChars[trailEnd - 1] === '\u3000')) trailEnd -= 1;

  const sections = [];
  if (leadSpaces < trailEnd) {
    let idx = leadSpaces;
    let pendingSep = '';
    while (idx < trailEnd) {
      let sepStart = idx;
      while (idx < trailEnd && (allChars[idx] === ' ' || allChars[idx] === '\u3000')) idx += 1;
      if (idx > sepStart) {
        pendingSep = allChars.slice(sepStart, idx).join('');
        continue;
      }
      const secStart = idx;
      while (idx < trailEnd && allChars[idx] !== ' ' && allChars[idx] !== '\u3000') idx += 1;
      sections.push({
        text: allChars.slice(secStart, idx).join(''),
        charStart: secStart,
        charEnd: idx,
        sepBefore: pendingSep,
      });
      pendingSep = '';
    }
  }
  const effectiveSections = sections.length > 0
    ? sections
    : [{ text: s, charStart: 0, charEnd: allChars.length, sepBefore: '' }];
  const totalChars = effectiveSections.reduce((sum, x) => sum + (x.charEnd - x.charStart), 0);

  const pushPieces = (units, pieces, z, allowSplitOversized, isHighlight, markHlStart, isSpaceFirst, sepBefore) => {
    let first = true;
    for (const piece of pieces) {
      let subPieces;
      if (textWidth(piece, z) > maxWidth) {
        if (!allowSplitOversized) return false;
        subPieces = kinsokuCharAtoms(piece);
      } else {
        subPieces = [piece];
      }
      for (const sp of subPieces) {
        units.push({
          text: sp,
          joinBefore: first && isSpaceFirst ? sepBefore : '',
          isSpaceBreak: first && isSpaceFirst,
          isHighlight,
          isHighlightStart: first && markHlStart,
        });
        first = false;
      }
    }
    return true;
  };

  const buildUnitsForSize = (z, allowSplitOversized) => {
    const units = [];
    for (let si = 0; si < effectiveSections.length; si += 1) {
      const { text, charStart, charEnd, sepBefore } = effectiveSections[si];
      const hasSpaceBefore = si > 0;

      if (hlRange && hlRange.start < charEnd && hlRange.end > charStart) {
        // Split section into [beforeHl, hlPart, afterHl]; keep hlPart as one intact chunk.
        const secChars = [...text];
        const relStart = Math.max(0, hlRange.start - charStart);
        const relEnd = Math.min(secChars.length, hlRange.end - charStart);
        const beforeStr = secChars.slice(0, relStart).join('');
        const hlStr = secChars.slice(relStart, relEnd).join('');
        const afterStr = secChars.slice(relEnd).join('');
        let spaceUsed = false;

        if (beforeStr) {
          const chunks = buildWordChunks(beforeStr, segFn) ?? kinsokuCharAtoms(beforeStr);
          if (!pushPieces(units, chunks, z, allowSplitOversized, false, false, hasSpaceBefore, sepBefore)) return null;
          spaceUsed = true;
        }
        if (hlStr) {
          const markStart = hlRange.start === charStart + relStart && units.length > 0;
          const whole = !largest || textWidth(hlStr, z) <= maxWidth;
          const pieces = whole ? [hlStr] : buildWordChunks(hlStr, segFn) ?? [hlStr];
          if (!pushPieces(units, pieces, z, allowSplitOversized, true, markStart, hasSpaceBefore && !spaceUsed, sepBefore)) return null;
          spaceUsed = true;
        }
        if (afterStr) {
          const chunks = buildWordChunks(afterStr, segFn) ?? kinsokuCharAtoms(afterStr);
          if (!pushPieces(units, chunks, z, allowSplitOversized, false, false, hasSpaceBefore && !spaceUsed, sepBefore)) return null;
        }
      } else {
        const chunks = buildWordChunks(text, segFn) ?? kinsokuCharAtoms(text);
        if (!pushPieces(units, chunks, z, allowSplitOversized, false, false, hasSpaceBefore, sepBefore)) return null;
      }
    }
    return units;
  };

  // 2) Manual-space-only pass first (when spaces exist), then intact word chunks, then char-split oversized chunks.
  const hasSpaces = effectiveSections.length > 1;
  const passes = hasSpaces ? ['space-only', 'word-intact', 'word-split'] : ['word-intact', 'word-split'];
  const sizes = (min, step) => Array.from({ length: Math.floor((size - min) / step) + 1 }, (_, i) => size - i * step);
  const tries = largest
    ? [
        ...sizes(WHOLE_WORDS_MIN, 0.5).flatMap(z => passes.slice(0, -1).map(mode => [mode, z])),
        ...sizes(minSize, 0.5).map(z => ['word-split', z]),
      ]
    : passes.flatMap(mode => sizes(minSize, 1).map(z => [mode, z]));
  for (const [mode, z] of tries) {
    let units;
    if (mode === 'space-only') {
      if (effectiveSections.some(sec => textWidth(sec.text, z) > maxWidth)) continue;
      // Skip space-only if a highlight range starts inside a section without a space before it
      // (allow space-only only when highlight does not cross a section or starts cleanly).
      if (hlRange && effectiveSections.some(sec => hlRange.start > sec.charStart && hlRange.start < sec.charEnd)) continue;
      units = effectiveSections.map((sec, si) => ({
        text: sec.text,
        joinBefore: si > 0 ? sec.sepBefore : '',
        isSpaceBreak: si > 0,
        isHighlight: Boolean(hlRange && hlRange.start <= sec.charStart && hlRange.end >= sec.charEnd),
        isHighlightStart: Boolean(hlRange && hlRange.start === sec.charStart && si > 0),
      }));
    } else {
      units = buildUnitsForSize(z, mode === 'word-split');
    }
    if (!units) continue;
    const minL = largest || z < oneLineMin ? 1 : 2;
    const found = findOptimalWrap(units, z, maxWidth, minL, maxLines, boxH, lineHeightFactor, totalChars);
    if (found) {
      return { lines: found.lines, size: z, truncated: false, hlSpans: found.hlSpans };
    }
  }

  // 3) Fallback at minSize: wrap by word chunks (splitting a chunk into kinsoku-safe atoms
  //    only when that single chunk exceeds maxWidth) and place `…` at a chunk boundary.
  const z = minSize;
  const effectiveMaxLines = Number.isFinite(boxH)
    ? Math.max(1, Math.min(maxLines, Math.floor(boxH / (z * lineHeightFactor))))
    : maxLines;
  const fallbackUnits = buildUnitsForSize(z, true) ?? [];
  const joinUnits = (start, end) => {
    let out = fallbackUnits[start].text;
    for (let i = start + 1; i < end; i += 1) {
      if (fallbackUnits[i].joinBefore) out += fallbackUnits[i].joinBefore;
      out += fallbackUnits[i].text;
    }
    return out;
  };

  const lines = [];
  const hlSpans = [];
  let idx = 0;
  for (let lineIdx = 0; lineIdx < effectiveMaxLines - 1 && idx < fallbackUnits.length; lineIdx += 1) {
    let end = idx;
    while (end < fallbackUnits.length) {
      const cand = joinUnits(idx, end + 1);
      if (end > idx && textWidth(cand, z) > maxWidth) break;
      end += 1;
    }
    while (end > idx + 1) {
      const txt = joinUnits(idx, end);
      const lastCh = [...txt].at(-1);
      const nextCh = end < fallbackUnits.length ? [...fallbackUnits[end].text][0] : null;
      if (NO_LINE_END.has(lastCh) || (nextCh && NO_LINE_START.has(nextCh))) {
        end -= 1;
      } else {
        break;
      }
    }
    lines.push(joinUnits(idx, end));
    hlSpans.push(computeLineHlSpan(fallbackUnits, idx, end));
    idx = end;
  }

  if (idx < fallbackUnits.length) {
    const rest = joinUnits(idx, fallbackUnits.length);
    if (textWidth(rest, z) <= maxWidth) {
      lines.push(rest);
      hlSpans.push(computeLineHlSpan(fallbackUnits, idx, fallbackUnits.length));
      return { lines, size: z, truncated: false, hlSpans };
    }
    let end = idx;
    while (end < fallbackUnits.length) {
      const cand = joinUnits(idx, end + 1);
      if (textWidth(cand + '…', z) > maxWidth) break;
      end += 1;
    }
    if (end > idx) {
      lines.push(joinUnits(idx, end) + '…');
      hlSpans.push(computeLineHlSpan(fallbackUnits, idx, end));
    } else {
      const atoms = kinsokuCharAtoms(fallbackUnits[idx].text);
      let acc = '';
      for (const a of atoms) {
        if (acc && textWidth(acc + a + '…', z) > maxWidth) break;
        acc += a;
      }
      const outTxt = acc ? `${acc}…` : fit(fallbackUnits[idx].text, maxWidth, z, z).text;
      lines.push(outTxt);
      const keptLen = Math.max(0, [...outTxt].length - 1);
      hlSpans.push(fallbackUnits[idx].isHighlight && keptLen > 0 ? { start: 0, end: keptLen } : null);
    }
    return { lines, size: z, truncated: true, hlSpans };
  }
  return { lines, size: z, truncated: false, hlSpans };
}

/** Whether every line, centred in the control `c` with corners of radius `r`, keeps off its round ends. */
function staysInside({ lines, size }, top, { c, r }) {
  const gap = 2;
  return lines.every((line, i) => {
    const middle = top + (i + 0.5) * size * 1.18 - c.y;
    const nearest = Math.min(middle - size * 0.42, c.h - middle - size * 0.42);
    const into = Math.max(0, r - nearest);
    const half = c.w / 2 - r + Math.sqrt(Math.max(0, r * r - into * into));
    return textWidth(line, size) / 2 + gap <= half;
  });
}

function appendWrappedLines(g, cx, boxTop, boxH, s, maxWidth, size, cls, minSize = 7, maxLinesCap = 4, hlRange = null, hlStyle = null, { baseSize = size, largest = false, shape = null, atTop = false } = {}) {
  const maxLines = Math.max(1, Math.min(maxLinesCap, Math.floor(boxH / (minSize * 1.18))));
  const wrapAt = z => wrapTextLines(s, maxWidth, z, maxLines, minSize, boxH, {
    proportionalOneLineMin: true,
    highlightRange: hlRange,
    largest,
  });
  // Grow from baseSize towards size only while the title keeps its number of lines.
  let w = wrapAt(size);
  if (!largest && size > baseSize && w.lines.length > 1) {
    const base = wrapAt(baseSize);
    for (let z = size - 1; z > baseSize && w.lines.length > base.lines.length; z--) w = wrapAt(z);
    if (w.lines.length > base.lines.length) w = base;
  }
  const topOf = v => boxTop + (atTop ? 0 : (boxH - v.lines.length * v.size * 1.18) / 2);
  if (shape) {
    for (let v = w; v.size >= WHOLE_WORDS_MIN - 1; v = wrapAt(v.size - 0.5)) {
      if (!staysInside(v, topOf(v), shape)) continue;
      w = v;
      break;
    }
  }
  const lh = w.size * 1.18;
  const startY = topOf(w) + lh / 2;
  w.lines.forEach((line, i) => {
    appendHighlightedLine(
      g,
      cx,
      startY + i * lh,
      line,
      w.size,
      cls,
      w.hlSpans?.[i] ?? null,
      hlStyle,
      maxWidth,
      i === 0 && w.truncated ? s : null,
    );
  });
}

/** A Lucide icon (by name) drawn in a size×size box centred on (cx, cy); null for an unknown name. */
export function iconNode(name, cx, cy, size) {
  const body = name && Object.hasOwn(ICONS, name) ? ICONS[name] : null;
  if (!body) return null;
  const s = el('svg', { x: cx - size / 2, y: cy - size / 2, width: size, height: size, viewBox: '0 0 24 24', class: 'assign-icon', fill: 'none', stroke: 'currentColor', 'stroke-width': ICON_STROKE, 'stroke-linecap': 'round', 'stroke-linejoin': 'round' });
  s.innerHTML = body;
  return s;
}

function isImageDataUrl(url) {
  return typeof url === 'string' && url.startsWith('data:image/');
}

/** A custom icon image (`data:image/...`) fitted inside the same size×size box as `iconNode`. */
export function imageIconNode(dataUrl, cx, cy, size) {
  if (!isImageDataUrl(dataUrl)) return null;
  return el('image', {
    x: cx - size / 2,
    y: cy - size / 2,
    width: size,
    height: size,
    href: dataUrl,
    preserveAspectRatio: 'xMidYMid meet',
    class: 'assign-icon assign-icon-img',
  });
}

/**
 * @param {object} layout
 * @param {(key: string) => (string|{tap?: string|null, long?: string|null}|null)} assigned
 *   text (or {tap, long} when a long press is assigned)
 *   to show for a control id, or `${id}:cw` / `${id}:ccw` for knob directions; null when nothing is assigned.
 * @param {{hideUnassignedCaptions?: boolean, idPrefix?: string, wrapLongText?: boolean, largeText?: boolean, monochromeImages?: boolean, largeIcons?: boolean}} [options]
 *   largeIcons: bigger icons for reading on screen; print keeps the smaller ones
 */
/** The knob goes to the end of its turn, 142 degrees from the top. */
const KNOB_TURN = { left: -1, top: 0, right: 1 };
function knobArc(x, y, r, middle, half) {
  const at = deg => { const a = (deg - 90) * Math.PI / 180; return `${(x + r * Math.cos(a)).toFixed(2)} ${(y + r * Math.sin(a)).toFixed(2)}`; };
  return `M${at(middle - half)}A${r} ${r} 0 0 1 ${at(middle + half)}`;
}

/** Turns the MASTER knob in a picture. `turn`: 0 to 127, from one end to the other. */
export function turnMaster(svg, turn) {
  const pointer = svg?.querySelector('.pointer.master');
  if (pointer) pointer.setAttribute('transform', `rotate(${turnAngle(turn)} ${pointer.getAttribute('x1')} ${pointer.dataset.cy})`);
}
/** What the FM-1 tells at a turn, measured: it grows evenly from level to level, and more slowly near the ends. */
const TURNS = [[0, -142], [14, -90], [63, 0], [112, 90], [127, 142]];
const LEVEL = 2; // this near to level or upright it is drawn as just that: by hand it is not told apart
export function turnAngle(turn) {
  const near = TURNS.find(([at]) => at % 127 && Math.abs(turn - at) <= LEVEL);
  if (near) return near[1];
  const k = Math.max(1, TURNS.findIndex(([at]) => at >= turn)), [v0, a0] = TURNS[k - 1], [v1, a1] = TURNS[k];
  return a0 + ((turn - v0) * (a1 - a0)) / (v1 - v0);
}

/** The MASTER knob turned to one side, as a small mark before the name of a preset. Its colours are in styles.css. */
export function knobMark(at) {
  const arcs = SIDES.map(side => `<path d="${knobArc(11, 11, 9, 105 * KNOB_TURN[side], side === 'top' ? 49 : 34)}"${side === at ? ' class="here"' : ''}/>`).join('');
  return `<svg class="knob-mark" viewBox="0 0 22 22" width="22" height="22" aria-hidden="true">${arcs}<circle cx="11" cy="11" r="5.6"/><line x1="11" y1="9.8" x2="11" y2="6.6" transform="rotate(${142 * KNOB_TURN[at]} 11 11)"/></svg>`;
}

/** `options.knob`: `{ used, title, turn, at }` where the MASTER knob changes the preset (A-07): the side of the one shown, what is written below, and where the knob is (0 to 127, or a side) when that is known. */
export function renderLayout(layout, assigned, options = {}) {
  const {
    hideUnassignedCaptions = false,
    idPrefix = '',
    largeText = false,
    wrapLongText = largeText,
    monochromeImages = false,
    monochromeHighlight = false,
    highlightSurface = { tap: '#050505', long: '#2B2930', knob: '#1C1A20' },
    deviceTheme = null,
    largeIcons = false,
    knob = null,
  } = options;
  // Trim most of the empty margin around the body so the unit is drawn as large as the stage allows.
  const m = 14;
  const extraBottom = deviceTheme?.bodyDepth ?? 0;
  const svg = el('svg', {
    viewBox: `${m} ${m} ${layout.width - 2 * m} ${layout.height - 2 * m + extraBottom}`,
    class: 'layout ' + layout.id + (deviceTheme ? ' themed' : ''),
    role: 'img',
    'aria-label': layout.name,
  });
  if (deviceTheme && svg.style) {
    const vars = {
      '--dev-body': deviceTheme.body,
      '--dev-body-side': deviceTheme.bodySide,
      '--dev-body-bevel': deviceTheme.bodyBevel ?? deviceTheme.body,
      '--dev-panel': deviceTheme.panel ?? 'none',
      '--dev-key': deviceTheme.key,
      '--dev-key-side': deviceTheme.assignedSide,
      '--dev-off': deviceTheme.off,
      '--dev-off-side': deviceTheme.offSide,
      '--dev-at': deviceTheme.at,
      '--dev-ink': deviceTheme.ink,
      '--dev-off-ink': deviceTheme.offInk,
      '--dev-split': deviceTheme.splitLine,
      '--dev-assigned-border': deviceTheme.assignedBorder ?? 'none',
      '--dev-knob': deviceTheme.knob ?? '#57514E',
      '--dev-knob-side': deviceTheme.knobSide ?? '#35302E',
      '--dev-screen': deviceTheme.screen ?? '#3A3533',
      '--dev-bezel': deviceTheme.bezel ?? '#57514E',
      '--dev-select-ring': deviceTheme.selectRing ?? deviceTheme.at,
      '--dev-body-ring': deviceTheme.bodySelectRing ?? deviceTheme.ink,
      '--dev-body-off-ring': deviceTheme.bodyUnassignedSelectRing ?? deviceTheme.bodySelectRing ?? deviceTheme.ink,
      '--dev-hover-opacity': deviceTheme.hoverOpacity ?? 0.45,
    };
    for (const [k, v] of Object.entries(vars)) svg.style.setProperty(k, v);
  }
  let defs = null;
  let grayFilterId = null;
  const ensureGrayFilter = () => {
    if (!grayFilterId) {
      if (!defs) {
        defs = el('defs', {});
        svg.prepend(defs);
      }
      grayFilterId = `gray-${idPrefix}${layout.id.replace(/[^a-zA-Z0-9_-]/g, '_')}`;
      const f = el('filter', { id: grayFilterId, 'color-interpolation-filters': 'sRGB' });
      f.append(el('feColorMatrix', { type: 'saturate', values: '0' }));
      defs.append(f);
    }
    return grayFilterId;
  };
  const makeVisual = (name, dataUrl, cx, cy, size, noAction) => {
    if (isImageDataUrl(dataUrl)) {
      const node = imageIconNode(dataUrl, cx, cy, size);
      if (node) {
        if (monochromeImages || noAction) node.setAttribute('filter', `url(#${ensureGrayFilter()})`);
        if (noAction) node.setAttribute('opacity', '0.45');
      }
      return node;
    }
    return iconNode(name, cx, cy, size);
  };
  for (const s of layout.shapes) {
    if (s.type === 'rect') {
      if (deviceTheme && s.style === 'body' && deviceTheme.bodyDepth > 0) {
        svg.append(el('rect', {
          x: s.x,
          y: s.y + deviceTheme.bodyDepth,
          width: s.w,
          height: s.h,
          rx: s.r ?? 0,
          class: 'shape-side body-side',
        }));
      }
      if (deviceTheme && s.style === 'body' && deviceTheme.bodyBevelWidth > 0 && deviceTheme.bodyBevel) {
        const bw = deviceTheme.bodyBevelWidth;
        const r = s.r ?? 0;
        svg.append(el('rect', { x: s.x, y: s.y, width: s.w, height: s.h, rx: r, class: 'shape body-bevel' }));
        svg.append(el('rect', {
          x: s.x + bw,
          y: s.y + bw,
          width: s.w - 2 * bw,
          height: s.h - 2 * bw,
          rx: Math.max(0, r - bw),
          class: 'shape body',
        }));
        for (const [side, d] of Object.entries(deviceTheme.bodyFaces ? bevelFaces(s, bw) : {})) {
          svg.append(el('path', { d, fill: deviceTheme.bodyFaces[side], 'pointer-events': 'none', class: 'body-face' }));
        }
      } else {
        svg.append(el('rect', { x: s.x, y: s.y, width: s.w, height: s.h, rx: s.r ?? 0, class: 'shape ' + s.style }));
      }
    }
    if (s.type === 'text') svg.append(label(s.x, s.y, s.text, 'shape-text'));
  }
  const groupRects = (layout.shapes ?? []).filter(s => s.type === 'rect' && s.style === 'group');
  const ringNodes = [];
  const isInsideGroup = (cx, cy) => groupRects.some(
    r => cx >= r.x && cx <= r.x + r.w && cy >= r.y && cy <= r.y + r.h,
  );
  const FM1_RING_GAP = 1.7;
  // The MASTER knob has arcs where the ring of the others is: a square down to the name below, whatever that is.
  const MASTER_FRAME = 76, MASTER_LINE = 2.5, MASTER_TITLE = 13;
  const padGrid = deviceTheme?.padGrid ?? null;
  const padXs = padGrid
    ? [...new Set(layout.controls.filter(x => x.kind === 'pad').map(x => x.x))].sort((a, b) => a - b)
    : null;
  const padYs = padGrid
    ? [...new Set(layout.controls.filter(x => x.kind === 'pad').map(x => x.y))].sort((a, b) => a - b)
    : null;
  for (const rawCtrl of layout.controls) {
    let c = rawCtrl;
    if (padGrid && rawCtrl.kind === 'pad') {
      const col = padXs.indexOf(rawCtrl.x);
      const row = padYs.indexOf(rawCtrl.y);
      if (col >= 0 && row >= 0) {
        c = {
          ...rawCtrl,
          x: padGrid.x0 + col * (padGrid.w + padGrid.gap),
          y: padGrid.y0 + row * (padGrid.h + padGrid.gap),
          w: padGrid.w,
          h: padGrid.h,
        };
      }
    }
    const master = c.id === MASTER ? knob : null;
    const g = el('g', { class: `control ${c.kind}${master ? ' preset' : c.inactive ? ' inactive' : ''}`, 'data-control': c.id });
    if (c.kind === 'knob') {
      if (deviceTheme && deviceTheme.keyDepth > 0) {
        g.append(el('circle', { cx: c.x, cy: c.y + deviceTheme.keyDepth, r: c.r, class: 'face-side knob-side' }));
      }
      g.append(el('circle', { cx: c.x, cy: c.y, r: c.r, class: 'face' }));
      if (deviceTheme) {
        const onBody = !isInsideGroup(c.x, c.y);
        const size = MASTER_FRAME - MASTER_LINE;
        ringNodes.push(master
          ? el('rect', {
            x: c.x - size / 2, y: c.y + c.r + MASTER_TITLE - MASTER_LINE / 2 - size, width: size, height: size, rx: 10,
            class: 'select-ring on-body is-master', 'data-ring-for': c.id,
          })
          : el('circle', {
            cx: c.x,
            cy: c.y,
            r: c.r + FM1_RING_GAP,
            class: `select-ring ${onBody ? 'on-body' : 'on-panel'}`,
            'data-ring-for': c.id,
          }));
      }
      if (master) {
        const light = deviceTheme && deviceTheme.ink !== '#FFFFFF';
        const lit = deviceTheme?.ink ?? '#111111'; // as what is written below
        const unlit = deviceTheme ? darkenHex(deviceTheme.body, light ? 0.82 : 0.7) : '#CCCCCC';
        // Around the knob as it is seen, with its side below. That is higher than it is wide: the arcs
        // on the left and right come closer by as much, for the same room all around.
        const down = (deviceTheme?.keyDepth ?? 0) / 2;
        for (const side of SIDES) {
          g.append(el('path', {
            d: knobArc(c.x - KNOB_TURN[side] * down, c.y + down, c.r + 6.4, 105 * KNOB_TURN[side], side === 'top' ? 51 : 35),
            fill: 'none', stroke: side === master.used ? lit : unlit, 'stroke-width': 4, 'stroke-linecap': 'round', class: 'preset-arc',
          }));
        }
      }
      // The line is where the knob is, and the arc is what is used.
      const angle = master && (master.turn != null ? turnAngle(master.turn) : 142 * KNOB_TURN[master.at ?? master.used]);
      const turned = master?.used ? { 'data-cy': c.y, transform: `rotate(${angle} ${c.x} ${c.y})` } : {};
      // On the board the one of MASTER is broader, as on the FM-1.
      const broad = master && 'turn' in master, top = c.y - c.r + (broad ? 1.2 : 2);
      g.append(el('line', { x1: c.x, y1: broad ? top + 12 : c.y - 6, x2: c.x, y2: top, class: `pointer${master ? ' master' : ''}${broad ? ' broad' : ''}`, ...turned }));
      // A little below the middle of the two lines (↻ and ↺) of the other knobs.
      if (master?.title) appendKnobTitle(g, c.x, c.y + c.r + MASTER_TITLE, master.title, deviceTheme);
      g.append(label(c.x, c.y - c.r - 13, c.label, 'name'));
      if (!c.inactive) {
        const rawCw = assigned(c.id + ':cw'), rawCcw = assigned(c.id + ':ccw');
        const cw = typeof rawCw === 'object' && rawCw ? (rawCw.tap ?? null) : (rawCw ?? null);
        const ccw = typeof rawCcw === 'object' && rawCcw ? (rawCcw.tap ?? null) : (rawCcw ?? null);
        const cwHlStyle = typeof rawCw === 'object' && rawCw?.highlight
          ? resolveHighlightStyle({ bg: rawCw.highlight, monochrome: monochromeHighlight, surfaceBg: highlightSurface?.knob ?? null })
          : null;
        const ccwHlStyle = typeof rawCcw === 'object' && rawCcw?.highlight
          ? resolveHighlightStyle({ bg: rawCcw.highlight, monochrome: monochromeHighlight, surfaceBg: highlightSurface?.knob ?? null })
          : null;
        const cwRawRange = cw && typeof rawCw === 'object'
          ? resolveHighlightRange(cw, rawCw.highlightStart, rawCw.highlightEnd, cwHlStyle?.bg)
          : null;
        const ccwRawRange = ccw && typeof rawCcw === 'object'
          ? resolveHighlightRange(ccw, rawCcw.highlightStart, rawCcw.highlightEnd, ccwHlStyle?.bg)
          : null;
        const cwNo = !!(typeof rawCw === 'object' && rawCw?.tapNoAction);
        const ccwNo = !!(typeof rawCcw === 'object' && rawCcw?.tapNoAction);
        const visualOf = raw => {
          if (typeof raw !== 'object' || !raw) return null;
          if (isImageDataUrl(raw.iconImage)) return { name: null, url: raw.iconImage };
          return raw.icon && Object.hasOwn(ICONS, raw.icon) ? { name: raw.icon, url: null } : null;
        };
        // One line per direction: the arrow, then the icon if any (D-03), then the name.
        const knobLine = (y, arrow, text, visual, noAction, rawRange, hlStyle) => {
          const cls = 'assign' + (text || visual ? (noAction ? ' no-action' : '') : ' empty');
          const maxW = c.textW ?? 92;
          if (!visual) {
            const range = rawRange ? { start: rawRange.start + 2, end: rawRange.end + 2 } : null;
            appendFitted(g, c.x, y, `${arrow} ${text ?? '—'}`, maxW, 11, cls, 9, range, hlStyle);
            return;
          }
          const iconSz = 11, gap = 2;
          const head = `${arrow} `;
          const headW = textWidth(head, 11);
          const availW = Math.max(8, maxW - headW - iconSz - gap);
          const f = fit(text ?? '', availW, 11, 9);
          const tw = text ? Math.min(availW, textWidth(f.text, f.size)) : 0;
          const startX = c.x - (headW + iconSz + (text ? gap + tw : 0)) / 2;
          const arrowNode = label(startX + headW / 2, y, head.trim(), cls);
          arrowNode.setAttribute('font-size', 11);
          g.append(arrowNode);
          const node = makeVisual(visual.name, visual.url, startX + headW + iconSz / 2, y, iconSz, noAction);
          if (node) g.append(node);
          if (!text) return;
          let span = null;
          if (rawRange && hlStyle) {
            if (f.text === text) span = rawRange;
            else {
              const kept = [...f.text].length - 1;
              if (rawRange.start < kept) span = { start: rawRange.start, end: Math.min(rawRange.end, kept) };
            }
          }
          appendHighlightedLine(g, startX + headW + iconSz + gap + tw / 2, y, f.text, f.size, cls, span, hlStyle, availW, f.text !== text ? text : null);
        };
        const cwVisual = visualOf(rawCw), ccwVisual = visualOf(rawCcw);
        if (cw || ccw || cwVisual || ccwVisual) g.classList.add('assigned');
        if (cw || cwVisual || !hideUnassignedCaptions) {
          knobLine(c.y + c.r + 13, '↻', cw, cwVisual, cwNo, cwRawRange, cwHlStyle);
        }
        if (ccw || ccwVisual || !hideUnassignedCaptions) {
          knobLine(c.y + c.r + 28, '↺', ccw, ccwVisual, ccwNo, ccwRawRange, ccwHlStyle);
        }
      }
    } else {
      const raw = assigned(c.id);
      const tap = typeof raw === 'string' ? raw : (raw?.tap ?? null);
      const long = typeof raw === 'object' && raw ? (raw.long ?? null) : null;
      const tapHlStyle = typeof raw === 'object' && raw?.highlight
        ? resolveHighlightStyle({ bg: raw.highlight, monochrome: monochromeHighlight, surfaceBg: highlightSurface?.tap ?? null })
        : null;
      const longHlStyle = typeof raw === 'object' && raw?.longHighlight
        ? resolveHighlightStyle({ bg: raw.longHighlight, monochrome: monochromeHighlight, surfaceBg: highlightSurface?.long ?? null })
        : null;
      const tapHlRange = tap && typeof raw === 'object'
        ? resolveHighlightRange(tap, raw.highlightStart, raw.highlightEnd, tapHlStyle?.bg)
        : null;
      const longHlRange = long && typeof raw === 'object'
        ? resolveHighlightRange(long, raw.longHighlightStart, raw.longHighlightEnd, longHlStyle?.bg)
        : null;
      const icon = typeof raw === 'object' && raw ? (raw.icon ?? null) : null;
      const iconImage = typeof raw === 'object' && raw ? (raw.iconImage ?? null) : null;
      const longIcon = typeof raw === 'object' && raw ? (raw.longIcon ?? null) : null;
      const longIconImage = typeof raw === 'object' && raw ? (raw.longIconImage ?? null) : null;
      const tapNoAction = !!(typeof raw === 'object' && raw?.tapNoAction);
      const longNoAction = !!(typeof raw === 'object' && raw?.longNoAction);
      // Title or icon set but no action yet: drawn greyed out.
      if (tapNoAction) g.classList.add('tap-no-action');
      if (longNoAction) g.classList.add('long-no-action');
      const cx = c.x + c.w / 2;
      const big = c.kind === 'pad';
      const hasValidTapVisual = Boolean((icon && Object.hasOwn(ICONS, icon)) || isImageDataUrl(iconImage));
      const hasValidLongVisual = Boolean((longIcon && Object.hasOwn(ICONS, longIcon)) || isImageDataUrl(longIconImage));
      const hasLong = Boolean(long || hasValidLongVisual);
      const r = (c.kind === 'pad' && deviceTheme?.padRadius != null) ? deviceTheme.padRadius : (c.r ?? 0);
      const shape = largeText ? { c, r } : null;

      if (hasLong) {
        g.classList.add('assigned', 'has-long');
        if (!tap && !hasValidTapVisual) g.classList.add('tap-empty');

        if (!defs) {
          defs = el('defs', {});
          svg.prepend(defs);
        }
        const clipId = `clip-${idPrefix}${layout.id}-${c.id.replace(/[^a-zA-Z0-9_-]/g, '_')}`;
        const clip = el('clipPath', { id: clipId });
        clip.append(el('rect', { x: c.x, y: c.y, width: c.w, height: c.h, rx: r }));
        defs.append(clip);

        const midY = c.y + c.h / 2;
        const halfH = c.h / 2;
        if (deviceTheme && deviceTheme.keyDepth > 0) {
          g.append(el('rect', { x: c.x, y: c.y + deviceTheme.keyDepth, width: c.w, height: c.h, rx: r, class: 'face-side' }));
        }
        g.append(el('rect', { x: c.x, y: c.y, width: c.w, height: c.h, rx: r, class: 'face' }));
        g.append(el('rect', {
          x: c.x,
          y: midY,
          width: c.w,
          height: halfH,
          class: 'face-long',
          'clip-path': `url(#${clipId})`,
        }));
        g.append(el('line', {
          x1: c.x,
          y1: midY,
          x2: c.x + c.w,
          y2: midY,
          class: 'split-line',
          'clip-path': `url(#${clipId})`,
        }));
        g.append(el('rect', { x: c.x, y: c.y, width: c.w, height: c.h, rx: r, class: 'face-border' }));

        const isKey = c.kind === 'key';
        const maxW = c.w - (isKey ? 10 : largeText && big ? 16 : 6);
        const tapY = c.y + c.h * (isKey ? 0.30 : 0.26);
        const longY = c.y + c.h * (isKey ? 0.70 : 0.74);
        // Without an icon the title takes the room the icon would have used.
        const textOnlySize = largeText ? (big ? LARGEST_PAD_NAME : LARGEST_NAME) : big ? 20 : 13;
        const tapBase = big ? 16 : 11;
        const longBase = big ? 14 : 10;

        const legacyTapSize = Math.min(c.h * 0.23, big ? 17 : 11);
        // Half of a split control: an icon on its own may take most of the half; with a title only tall keys have room to grow.
        const halfIconSize = (title, legacy) => {
          if (!largeIcons) return legacy;
          if (!title) return Math.max(legacy, Math.min(c.w * 0.5, halfH * 0.7, big ? 28 : 24));
          return !big && halfH >= 36 ? Math.max(legacy, Math.min(c.w * 0.4, 16)) : legacy;
        };
        const hm = big ? 3 : 2;
        const nameSize = big ? 13 : largeText ? 12 : 9;
        const nameH = nameSize * 1.2;
        const sidePad = isKey ? 5.5 : hm + 1;
        const halfImg = title => Math.max(6, Math.min(c.w - 2 * sidePad, halfH - 2 * hm - (title || big ? nameH + 1 : 0)));
        const imgTap = isImageDataUrl(iconImage);
        const gap = 1;

        const appendSideBySide = (yCenter, text, imgUrl, iconName, imgSz, isLongSide, noAction, hlRange = null, hlStyle = null) => {
          const sGap = 2;
          const availW = Math.max(8, maxW - imgSz - sGap);
          const f = fit(text, availW, 9, 7);
          const tw = Math.min(availW, textWidth(f.text, f.size));
          const totalW = imgSz + sGap + tw;
          const startX = cx - totalW / 2;
          const node = makeVisual(iconName, imgUrl, startX + imgSz / 2, yCenter, imgSz, noAction);
          if (node) {
            if (isLongSide) node.classList.add('long');
            g.append(node);
          }
          let span = null;
          if (hlRange && hlStyle) {
            if (f.text === text) span = hlRange;
            else {
              const kept = [...f.text].length - 1;
              if (hlRange.start < kept) span = { start: hlRange.start, end: Math.min(hlRange.end, kept) };
            }
          }
          appendHighlightedLine(
            g,
            startX + imgSz + sGap + tw / 2,
            yCenter,
            f.text,
            f.size,
            isLongSide ? 'assign long' : 'assign',
            span,
            hlStyle,
            availW,
            f.text !== text ? text : null,
          );
        };

        // Upper half (tap)
        if (imgTap && halfH < 36) {
          const yCenter = c.y + halfH / 2;
          if (!tap) {
            const sz = Math.max(legacyTapSize, halfImg(null));
            const tapIcon = makeVisual(null, iconImage, cx, yCenter, sz, tapNoAction);
            if (tapIcon) g.append(tapIcon);
          } else {
            const sGap = 2;
            const bigSide = Math.max(legacyTapSize, Math.min(halfH - 4, 15));
            const fBig = fit(tap, Math.max(8, maxW - bigSide - sGap), 9, 7);
            if (fBig.text === tap) {
              appendSideBySide(yCenter, tap, iconImage, null, bigSide, false, tapNoAction, tapHlRange, tapHlStyle);
            } else if (legacyTapSize + gap + nameH <= halfH) {
              const blockTop = c.y + (halfH - (legacyTapSize + gap + nameH)) / 2;
              const tapIcon = makeVisual(null, iconImage, cx, blockTop + legacyTapSize / 2, legacyTapSize, tapNoAction);
              if (tapIcon) g.append(tapIcon);
              appendFitted(g, cx, blockTop + legacyTapSize + gap + nameSize * 0.6, tap, maxW, nameSize, 'assign', 7, tapHlRange, tapHlStyle);
            } else {
              appendSideBySide(yCenter, tap, iconImage, null, legacyTapSize, false, tapNoAction, tapHlRange, tapHlStyle);
            }
          }
        } else {
          const iconSize = imgTap
            ? Math.max(
                legacyTapSize,
                isKey ? Math.min(halfImg(tap), tap ? 24 : 28) : halfImg(tap),
              )
            : halfIconSize(tap, legacyTapSize);
          const tapIconY = imgTap ? c.y + halfH / 2 : tapY;
          const blockTop = c.y + (halfH - (iconSize + gap + nameH)) / 2;
          if (wrapLongText) {
            const padY = imgTap ? hm : 3;
            const tapIcon = makeVisual(icon, iconImage, cx, tap ? c.y + padY + iconSize / 2 : tapIconY, iconSize, tapNoAction);
            if (tapIcon) {
              g.append(tapIcon);
              if (tap) {
                const textTop = c.y + padY + iconSize + gap;
                const textH = Math.max(8, halfH - (textTop - c.y) - 2);
                appendWrappedLines(g, cx, textTop, textH, tap, maxW, nameSize, 'assign', 7, 4, tapHlRange, tapHlStyle, { baseSize: nameSize, largest: largeText, shape, atTop: largeText && isKey });
              }
            } else if (tap) {
              appendWrappedLines(g, cx, c.y + padY, Math.max(8, halfH - padY * 2), tap, maxW, textOnlySize, 'assign', 7, 4, tapHlRange, tapHlStyle, { baseSize: tapBase, largest: largeText, shape });
            }
          } else {
            const tapIcon = makeVisual(icon, iconImage, cx, tap ? blockTop + iconSize / 2 : tapIconY, iconSize, tapNoAction);
            if (tapIcon) {
              g.append(tapIcon);
              if (tap) appendFitted(g, cx, blockTop + iconSize + gap + nameSize * 0.6, tap, maxW, nameSize, 'assign', 7, tapHlRange, tapHlStyle);
            } else if (tap) {
              appendFitted(g, cx, tapY, tap, maxW, textOnlySize, 'assign', 8, tapHlRange, tapHlStyle);
            }
          }
        }

        // Lower half (long press): stack vertically when halfH >= 36 (pads and tall keys);
        // place icon and truncated title side-by-side on shorter buttons so nothing overflows.
        if (hasValidLongVisual) {
          const lImg = isImageDataUrl(longIconImage);
          if (halfH >= 36) {
            const legacyLongSize = Math.max(6, Math.min(c.h * 0.23, big ? 17 : 11));
            const lIconSize = lImg
              ? Math.max(
                  legacyLongSize,
                  isKey ? Math.min(halfImg(long), long ? 24 : 28) : halfImg(long),
                )
              : halfIconSize(long, legacyLongSize);
            const lNameSize = nameSize;
            const lGap = 1;
            const lBlockTop = midY + (halfH - (lIconSize + lGap + lNameSize * 1.2)) / 2;
            const lIcon = makeVisual(
              longIcon,
              longIconImage,
              cx,
              long ? (wrapLongText ? midY + (lImg ? hm : 3) + lIconSize / 2 : lBlockTop + lIconSize / 2) : (lImg ? midY + halfH / 2 : longY),
              lIconSize,
              longNoAction,
            );
            if (lIcon) {
              lIcon.classList.add('long');
              g.append(lIcon);
            }
            if (long) {
              if (wrapLongText) {
                const textTop = midY + (lImg ? hm : 3) + lIconSize + lGap;
                const textH = Math.max(8, halfH - (textTop - midY) - 2);
                appendWrappedLines(g, cx, textTop, textH, long, maxW, lNameSize, 'assign long', 7, 4, longHlRange, longHlStyle, { baseSize: lNameSize, largest: largeText, shape, atTop: largeText && isKey });
              } else {
                appendFitted(g, cx, lBlockTop + lIconSize + lGap + lNameSize * 0.6, long, maxW, lNameSize, 'assign long', 7, longHlRange, longHlStyle);
              }
            }
          } else if (long) {
            const legacyShortLong = Math.max(6, Math.min(halfH * 0.5, 10));
            let lIconSize = legacyShortLong;
            if (lImg) {
              const sGap = 2;
              const candidate = Math.max(legacyShortLong, Math.min(halfH - 4, 15));
              const fBase = fit(long, Math.max(8, maxW - legacyShortLong - sGap), 9, 7);
              const fCand = fit(long, Math.max(8, maxW - candidate - sGap), 9, 7);
              const baseChars = fBase.text.replace(/…$/, '').length;
              const candChars = fCand.text.replace(/…$/, '').length;
              if (fCand.text === long || (candChars >= baseChars && (!fCand.text.endsWith('…') || fBase.text.endsWith('…')))) {
                lIconSize = candidate;
              }
            }
            appendSideBySide(lImg ? midY + halfH / 2 : longY, long, longIconImage, longIcon, lIconSize, true, longNoAction, longHlRange, longHlStyle);
          } else {
            const legacyShortLong = Math.max(6, Math.min(halfH * 0.5, 10));
            const lIconSize = lImg ? Math.max(legacyShortLong, halfImg(null)) : halfIconSize(null, legacyShortLong);
            const lIcon = makeVisual(longIcon, longIconImage, cx, lImg ? midY + halfH / 2 : longY, lIconSize, longNoAction);
            if (lIcon) {
              lIcon.classList.add('long');
              g.append(lIcon);
            }
          }
        } else if (long) {
          if (wrapLongText) {
            appendWrappedLines(g, cx, midY + 3, Math.max(8, halfH - 6), long, maxW, textOnlySize, 'assign long', 7, 4, longHlRange, longHlStyle, { baseSize: longBase, largest: largeText, shape });
          } else {
            appendFitted(g, cx, longY, long, maxW, textOnlySize, 'assign long', 7, longHlRange, longHlStyle);
          }
        }
      } else {
        if (deviceTheme && deviceTheme.keyDepth > 0) {
          g.append(el('rect', { x: c.x, y: c.y + deviceTheme.keyDepth, width: c.w, height: c.h, rx: r, class: 'face-side' }));
        }
        g.append(el('rect', { x: c.x, y: c.y, width: c.w, height: c.h, rx: r, class: 'face' }));
        if (tap || hasValidTapVisual) {
          g.classList.add('assigned');
          if (deviceTheme) g.append(el('rect', { x: c.x, y: c.y, width: c.w, height: c.h, rx: r, class: 'face-border' }));
        }
        // Buttons, keys and pads. Unassigned: the printed name (FX, PLAY / STOP, OP1, Pad 1…)
        // small at the bottom. Assigned: only the assignment, centred, with the name hidden
        // (the macropad firmware ignores the printed functions anyway).
        // With a title, the title keeps the same size as without an icon (at the bottom,
        // broken into two lines when it is too long for one) and the icon takes the room
        // left above it.
        const textSize = big ? (largeText ? LARGEST_PAD_NAME : 18) : 12;
        const isKey = c.kind === 'key';
        const maxTW = c.w - (largeText && !isKey ? (big ? 16 : 4) : 6);
        const pad = c.h * 0.1;
        const chars = tap ? [...tap] : [];
        const twoLines = Boolean(tap) && fit(tap, maxTW, textSize).text !== tap && chars.length >= 2;
        const lineSize = twoLines ? textSize - 1 : textSize;
        const lh = big ? 20 : 13;
        // Icon and title as one block, centred in the button, with no gap between them.
        const textH = lineSize * 1.2 + (twoLines ? lh : 0);
        const gap = 2;
        const iconRoom = tap ? c.h - 2 * pad - textH - gap : c.h * 0.38;
        const legacyIconSize = Math.max(6, Math.min(c.w * 0.32, iconRoom, big ? 26 : 14));
        // Alone, the icon fills over half of the width; with a title it grows only where the title still fits.
        const largeIconSize = !tap
          ? Math.max(legacyIconSize, Math.min(c.w * 0.6, c.h * 0.56, big ? 44 : 28))
          : big || (twoLines && c.h < 70)
            ? legacyIconSize
            : Math.max(legacyIconSize, Math.min(c.w * 0.45, iconRoom, 20));
        // A low button has no room for more than the one line.
        const wrapTitle = wrapLongText && !(largeText && !twoLines && c.h < 40);
        const img = isImageDataUrl(iconImage);
        const imgM = big ? 9 : 3;
        const imgSide = big ? 9 : 5.5;
        let wrapH = 0;
        const block = img || big;
        if (block && tap && wrapTitle) {
          const estMaxLines = big ? 3 : 2;
          const estBoxH = big && !img ? Math.max(c.h * 0.5, c.h - legacyIconSize - gap - 8) : c.h * 0.5;
          const wl = wrapTextLines(tap, maxTW, textSize, estMaxLines, 7, estBoxH, {
            proportionalOneLineMin: true,
            highlightRange: tapHlRange,
            largest: largeText,
          });
          wrapH = wl.lines.length * wl.size * 1.18;
          if (big) wrapH = Math.max(wrapH, textSize * 1.2);
        }
        // Pads never exceed the image size above a one-line title (~56px on 97px pads).
        const padCap = big ? c.h - 2 * imgM - textSize * 1.2 - 1 : Infinity;
        const imgRoom = Math.min(padCap, tap ? c.h - 2 * imgM - (wrapTitle ? wrapH : textH) - 1 : c.h - 2 * imgM);
        const iconSize = img
          ? Math.max(legacyIconSize, Math.min(c.w - 2 * imgSide, tap ? imgRoom : Math.min(imgRoom, c.h - 2 * imgSide)))
          : largeIcons ? largeIconSize : legacyIconSize;
        const imgGap = img ? 1 : gap;
        // The keys of a row have their icons, and the names right below them, at the same height.
        const evenRow = largeText && isKey && !block;
        const wrapTop = block ? c.y + (c.h - iconSize - imgGap - wrapH) / 2 : c.y + Math.max(4, pad) + (evenRow ? EVEN_ROW_DROP : 0);
        const blockTop = c.y + (c.h - (tap ? iconSize + imgGap + textH : iconSize)) / 2;
        const iconY = blockTop + iconSize / 2;
        const lastY = blockTop + iconSize + imgGap + textH - lineSize * 0.6;
        const ic = makeVisual(icon, iconImage, cx, wrapTitle && tap ? wrapTop + iconSize / 2 : iconY, iconSize, tapNoAction);
        const sliceRange = (range, start, end) => {
          if (!range) return null;
          const s = Math.max(range.start, start) - start;
          const e = Math.min(range.end, end) - start;
          return e > s ? { start: s, end: e } : null;
        };
        const splitTwoLineIdx = (charList, range) => {
          if (range && range.start > 0 && range.start < charList.length) return range.start;
          return Math.ceil(charList.length / 2);
        };
        if (ic) {
          // Icon in the upper part, the title below it.
          g.append(ic);
          if (wrapTitle && tap) {
            const textTop = wrapTop + iconSize + imgGap;
            const boxH = block ? wrapH + 0.5 : Math.max(10, c.h - (textTop - c.y) - 4);
            appendWrappedLines(g, cx, textTop, boxH, tap, maxTW, textSize, 'assign', 7, 4, tapHlRange, tapHlStyle, { baseSize: textSize, largest: largeText, shape, atTop: evenRow });
          } else if (twoLines) {
            const half = splitTwoLineIdx(chars, tapHlRange);
            appendFitted(g, cx, lastY - lh, chars.slice(0, half).join(''), maxTW, lineSize, 'assign', 9, sliceRange(tapHlRange, 0, half), tapHlStyle, tap);
            appendFitted(g, cx, lastY, chars.slice(half).join(''), maxTW, lineSize, 'assign', 9, sliceRange(tapHlRange, half, chars.length), tapHlStyle);
          } else if (tap) {
            appendFitted(g, cx, lastY, tap, maxTW, lineSize, 'assign', 8, tapHlRange, tapHlStyle);
          }
        } else if (tap) {
          // Larger than a title under an icon: it has the whole button to itself.
          const size = big ? (largeText ? LARGEST_PAD_NAME : 24) : LARGEST_NAME, maxW = maxTW;
          if (wrapLongText) {
            appendWrappedLines(g, cx, c.y + 4, Math.max(10, c.h - 8), tap, maxW, size, 'assign', 7, 4, tapHlRange, tapHlStyle, { baseSize: big ? 18 : 12, largest: largeText, shape });
          } else {
            const one = fit(tap, maxW, size);
            const chars = [...tap];
            if (one.text === tap || chars.length < 2 || c.h < 30) {
              appendFitted(g, cx, c.y + c.h / 2, tap, maxW, size, 'assign', 9, tapHlRange, tapHlStyle);
            } else {
              // Too long for one line: break at highlight boundary or middle and use two lines.
              const half = splitTwoLineIdx(chars, tapHlRange);
              const [a, b] = [chars.slice(0, half).join(''), chars.slice(half).join('')];
              // Both lines share the smaller of their two sizes.
              const lineSize = Math.min(fit(a, maxW, size - 1).size, fit(b, maxW, size - 1).size);
              const lh = lineSize * 1.2;
              appendFitted(g, cx, c.y + c.h / 2 - lh / 2, a, maxW, lineSize, 'assign', 9, sliceRange(tapHlRange, 0, half), tapHlStyle, tap);
              appendFitted(g, cx, c.y + c.h / 2 + lh / 2, b, maxW, lineSize, 'assign', 9, sliceRange(tapHlRange, half, chars.length), tapHlStyle);
            }
          }
        } else if (!hideUnassignedCaptions) {
          const lines = (c.caption ?? c.label).split('\n');
          const lineH = 11;
          const isKey = c.kind === 'key';
          // Buttons carry their name in the middle, as on the unit.
          const bottom = c.kind === 'button'
            ? c.y + c.h / 2 + ((lines.length - 1) * lineH) / 2
            : c.y + c.h - (isKey ? 36 : 14);
          const cls = !isKey ? 'caption' : /^\d+$/.test(c.label) ? 'caption key-number' : 'caption key-name';
          lines.forEach((line, n) => {
            const y = bottom - (lines.length - 1 - n) * lineH;
            if (line === '/') {
              // Printed as a rule between the two names; `caption` gives it their colour.
              g.append(el('rect', { x: cx - 17, y: y - 0.5, width: 34, height: 1, class: 'caption' }));
              return;
            }
            g.append(fitted(cx, y, line, c.w - 4, big ? 11 : 10, cls, 7));
          });
        }
      }
      if (deviceTheme) {
        if (deviceTheme.panel != null) {
          const onBody = !isInsideGroup(c.x + c.w / 2, c.y + c.h / 2);
          const isAssignedCtrl = g.getAttribute('class')?.split(/\s+/).includes('assigned') ?? false;
          ringNodes.push(el('rect', {
            x: c.x - FM1_RING_GAP,
            y: c.y - FM1_RING_GAP,
            width: c.w + FM1_RING_GAP * 2,
            height: c.h + FM1_RING_GAP * 2,
            rx: r + FM1_RING_GAP,
            class: `select-ring ${onBody ? (`on-body${isAssignedCtrl ? '' : ' is-off'}`) : 'on-panel'}`,
            'data-ring-for': c.id,
          }));
        } else {
          ringNodes.push(el('rect', {
            x: c.x,
            y: c.y,
            width: c.w,
            height: c.h,
            rx: r,
            class: 'select-ring on-pad',
            'data-ring-for': c.id,
          }));
        }
      }
    }
    svg.append(g);
  }
  if (ringNodes.length) {
    const ringLayer = el('g', { class: 'select-ring-layer' });
    ringLayer.append(...ringNodes);
    svg.append(ringLayer);
  }
  return svg;
}
