import { checkedImageSize, IMAGE_UNREADABLE } from './js/image-limits.js';
import { workSize } from './js/wip-limits.js';
import {
  INK_CELLS, WIP_FONTS, carrySpot, WIP_TEXT_SIZE, hitsInk, inkMap, clampSpot, drawWipParts, hitsSpot, isSnapped, keepStart, snapAngle, snapPlace, snapReach, spotBounds, turnSpot, usableParts, wipDay, wipFont, wipStampBox, wipTextBox, withToday,
} from './js/wip-parts.js';
import { encodePsd } from './js/psd.js';
import { wipLayers } from './js/wip-layers.js';
import { WIP_STAMPS, WIP_TASTES, inLayers, retoned, stampFiles, stampSrc, stampTone, tonedTaste, usableTones } from './js/wip-tastes.js';
import { drawWithNoise } from './js/wip-noise.js';
import { createHistory } from './js/wip-history.js';
import { typesText, undoKey } from './js/undo.js';
import { blockBrowserKeys } from './js/browser-keys.js';
import {
  WIP_BORDER, WIP_SHAPES, clampWipView, drawWip, isSquareAngle, snapPictureAngle, wipPicturePixels, wipPictureSize, zoomWipView,
} from './js/wip.js';

const $ = id => document.getElementById(id);
const tauri = window.__TAURI__;
if (tauri) {
  document.documentElement.classList.add('wip-native');
  document.title = 'WIP画像';
}
const trialParams = new URLSearchParams(tauri ? '' : location.search);

let taste = WIP_TASTES[0];
/** The tone of the tastes that have several. */
/** The chosen tone of each taste; the first of its tones until one is chosen. */
let toneIds = {};
/** The pictures of the frames by their source, read when they are first shown. */
const frames = new Map();
const framesAsked = new Set();
/** The line around the figure in pixels of the picture, or null for a picture without see-through surroundings. */
let outline = null;
const placed = () => ({ width: image.width, height: image.height, loose: outline !== null, border: taste.border });

const stage = $('stage');
const canvas = $('canvas');
/** Under the frame, where the picture does not reach. */
const color = '#FFFFFF';
let image = null;
let shape = WIP_SHAPES[0];
let name = 'wip';
const CENTER = { zoom: 1, x: 0, y: 0, angle: 0 };
/** The id the picture has when it is chosen like a part. */
const PICTURE = '#picture';
/** Each shape keeps its own placement, so looking at another one changes nothing. */
const views = new Map();
let view = CENTER;
let queued = false;

const TEXT_COLOR = '#3D3118';
/** What a new text gets: the color of the tone. */
/** What goes with the frame; a text that lies on something dark (`light`) has another one. */
const textColor = part => (part?.light && taste.tone?.light) || (taste.tone?.ink ?? TEXT_COLOR);
const STORE = 'wip-parts-v2';
const ACCOUNT_PART = 'account';
let accountStyle;
let accountName = '';
/** The name as it was changed for this picture only, or null. */
let pictureName = null;
/** Shown while no name is set. It is never in a file that is written. */
const ACCOUNT_SAMPLE = '@account';
const ACCOUNT_HIDDEN = 'wip-account-hidden';
/** Set once the parts of a taste were changed by hand. Until then they are laid out anew. */
const TOUCHED = 'wip-parts-touched';
/** Each taste has its own parts, so what is changed on one is not on the others. */
const ofTaste = (key, id = taste.id) => `${key}-${id}`;
/** The shape the parts were last seen in, by the id of the taste. In another shape they follow from there. */
const SEEN_IN = 'wip-parts-shape';
let partsShape = shape;
const TONES = 'wip-tones';
/** The color last chosen by hand, for the other texts and tastes. */
const USED_COLOR = 'wip-used-color';
let usedColor = null;
/** Taken away by hand: the next pictures come without it too, until it is added again. */
let accountHidden = false;
let parts = [];
/** Whether the parts still lie as the taste put them. */
let arranged = true;
let selectedId = null;
let editing = false;
/** Whether the stamps to choose from are showing. */
let picking = false;
/** The pictures of the stamps by id. */
const stamps = new Map();
/** The files of the stamps in all tones. */
const stampPictures = new Map();
const STAMP_SIZE = 0.2;
/** The part as it was when its round handle was taken, and where that was. */
let turning = null;
const selected = () => parts.find(p => p.id === selectedId) ?? null;
/** Half the button for the picture, in CSS pixels. */
const BUTTON_HALF = 76;
/** Whether a part would lie under the button for the picture, which is in the middle while there is none. */
function underButton(part) {
  const { x, y, w, h } = spotBounds(part.spots[shape.id], boxOf(part));
  const half = BUTTON_HALF * cssPixel();
  return Math.abs(x) < w + half && Math.abs(y) < h + half;
}
/** Whether the part still lies where the taste put it. */
function asLaidOut(part) {
  const spot = part.spots[shape.id];
  return taste.layout.some(p => {
    if (p.stamp !== part.stamp) return false;
    const { x, y } = layoutPlace(p)(shape);
    return Math.abs(x - spot.x) < 1e-4 && Math.abs(y - spot.y) < 1e-4;
  });
}
/** Without a picture, what the taste put under the button waits, unless it is chosen. What was put there by hand stays. */
const visibleParts = () => image ? parts
  : parts.filter(p => p.day || p.id === ACCOUNT_PART || p.id === selectedId || !underButton(p) || !asLaidOut(p));
/** A new part in the middle, or just above the button for the picture while that is there. */
function clearOfButton(part) {
  if (image) return part;
  const box = boxOf(part);
  const gap = (BUTTON_HALF + 8) * cssPixel();
  // Where the image is too low for that, it goes up to the edge.
  return { ...part, spots: Object.fromEntries(WIP_SHAPES.map(s => {
    const spot = part.spots[s.id];
    const { h } = spotBounds(spot, box);
    return [s.id, { ...spot, y: -Math.max(0, Math.min(h + gap, s.h / 2 - h)) }];
  })) };
}
let toastTimer = 0;

function toast(message) {
  $('toast').textContent = message;
  $('toast').hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { $('toast').hidden = true; }, 5000);
}

/** Shrinks pictures in a worker; null when there is none, and the browser scales instead. */
function makeShrinker() {
  let worker;
  try {
    worker = new Worker(new URL('./js/shrink-worker.js', import.meta.url), { type: 'module' });
  } catch (e) {
    console.error('縮小用の Worker を作れませんでした', e);
    return null;
  }
  worker.addEventListener('message', ({ data }) => {
    if (shrinker !== worker || !active || active.id !== data?.id) return;
    if (data.error) console.error('Worker の計算に失敗しました', data.error);
    finishShrink(data.error ? null : data);
  });
  const failed = e => {
    if (shrinker !== worker) return;
    console.error('縮小用の Worker が止まりました', e);
    stopShrinker();
  };
  worker.addEventListener('error', failed);
  worker.addEventListener('messageerror', failed);
  return worker;
}

const waiting = [];
let active = null;
let workerTimer = 0;
let shrinkId = 0;
let restarted = false;
const WORKER_TIMEOUT = 30_000;
let shrinker = makeShrinker();

function stopShrinker(timedOut = false) {
  shrinker?.terminate();
  shrinker = null;
  if (timedOut && !restarted) {
    restarted = true;
    shrinker = makeShrinker();
  }
  if (active) finishShrink(null);
}

function finishShrink(result) {
  clearTimeout(workerTimer);
  active.resolve(result);
  active = null;
  startShrink();
}

async function startShrink() {
  if (active || !waiting.length) return;
  if (!shrinker) {
    for (const job of waiting.splice(0)) job.resolve(null);
    return;
  }
  const job = active = waiting.shift();
  workerTimer = setTimeout(() => stopShrinker(true), WORKER_TIMEOUT);
  let copy;
  try {
    copy = await createImageBitmap(job.from);
  } catch (e) {
    if (active !== job) return;
    console.error('画像を写せませんでした', e);
    finishShrink(null);
    return;
  }
  if (active !== job) { copy.close(); return; }
  try {
    shrinker.postMessage({ id: job.id, kind: job.kind, bitmap: copy, ...job.extra }, [copy]);
  } catch (e) {
    console.error('Worker に画像を送れませんでした', e);
    copy.close();
    stopShrinker();
  }
}

/** Sends a copy of `from` to the worker for `kind` of work; its reply, or null when it fails. */
async function ask(kind, from, extra = {}) {
  if (!shrinker) return null;
  return new Promise(resolve => {
    waiting.push({ id: ++shrinkId, kind, from, extra, resolve });
    startShrink();
  });
}

/** `from` as a canvas of exactly `w` x `h`, or null when the browser is to scale it: to enlarge it, or when the worker cannot. */
async function shrunk(from, { w, h }) {
  if (w >= from.width || h >= from.height) return null;
  const data = (await ask('shrink', from, { w, h }))?.data;
  if (!data) return null;
  const c = document.createElement('canvas');
  c.width = w;
  c.height = h;
  c.getContext('2d').putImageData(new ImageData(data, w, h), 0, 0);
  return c;
}

/** The line as a path, the points joined by curves through their middles. */
function lineFrom(loops) {
  if (!loops) return null;
  const line = new Path2D();
  for (const points of loops) {
    const mid = i => {
      const [p, q] = [points[i % points.length], points[(i + 1) % points.length]];
      return [(p[0] + q[0]) / 2, (p[1] + q[1]) / 2];
    };
    line.moveTo(...mid(0));
    for (let i = 1; i <= points.length; i++) line.quadraticCurveTo(...points[i % points.length], ...mid(i));
    line.closePath();
  }
  return line;
}

/** The line around the figure in `bitmap`, found in the worker; null without see-through surroundings or without a worker. */
async function findOutline(bitmap) {
  const reply = await ask('outline', bitmap);
  return lineFrom(reply?.loops ?? null);
}

/** The picture of the frame that is chosen, or null until it is read. */
const framePicture = () => frames.get(taste.frames[shape.id]) ?? null;

/** Reads the frame that is chosen, if it is not there yet. The image cannot be saved without it. */
async function loadFrame() {
  const { noisy } = taste;
  const src = taste.frames[shape.id];
  if (frames.has(src) || framesAsked.has(src)) return;
  framesAsked.add(src);
  try {
    const picture = new Image();
    picture.src = src;
    await picture.decode();
    picture.noisy = noisy;
    frames.set(src, picture);
    render();
  } catch (e) {
    console.error('フレームを読み込めませんでした', e);
    toast('フレームを読み込めませんでした。もう一度選んでください');
  } finally {
    framesAsked.delete(src);
    updateSaveButtons();
  }
}

/** What the taste adds to the picture. */
function look() {
  const loose = outline !== null;
  const frame = framePicture();
  const { border } = taste;
  if (!loose || !taste.line) return { color, loose, frame, border };
  const line = taste.line;
  const imageWidth = image.width;
  const path = outline;
  return {
    color,
    loose,
    frame,
    border,
    behind: (ctx, x, y, w, unit) => {
      const k = w / imageWidth;
      ctx.save();
      ctx.translate(x, y);
      ctx.scale(k, k);
      ctx.lineWidth = line.width * unit / k;
      ctx.lineJoin = 'round';
      ctx.strokeStyle = line.color;
      ctx.stroke(path);
      ctx.restore();
    },
  };
}

let ready = null;
let readyTimer = 0;
let pictureRequest = null;
let pendingPicture = null;
let pictureBusy = false;

async function shrinkPicture() {
  readyTimer = 0;
  if (pictureBusy || !pendingPicture) return;
  const request = pendingPicture;
  pendingPicture = null;
  pictureBusy = true;
  try {
    const canvas = await shrunk(request.image, request);
    if (image === request.image && pictureRequest === request) {
      ready = { ...request, canvas };
      render();
    }
  } finally {
    pictureBusy = false;
    if (pendingPicture && !readyTimer) shrinkPicture();
  }
}

/** The shrunk picture for the screen. While the size is changing the browser's quick version stands in. */
function pictureFor(size) {
  const from = image;
  if (pictureRequest?.image !== from || pictureRequest.w !== size.w || pictureRequest.h !== size.h) {
    pictureRequest = { image: from, ...size };
    pendingPicture = pictureRequest;
    clearTimeout(readyTimer);
    readyTimer = setTimeout(shrinkPicture, 80);
  }
  if (ready?.image === from && ready.w === size.w && ready.h === size.h) {
    pendingPicture = null;
    clearTimeout(readyTimer);
    readyTimer = 0;
    return ready.canvas ?? from;
  }
  return from;
}

function render() {
  if (queued) return;
  queued = true;
  requestAnimationFrame(() => {
    queued = false;
    const { width, height } = canvas;
    const size = image ? wipPicturePixels(width, height, placed(), shape, view) : undefined;
    drawWithNoise(() => {
      drawWip(canvas.getContext('2d'), width, height, image && pictureFor(size), size, view, look());
      drawWipParts(canvas.getContext('2d'), width, height, editing ? visibleParts().filter(p => p !== selected()) : visibleParts(), shape.id, stamps);
    });
    showSelection();
    // A part over the button is taken from the canvas, which also opens the choice of a picture.
    $('empty').style.pointerEvents = !image && visibleParts().some(underButton) ? 'none' : '';
  });
}

/**
 * Gives the picture its size on the screen, smaller when it does not fit, and the window follows it.
 * One canvas pixel is one screen pixel, so the screen does not shrink the picture a second time.
 */
function fitCanvas() {
  const dpr = window.devicePixelRatio || 1;
  const apply = k => {
    canvas.width = Math.round(shape.w * k * dpr);
    canvas.height = Math.round(shape.h * k * dpr);
    canvas.style.width = `${canvas.width / dpr}px`;
    canvas.style.height = `${canvas.height / dpr}px`;
  };
  if (tauri) {
    const { width, height } = $('viewport').getBoundingClientRect();
    apply(Math.max(1, Math.min(shape.view, width / shape.w, height / shape.h)));
    return;
  }
  const margin = 24;
  let k = shape.view;
  // What surrounds the picture can wrap and grow when it gets narrower, so measure again after each change.
  for (let i = 0; i < 4; i++) {
    apply(k);
    const box = $('modal').getBoundingClientRect();
    const w = window.innerWidth - margin * 2 - (box.width - shape.w * k);
    const h = window.innerHeight - margin * 2 - (box.height - shape.h * k);
    const next = Math.max(120, Math.min(shape.view, w / shape.w, h / shape.h));
    if (Math.abs(next - k) < 0.5) break;
    k = next;
  }
}
/** The window takes the shape of the picture, as large as the screen lets it. The narrowest has room for the two rows. */
async function fitWindow() {
  if (!tauri) return;
  const margin = 16;
  const rest = document.querySelector('.wip-head').offsetHeight + document.querySelector('.wip-panel').offsetHeight + margin * 2 + 8;
  const k = Math.min(shape.view, (screen.availWidth - margin * 2) / shape.w, (screen.availHeight - rest) / shape.h);
  const width = Math.max(506, Math.round(shape.w * k)) + margin * 2;
  try {
    await tauri.core.invoke('size_wip', { width, height: Math.round(shape.h * k) + rest });
  } catch (e) {
    console.error('窓の大きさを変えられませんでした', e);
  }
}
function fitAndRender() {
  fitCanvas();
  render();
}
window.addEventListener('resize', fitAndRender);
if (tauri) new ResizeObserver(fitAndRender).observe($('viewport'));

function setView(next) {
  view = next;
  views.set(shape.id, view);
  render();
}

/** Whether the fonts and stamps are there; a picture saved earlier could lack some of the parts. */
let prepared = false;
let loading = false;
let saving = false;

function updateSaveButtons() {
  $('save').disabled = image === null || !prepared || loading || saving || !framePicture();
  if ($('save').disabled) showSaveMenu(false);
}

/** Shows what fits: the sign to choose a picture, or the button to clear it. */
function showPicture() {
  const has = image !== null;
  $('empty').hidden = has;
  $('clear').hidden = !has;
  stage.classList.toggle('has-image', has);
  for (const id of ['add-text', 'add-stamp', 'reset']) $(id).disabled = !prepared;
  updateSaveButtons();
  fitCanvas();
}

/** Counts up with each picture asked for, so a slow one cannot replace a later one. */
let asked = 0;

function clearPicture() {
  asked++;
  loading = false;
  select(null);
  settle();
  // What was typed over the name was only for that picture.
  pictureName = null;
  if (prepared) parts = applyAccountName(accountName);
  clearTimeout(readyTimer);
  readyTimer = 0;
  pictureRequest = null;
  pendingPicture = null;
  ready = null;
  image?.close?.();
  image = null;
  unsavedPicture = false;
  outline = null;
  name = 'wip';
  views.clear();
  showStamps(false);
  showPicture();
  setView(CENTER);
  newPicture();
}

/** The picture in `file` as an img element, for the canvas fallback. */
async function loadPicture(file, url) {
  const picture = new Image();
  await new Promise((done, fail) => {
    picture.onload = done;
    picture.onerror = () => fail(new Error(`読めない画像: ${file.name}`));
    picture.src = url;
  });
  return picture;
}

/** The picture in `file`, shrunk at once when it is large so the full size is not kept. A RangeError tells why it is refused. */
async function workCopy(file) {
  // Refused from the header, before the picture is decoded.
  const size = await checkedImageSize(file);
  if (!size) throw new RangeError(IMAGE_UNREADABLE);
  const url = URL.createObjectURL(file);
  try {
    const { width, height } = size;
    const { w, h } = workSize(width, height);
    try {
      // From the file, not the img element: the browser then decodes it away from the page.
      if (w === width && h === height) return await createImageBitmap(file);
      const small = await createImageBitmap(file, { resizeWidth: w, resizeHeight: h, resizeQuality: 'high' });
      if (small.width === w && small.height === h) return small;
      small.close();
    } catch (e) {
      console.error('ImageBitmap を作れないため Canvas で画像を開きます', e);
    }
    // Use a canvas when bitmap creation fails or ignores the requested size.
    const picture = await loadPicture(file, url);
    const c = document.createElement('canvas');
    c.width = w;
    c.height = h;
    const ctx = c.getContext('2d');
    ctx.imageSmoothingQuality = 'high';
    ctx.drawImage(picture, 0, 0, w, h);
    return c;
  } finally {
    URL.revokeObjectURL(url);
  }
}

async function load(file) {
  if (!file) return;
  const turn = ++asked;
  loading = true;
  updateSaveButtons();
  let next;
  try {
    next = await workCopy(file);
    if (turn !== asked) return;
    // Whether the picture has a line decides how it is placed, so it is found before the picture is shown.
    const line = await findOutline(next);
    if (turn !== asked) return;
    const nextAccount = await readAccountName();
    if (turn !== asked) return;
    if (selectedId === ACCOUNT_PART) select(null);
    else letGo();
    settle();
    accountName = nextAccount;
    pictureName = null;
    if (prepared) {
      // The window may have been open since yesterday.
      const day = wipDay(new Date());
      parts = parts.map(p => withToday(p, day));
      parts = applyAccountName(accountName);
      keepParts();
    }
    image?.close?.();
    image = next;
    unsavedPicture = true;
    savedLooks.clear();
    outline = line;
    name = file.name.replace(/\.[^.]+$/, '') || 'wip';
    showPicture();
    views.clear();
    setView(CENTER);
    newPicture();
  } catch (e) {
    console.error(e);
    if (turn === asked) toast(e instanceof RangeError ? e.message : `開けない画像です: ${file.name}`);
  } finally {
    if (turn === asked) {
      loading = false;
      updateSaveButtons();
    }
    if (next !== image) next?.close?.();
  }
}

/** Pointer position in units of the short side, from the middle of the frame. */
function at(e) {
  const r = canvas.getBoundingClientRect();
  const unit = Math.min(r.width, r.height);
  return { x: (e.clientX - r.left - r.width / 2) / unit, y: (e.clientY - r.top - r.height / 2) / unit };
}

/** Takes the parts along to another shape. Before the stamps are there they have no size to go by. */
function followShape(next) {
  if (!prepared) return;
  const from = partsShape;
  partsShape = next;
  // The parts keep their size and angle; each goes to the same place in the new shape, moved in where it would not fit.
  // Those the taste has laid out have a place of their own in each shape; so has everything while a layout is made (tools/wip-arrange).
  if (next.id === from.id || !parts.length || arranged || trialParams.has('arrange')) return;
  parts = parts.map(p => ({ ...p, spots: { ...p.spots, [next.id]: carrySpot(from, next, p.spots[from.id], boxOf(p)) } }));
  keepParts();
}
/** So does the picture: the same angle and zoom, its middle at the same place relative to the frame. */
const carriedView = (from, to, v) => clampWipView(placed(), to, { ...v, x: v.x * to.w / from.w, y: v.y * to.h / from.h });

function setShape(next) {
  letGo();
  settle();
  followShape(next);
  const carried = image && next.id !== shape.id ? carriedView(shape, next, view) : null;
  shape = next;
  $('modal').dataset.shape = shape.id;
  fitWindow();
  fitCanvas();
  for (const b of $('shapes').children) {
    const on = b.dataset.shape === shape.id;
    b.classList.toggle('on', on);
    b.setAttribute('aria-checked', String(on));
  }
  loadFrame();
  updateSaveButtons();
  if (image) setView(carried ?? views.get(shape.id) ?? CENTER); else render();
  rebase();
}
$('shapes').append(...WIP_SHAPES.map(s => {
  const b = document.createElement('button');
  b.type = 'button';
  b.className = 'chip-filter';
  b.dataset.shape = s.id;
  b.setAttribute('role', 'radio');
  b.setAttribute('aria-label', s.label);
  b.title = s.label;
  // The button shows the shape itself, 16px on its long side.
  const k = 16 / Math.max(s.w, s.h);
  const icon = document.createElement('span');
  icon.className = 'wip-shape-icon';
  icon.style.width = `${Math.round(s.w * k)}px`;
  icon.style.height = `${Math.round(s.h * k)}px`;
  b.append(icon);
  b.addEventListener('click', () => setShape(s));
  return b;
}));

/** Goes to another taste, with the parts as they were left there, or as it lays them out. */
function openTaste(next) {
  if (next.id === taste.id) return;
  letGo();
  settle();
  keepNow();
  setTaste(next);
  readParts();
  if (!prepared) return;
  partsRead = true;
  if (!stored) { arrange(); rebase(); return; }
  parts = applyAccountName(accountName);
  // The shape can have been changed since: the parts follow as they would have.
  followShape(shape);
  keepParts();
  render();
  rebase();
}
/** Changes the frame and the stamps to choose from. A color chosen for a text stays; the other texts get the color of the frame. */
function setTaste(next) {
  taste = tonedTaste(next, toneIds[next.id]);
  // The frame of another taste can leave more of the picture in sight; it has to reach the edge there too.
  if (image) {
    for (const s of WIP_SHAPES) if (views.has(s.id)) views.set(s.id, clampWipView(placed(), s, views.get(s.id)));
    view = views.get(shape.id) ?? clampWipView(placed(), shape, view);
  }
  if (prepared) {
    parts = parts.map(p => retoned(p, textColor(p)));
    if (accountStyle) accountStyle = retoned(accountStyle, textColor(accountStyle));
    keepParts();
  }
  showTones();
  for (const b of $('frames').children) {
    const on = (b.dataset.taste ?? b.dataset.tones) === taste.id;
    b.classList.toggle('on', on);
    if (b.dataset.taste) b.setAttribute('aria-checked', String(on));
    else b.hidden = !on;
  }
  for (const b of $('stamps').children) b.hidden = !taste.stamps.some(s => s.id === b.dataset.stamp);
  loadFrame();
  updateSaveButtons();
  render();
}
$('frames').append(...WIP_TASTES.flatMap(t => {
  const b = document.createElement('button');
  b.type = 'button';
  b.dataset.taste = t.id;
  b.setAttribute('role', 'radio');
  b.innerHTML = `<svg viewBox="0 0 40 40" width="14" height="14" aria-hidden="true">${t.mark}</svg>`;
  const name = document.createElement('span');
  if (t.spacing) {
    b.setAttribute('aria-label', t.label);
    name.append(...[...t.label].map((letter, i) => {
      const span = document.createElement('span');
      span.textContent = letter;
      span.style.letterSpacing = `${t.spacing[i]}px`;
      return span;
    }));
  } else name.textContent = t.label;
  b.append(name);
  b.addEventListener('click', () => openTaste(t));
  return t.tones?.length > 1 ? [b, toneButtons(t)] : [b];
}));

/** The tones of a taste, in its part of the capsule while it is the chosen one. */
function showTones() {
  $('empty').style.color = taste.tone?.ink ?? '';
  showColors();
  for (const b of $('frames').querySelectorAll('[data-tone]')) {
    b.setAttribute('aria-checked', String(b.parentElement.dataset.tones === taste.id && b.dataset.tone === taste.tone.id));
  }
}
function toneButtons(owner) {
  const box = document.createElement('div');
  box.className = 'wip-tones';
  box.dataset.tones = owner.id;
  box.setAttribute('role', 'radiogroup');
  box.setAttribute('aria-label', `${owner.label}の配色`);
  box.append(...owner.tones.map(t => {
    const b = document.createElement('button');
    b.type = 'button';
    b.dataset.tone = t.id;
    b.style.setProperty('--tone', t.color);
    b.title = t.label;
    b.setAttribute('role', 'radio');
    b.setAttribute('aria-label', t.label);
    b.addEventListener('click', () => setTone(t));
    return b;
  }));
  return box;
}
/** Shows the stamps in the tone; those on the picture change with it. */
function toneStamps() {
  for (const s of WIP_STAMPS) {
    const picture = stampPictures.get(stampSrc(s, toneIds[s.taste])) ?? stampPictures.get(s.src);
    if (picture) stamps.set(s.id, picture);
  }
  for (const b of $('stamps').children) {
    const stamp = WIP_STAMPS.find(s => s.id === b.dataset.stamp);
    b.firstChild.src = stampSrc(stamp, toneIds[stamp.taste]);
  }
}
/** Everything keeps its place; the frame, the stamps and the texts whose color was not chosen by hand change. */
function setTone(next) {
  if (next === taste.tone) return;
  letGo();
  settle();
  toneIds = { ...toneIds, [taste.id]: next.id };
  try {
    localStorage.setItem(TONES, JSON.stringify(toneIds));
  } catch (e) {
    console.error('WIP の色を保存できませんでした', e);
  }
  toneStamps();
  setTaste(WIP_TASTES.find(t => t.id === taste.id));
  rebase();
}

const measure = document.createElement('canvas').getContext('2d');
/** A stamp whose picture could not be read still has a box, so it can be taken away. */
const boxOf = part => part.stamp ? wipStampBox(stamps.get(part.stamp) ?? { width: 1, height: 1 }) : wipTextBox(measure, part);
/** One CSS pixel in units of the short side. */
const cssPixel = () => 1 / Math.min(canvas.clientWidth, canvas.clientHeight);

let keepTimer = 0;
/** Remembers the parts a moment after the last change, so a drag writes once and not at every step. */
function keepParts() {
  const account = parts.find(p => p.id === ACCOUNT_PART);
  if (account) accountStyle = { ...account, text: '', sample: undefined };
  clearTimeout(keepTimer);
  keepTimer = setTimeout(keepNow, 300);
}
/** Whether the parts have been restored or made for the first time. */
let partsRead = false;
function keepNow() {
  clearTimeout(keepTimer);
  if (!partsRead) return true;
  try {
    const stored = parts.filter(p => p.id !== ACCOUNT_PART);
    if (accountStyle) stored.unshift(accountStyle);
    localStorage.setItem(ofTaste(STORE), JSON.stringify(stored));
    localStorage.setItem(ofTaste(SEEN_IN), partsShape.id);
    return true;
  } catch (e) {
    console.error('WIP の編集を保存できませんでした', e);
    return false;
  }
}
window.addEventListener('pagehide', keepNow);
const SAVING_NOW = '書き出しが終わってから閉じてください';
window.addEventListener('wip-before-quit', e => {
  if (saving) {
    e.preventDefault();
    toast(SAVING_NOW);
    return;
  }
  stopEditing(true);
  if (!keepNow() && e.detail?.update) {
    e.preventDefault();
    toast('WIPの編集を保存できませんでした');
    return;
  }
  if (!isUnsaved()) return;
  e.preventDefault();
  // The question is on the screen already.
  if (!$('confirm-modal').hidden) return;
  // An update goes on from its own window once this one is closed.
  if (e.detail?.update) closeWip(); else quitAfterAsking();
});

let closeSaveFailed = false;
/** Whether the picture shown has not been written to a file yet: closing would lose it with its place and size. */
let unsavedPicture = false;
/** How it was written to files since it was opened, each as `asShown` tells it. */
const savedLooks = new Set();
/** All that makes the picture look as it does, in the shape that is shown. */
const asShown = () => JSON.stringify([shape.id, taste.id, toneIds, view, parts.map(({ spots, ...part }) => [part, spots[shape.id]])],
  (_, n) => (typeof n === 'number' ? Math.round(n * 1e4) / 1e4 : n));
const isUnsaved = () => unsavedPicture || (image !== null && !savedLooks.has(asShown()));

const CLOSE = { ok: '閉じる', message: '書き出さないで閉じますか？' };
const QUIT = { ok: '終了する', message: '書き出さないでPattyを終了しますか？' };
/** Asks before the picture is lost. */
function confirmLoss({ ok, message }) {
  $('confirm-message').textContent = message;
  $('confirm-ok').textContent = ok;
  $('modal').inert = true;
  $('confirm-modal').hidden = false;
  $('confirm-cancel').focus();
  return new Promise(resolve => {
    const answer = ok => {
      $('modal').inert = false;
      $('confirm-modal').hidden = true;
      $('confirm-ok').onclick = $('confirm-cancel').onclick = $('confirm-modal').onkeydown = null;
      resolve(ok);
    };
    $('confirm-ok').onclick = () => answer(true);
    $('confirm-cancel').onclick = () => answer(false);
    $('confirm-modal').onkeydown = e => { if (e.key === 'Escape') answer(false); };
  });
}

async function quitAfterAsking() {
  if (!await confirmLoss(QUIT)) return;
  // Not asked again on the way out.
  unsavedPicture = false;
  if (image) savedLooks.add(asShown());
  try {
    await tauri.core.invoke('quit_from_wip');
  } catch (e) {
    toast(String(e));
  }
}

async function closeWip() {
  const button = $('close');
  // Asked already, also whether to quit: the answer is for that.
  if (button.disabled || $('confirm-modal').hidden === false) return;
  if (saving) { toast(SAVING_NOW); return; }
  button.disabled = true;
  try {
    stopEditing(true);
    if (!keepNow() && !closeSaveFailed) {
      closeSaveFailed = true;
      throw new Error('WIPの編集を保存できませんでした');
    }
    if (isUnsaved() && !await confirmLoss(CLOSE)) return;
    if (tauri) await tauri.core.invoke('close_wip');
    else window.close();
  } catch (e) {
    toast(String(e));
  } finally {
    button.disabled = false;
  }
}
$('close').addEventListener('click', closeWip);
window.addEventListener('wip-close-requested', async event => {
  event.preventDefault();
  // The page answers, so the next request may ask again instead of closing by force.
  await tauri.core.invoke('keep_wip_open');
  return closeWip();
});

function changePart(id, change) {
  touch();
  parts = parts.map(p => p.id === id ? { ...p, ...change } : p);
  keepParts();
  render();
}
const setSpot = (part, spot) => changePart(part.id, { spots: { ...part.spots, [shape.id]: clampSpot(shape, spot) } });

/** Changes the text or the font; the start of the text stays where it is in every shape. */
function restyle(part, change) {
  const before = boxOf(part).w;
  const after = boxOf({ ...part, ...change }).w;
  const spots = Object.fromEntries(WIP_SHAPES.map(s => [s.id, keepStart(s, part.spots[s.id], before, after)]));
  changePart(part.id, { ...change, spots });
}

function select(id) {
  if (editing) stopEditing(true);
  letGo();
  showMenu(null);
  selectedId = id === PICTURE && !image ? null : id;
  showStamps(false);
  render();
}

/** The second row under the picture: the stamps to choose from, or else the looks of a text, pale while none is selected. */
function showStamps(on) {
  picking = on;
  const part = selected();
  const isText = !picking && part !== null && !part.stamp;
  $('stamps').hidden = !picking;
  $('text-tools').hidden = picking;
  for (const b of $('text-tools').querySelectorAll('button, input')) b.disabled = !isText;
  $('add-stamp').classList.toggle('on', picking);
  $('add-stamp').setAttribute('aria-expanded', String(picking));
  showStyle(isText ? part : null);
}

function showStyle(part) {
  // The color that goes with the frame, the one last chosen by hand, and the picker.
  const [preset, used, picker] = $('colors').children;
  preset.style.background = textColor(part);
  used.style.background = usedColor ?? '';
  used.disabled = usedColor === null;
  for (const b of $('fonts').children) {
    const on = b.dataset.font === part?.font;
    b.classList.toggle('on', on);
    b.setAttribute('aria-checked', String(on));
  }
  const on = part && (!part.ownColor ? preset : part.color === usedColor ? used : picker);
  for (const b of [preset, used, picker]) b.classList.toggle('on', b === on);
  if (part) picker.value = part.color;
}

function removePart(id) {
  if (id === ACCOUNT_PART) hideAccount(true);
  editing = false;
  $('part-text').hidden = true;
  parts = parts.filter(p => p.id !== id);
  touch();
  keepParts();
  select(null);
}

/** The outline with its two handles follows the selected part. */
function showSelection() {
  const part = selected();
  const picture = selectedId === PICTURE && image !== null;
  $('part').hidden = part === null && !picture;
  $('part').classList.toggle('is-picture', picture);
  if (picture) { showPictureBox(); return; }
  if (!part) return;
  const spot = part.spots[shape.id];
  const unit = 1 / cssPixel();
  const box = boxOf(part);
  const pad = 6;
  const w = Math.max(16, box.w * spot.size * unit + pad * 2);
  const h = Math.max(16, box.h * spot.size * unit + pad * 2);
  Object.assign($('part').style, {
    width: `${w}px`,
    height: `${h}px`,
    left: `${canvas.clientWidth / 2 + spot.x * unit - w / 2}px`,
    top: `${canvas.clientHeight / 2 + spot.y * unit - h / 2}px`,
    transform: `rotate(${spot.angle}deg)`,
  });
  // The × stays upright, or it would read as a +.
  $('part-remove').style.transform = `rotate(${-spot.angle}deg)`;
  $('part').classList.toggle('is-editing', editing);
  $('part').classList.toggle('is-snapped', isSnapped(spot.angle));
  if (editing) Object.assign($('part-text').style, { font: wipFont(part.font, spot.size * unit), lineHeight: '1.3', color: part.color, width: `${Math.max(40, w + 12)}px` });
}

/**
 * The box of the chosen picture: the part of the finished image it covers, with the handle in its lower right corner.
 * The edge is the edge of the file, not the border, since not every frame will have one.
 */
function showPictureBox() {
  const unit = 1 / cssPixel();
  const { w, h } = wipPictureSize(placed(), shape, view.zoom);
  const a = view.angle * Math.PI / 180;
  const c = Math.abs(Math.cos(a));
  const s = Math.abs(Math.sin(a));
  const reach = { w: w * c + h * s, h: w * s + h * c };
  const win = { w: shape.w, h: shape.h };
  const left = Math.max(-win.w / 2, view.x - reach.w / 2);
  const right = Math.min(win.w / 2, view.x + reach.w / 2);
  const top = Math.max(-win.h / 2, view.y - reach.h / 2);
  const bottom = Math.min(win.h / 2, view.y + reach.h / 2);
  Object.assign($('part').style, {
    width: `${Math.max(24, (right - left) * unit)}px`,
    height: `${Math.max(24, (bottom - top) * unit)}px`,
    left: `${canvas.clientWidth / 2 + left * unit}px`,
    top: `${canvas.clientHeight / 2 + top * unit}px`,
    transform: '',
  });
  $('part').classList.remove('is-editing');
  $('part').classList.toggle('is-snapped', isSquareAngle(view.angle));
}

/** The part as it was when the editing began. Each change starts from it, so the place comes back when the text gets shorter again. */
let before = null;
let arrangedBefore = false;
function startEditing() {
  const part = selected();
  if (!part || part.stamp || editing) return;
  editing = true;
  before = part;
  arrangedBefore = arranged;
  $('part-text').value = part.text;
  $('part-text').hidden = false;
  showSelection();
  $('part-text').focus();
  $('part-text').select();
  render();
}

function stopEditing(keep) {
  if (!editing) return;
  editing = false;
  $('part-text').hidden = true;
  const part = selected();
  if (!part) return;
  const text = part.text.trim();
  if (!keep) {
    changePart(part.id, { text: before.text, spots: before.spots });
    if (arrangedBefore) untouch();
  } else if (!text) removePart(part.id);
  else if (before.sample) nameAccount(text);
  else {
    if (part.id === ACCOUNT_PART && part.text !== before.text) pictureName = text;
    if (part.day && !part.text.includes(part.day)) changePart(part.id, { day: undefined });
  }
  settle();
  render();
}
// The Japanese input can send its last change after another part was chosen.
$('part-text').addEventListener('input', e => {
  if (!editing) return;
  if (before.id === ACCOUNT_PART) changePart(before.id, { text: e.target.value });
  else restyle(before, { text: e.target.value });
});
$('part-text').addEventListener('blur', () => stopEditing(true));
/**
 * Whether the Japanese input is choosing words. WebKit can send the Enter that ends it after compositionend,
 * with isComposing already false, so the end counts until the next turn of the event loop.
 */
let composing = false;
$('part-text').addEventListener('compositionstart', () => { composing = true; });
$('part-text').addEventListener('compositionend', () => { setTimeout(() => { composing = false; }); });
$('part-text').addEventListener('keydown', e => {
  e.stopPropagation();
  // Enter and Escape that belong to the Japanese input are not ours.
  if (composing || e.isComposing || e.keyCode === 229) return;
  if (e.key === 'Enter') stopEditing(true);
  if (e.key === 'Escape') stopEditing(false);
});

/** Shows the lines the part has snapped to; none without an argument. */
function showLines({ lineX = null, lineY = null } = {}) {
  const unit = 1 / cssPixel();
  $('line-x').hidden = lineX === null;
  $('line-y').hidden = lineY === null;
  if (lineX !== null) $('line-x').style.left = `${canvas.clientWidth / 2 + lineX * unit}px`;
  if (lineY !== null) $('line-y').style.top = `${canvas.clientHeight / 2 + lineY * unit}px`;
}

/** The topmost part under the point. */
/** Where each stamp is painted, by id. */
const inks = new Map();
/**
 * The part under the point, the top one first. A stamp counts only where it is painted, so what is under its
 * see-through gaps can be taken; the chosen part counts in all its box, so it is easy to take again.
 */
function partAt(point) {
  const pad = 8 * cssPixel();
  return visibleParts().findLast(p => {
    const spot = p.spots[shape.id];
    const box = boxOf(p);
    if (!hitsSpot(spot, box, point, pad)) return false;
    const ink = p.stamp && p.id !== selectedId ? inks.get(p.stamp) : null;
    return !ink || hitsInk(ink, spot, box, point, pad);
  }) ?? null;
}

const pointers = new Map();
let movingPart = false;
/** Where the pointers have taken the part without snapping; from the snapped place small steps would never get away. */
let freeSpot = null;
/** A pinch on the trackpad in WebKit: the zoom of the picture and the place of the part when it began. */
let gesture = null;
/** The angle the fingers have taken the picture to without snapping; from straight small turns would never get away. */
let freePicture = null;

/** Ends every drag and pinch under way. What they started from no longer fits once the selection, the shape or the picture changes. */
function letGo() {
  pointers.clear();
  movingPart = false;
  freeSpot = null;
  freePicture = null;
  turning = null;
  gesture = null;
  showLines();
  stage.classList.remove('is-moving');
}

canvas.addEventListener('pointerdown', e => {
  if (e.button !== 0 || pointers.size >= 2) return;
  if (!pointers.size) {
    const hit = partAt(at(e));
    const had = selectedId !== null;
    // Where there is no part, the picture is taken.
    const id = hit?.id ?? (image ? PICTURE : null);
    if (selectedId !== id || editing) select(id);
    movingPart = hit !== null;
    if (!hit && !image) { if (!had) $('file').click(); return; }
  }
  canvas.setPointerCapture(e.pointerId);
  pointers.set(e.pointerId, at(e));
  stage.classList.add('is-moving');
});
canvas.addEventListener('dblclick', e => {
  const hit = partAt(at(e));
  if (hit) { select(hit.id); startEditing(); }
});
canvas.addEventListener('pointermove', e => {
  const from = pointers.get(e.pointerId);
  const to = at(e);
  if (!from) { stage.classList.toggle('on-part', partAt(to) !== null); return; }
  const other = [...pointers].find(([id]) => id !== e.pointerId)?.[1];
  pointers.set(e.pointerId, to);
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  if (movingPart) {
    const part = selected();
    if (!part) return;
    const spot = part.spots[shape.id];
    const start = freeSpot ?? spot;
    if (!other) {
      freeSpot = { ...start, x: start.x + dx, y: start.y + dy };
      const others = parts.filter(p => p !== part).map(p => spotBounds(p.spots[shape.id], boxOf(p)));
      const bounds = spotBounds(freeSpot, boxOf(part));
      const place = snapPlace(shape, taste.border ?? WIP_BORDER, bounds, others, snapReach(bounds) * cssPixel());
      showLines(place);
      setSpot(part, { ...freeSpot, x: place.x, y: place.y, angle: snapAngle(freeSpot.angle) });
      return;
    }
    // Two fingers: move with their middle, resize with their distance and turn with their direction.
    const arm = p => ({ x: p.x - other.x, y: p.y - other.y });
    showLines();
    const moved = { ...start, x: start.x + dx / 2, y: start.y + dy / 2 };
    // With the fingers almost together a tiny move would be half a turn.
    const close = [from, to].some(p => Math.hypot(p.x - other.x, p.y - other.y) < 0.03);
    freeSpot = close ? moved : turnSpot(shape, moved, arm(from), arm(to));
    setSpot(part, { ...freeSpot, angle: snapAngle(freeSpot.angle) });
    return;
  }
  if (!other) {
    setView(clampWipView(placed(), shape, { ...view, x: view.x + dx, y: view.y + dy }));
    return;
  }
  // Two fingers: move with their middle, zoom with their distance and turn with their direction.
  const gap = p => Math.max(0.01, Math.hypot(p.x - other.x, p.y - other.y));
  const turn = [from, to].some(p => gap(p) < 0.03) ? 0
    : (Math.atan2(to.y - other.y, to.x - other.x) - Math.atan2(from.y - other.y, from.x - other.x)) * 180 / Math.PI;
  freePicture = (freePicture ?? view.angle) + turn;
  const moved = { ...view, x: view.x + dx / 2, y: view.y + dy / 2, angle: snapPictureAngle(freePicture) };
  setView(zoomWipView(placed(), shape, moved, view.zoom * gap(to) / gap(from), (to.x + other.x) / 2, (to.y + other.y) / 2));
});
const release = e => {
  pointers.delete(e.pointerId);
  showLines();
  if (pointers.size) return;
  freeSpot = null;
  freePicture = null;
  stage.classList.remove('is-moving');
};
canvas.addEventListener('pointerup', release);
canvas.addEventListener('pointercancel', release);
canvas.addEventListener('lostpointercapture', release);

// The round handle: away from the middle resizes, around it turns.
$('part-turn').addEventListener('pointerdown', e => {
  if (turning) return;
  const p = at(e);
  if (selectedId === PICTURE) {
    turning = { pointer: e.pointerId, picture: view, from: { x: p.x - view.x, y: p.y - view.y } };
    e.target.setPointerCapture(e.pointerId);
    e.preventDefault();
    return;
  }
  const spot = selected().spots[shape.id];
  turning = { pointer: e.pointerId, spot, from: { x: p.x - spot.x, y: p.y - spot.y } };
  e.target.setPointerCapture(e.pointerId);
  e.preventDefault();
});
$('part-turn').addEventListener('pointermove', e => {
  if (turning?.pointer !== e.pointerId) return;
  const p = at(e);
  if (turning.picture) {
    // Away from the middle of the picture grows it, around it turns it.
    const start = turning.picture;
    const to = { x: p.x - start.x, y: p.y - start.y };
    const k = Math.hypot(to.x, to.y) / Math.max(1e-6, Math.hypot(turning.from.x, turning.from.y));
    const turn = (Math.atan2(to.y, to.x) - Math.atan2(turning.from.y, turning.from.x)) * 180 / Math.PI;
    const angle = snapPictureAngle(start.angle + turn);
    setView(clampWipView(placed(), shape, { ...start, angle, zoom: start.zoom * k }));
    return;
  }
  const spot = turnSpot(shape, turning.spot, turning.from, { x: p.x - turning.spot.x, y: p.y - turning.spot.y });
  setSpot(selected(), { ...spot, angle: snapAngle(spot.angle) });
});
for (const type of ['pointerup', 'pointercancel', 'lostpointercapture']) $('part-turn').addEventListener(type, e => { if (turning?.pointer === e.pointerId) turning = null; });
$('part-remove').addEventListener('click', () => removePart(selectedId));
window.addEventListener('keydown', e => {
  if (picking && e.key === 'Escape') { showStamps(false); return; }
  if (selectedId === null || editing) return;
  if (e.key === 'Escape') { select(null); return; }
  if (selectedId === PICTURE) return;
  // With a slider or a button in hand the keys are theirs; the part goes only when nothing else has them.
  const focus = document.activeElement;
  if (focus && focus !== document.body && focus !== canvas) return;
  if (e.key === 'Delete' || e.key === 'Backspace') { e.preventDefault(); removePart(selectedId); }
});

// A trackpad pinch arrives as a wheel with ctrlKey, except in WebKit, which sends gesture events.
let lastWheel = 0;
canvas.addEventListener('wheel', e => {
  e.preventDefault();
  // One turn of the wheel sends many of these.
  if (e.timeStamp - lastWheel > 400) settle();
  lastWheel = e.timeStamp;
  const step = e.deltaMode === 1 ? e.deltaY * 16 : e.deltaY;
  const k = Math.exp(-step * (e.ctrlKey ? 0.01 : 0.002));
  const part = selected();
  if (part) {
    const spot = part.spots[shape.id];
    if (!editing) setSpot(part, { ...spot, size: spot.size * k });
    return;
  }
  if (!image) return;
  const p = at(e);
  setView(zoomWipView(placed(), shape, view, view.zoom * k, p.x, p.y));
}, { passive: false });
canvas.addEventListener('gesturestart', e => { e.preventDefault(); settle(); gesture = { zoom: view.zoom, angle: view.angle, spot: selected()?.spots[shape.id] ?? null }; });
canvas.addEventListener('gestureend', e => { e.preventDefault(); gesture = null; });
canvas.addEventListener('gesturechange', e => {
  e.preventDefault();
  if (!gesture) return;
  const { zoom, spot } = gesture;
  if (spot) {
    if (!editing) setSpot(selected(), { ...spot, size: spot.size * e.scale, angle: snapAngle(spot.angle + e.rotation) });
    return;
  }
  if (!image) return;
  const p = at(e);
  setView(zoomWipView(placed(), shape, { ...view, angle: snapPictureAngle(gesture.angle + e.rotation) }, zoom * e.scale, p.x, p.y));
});

// ---------- undo ----------
/** Each taste has steps of its own, as it has its own parts. */
const histories = new Map(WIP_TASTES.map(t => [t.id, createHistory()]));
/** All that can be taken back. The account name is made anew from its look, so it is not among the parts. */
const undoState = () => ({
  parts: { parts: parts.filter(p => p.id !== ACCOUNT_PART), accountStyle, accountHidden, arranged, shape: partsShape.id },
  name: { pictureName },
  view: image && { view, shape: shape.id },
});
const isBusy = () => !prepared || editing || pointers.size > 0 || turning !== null || gesture !== null;
/** Makes a step of what was changed, unless it is still going on. */
function settle() { if (!isBusy()) histories.get(taste.id).settle(undoState()); }
/** What has just changed is not a step. */
function rebase() { if (prepared) histories.get(taste.id).rebase(undoState()); }
/** The steps that moved the picture before, or changed the name for it, belong to another one. */
function newPicture() {
  for (const h of histories.values()) for (const group of ['view', 'name']) h.forget(group);
  rebase();
}
const shapeOf = id => WIP_SHAPES.find(s => s.id === id);

function runUndo(way) {
  if (!prepared || editing || !$('confirm-modal').hidden) return;
  letGo();
  settle();
  const to = histories.get(taste.id)[way]();
  if (!to) return;
  if (to.parts) {
    const was = to.parts;
    if (was.accountHidden !== accountHidden) hideAccount(was.accountHidden);
    // The tone can have been changed since.
    accountStyle = was.accountStyle && retoned(was.accountStyle, textColor(was.accountStyle));
    parts = was.parts.map(p => retoned(p, textColor(p)));
    parts = applyAccountName(accountName);
    partsShape = shapeOf(was.shape);
    if (was.arranged) untouch(); else touch();
    followShape(shape);
    keepParts();
  }
  if (to.name) {
    pictureName = to.name.pictureName;
    parts = applyAccountName(accountName);
    keepParts();
  }
  if (to.view && image) setView(carriedView(shapeOf(to.view.shape), shape, to.view.view));
  if (selectedId !== null && selectedId !== PICTURE && !selected()) select(null);
  showStamps(picking);
  rebase();
  render();
}
// What the last action changed is settled when the next one begins.
for (const type of ['pointerdown', 'keydown']) window.addEventListener(type, settle, true);
const isMacos = /Mac/i.test(navigator.platform);
blockBrowserKeys(() => isMacos);
window.addEventListener('keydown', e => {
  const way = undoKey(e, isMacos);
  if (!way || typesText(e.target)) return;
  e.preventDefault();
  runUndo(way);
});

// The picture's own menu: putting it back as it came.
function showMenu(point) {
  $('picture-menu').hidden = point === null;
  if (point === null) return;
  const menu = $('picture-menu');
  const x = Math.min(point.x, canvas.clientWidth - menu.offsetWidth - 4);
  const y = Math.min(point.y, canvas.clientHeight - menu.offsetHeight - 4);
  Object.assign(menu.style, { left: `${x}px`, top: `${y}px` });
}
canvas.addEventListener('contextmenu', e => {
  e.preventDefault();
  if (!image || partAt(at(e))) { showMenu(null); return; }
  if (selectedId !== PICTURE) select(PICTURE);
  const r = canvas.getBoundingClientRect();
  showMenu({ x: e.clientX - r.left, y: e.clientY - r.top });
});
$('picture-reset').addEventListener('click', () => {
  showMenu(null);
  if (image) setView(clampWipView(placed(), shape, CENTER));
});
window.addEventListener('pointerdown', e => { if (!$('picture-menu').contains(e.target)) showMenu(null); }, true);
window.addEventListener('keydown', e => { if (e.key === 'Escape' && !$('picture-menu').hidden) { e.stopImmediatePropagation(); showMenu(null); } }, true);
window.addEventListener('blur', () => showMenu(null));
$('clear').addEventListener('click', clearPicture);
$('empty').addEventListener('click', () => $('file').click());
$('file').addEventListener('change', e => { load(e.target.files[0]); e.target.value = ''; });

// The whole page takes the drop, so a near miss does not open the picture in the browser.
window.addEventListener('dragover', e => {
  e.preventDefault();
  if (e.dataTransfer.types.includes('Files')) stage.classList.add('is-over');
});
window.addEventListener('dragleave', e => { if (!e.relatedTarget) stage.classList.remove('is-over'); });
window.addEventListener('drop', e => {
  e.preventDefault();
  stage.classList.remove('is-over');
  if ($('confirm-modal').hidden === false) return; // it asks about the picture that is there
  load(e.dataTransfer.files[0]);
});

const PSD = 'image/vnd.adobe.photoshop';
/** The image that was drawn on `flat`, with its layers. */
function layeredFile(flat, picture, size, shownView, shownLook, shownShape, shownParts, shownStamps) {
  const { width, height } = flat;
  const stampIds = shownParts.filter(p => p.stamp).map(p => p.id);
  const layerName = p => p.stamp ? `スタンプ${String(stampIds.indexOf(p.id) + 1).padStart(2, '0')}`
    : p.id === ACCOUNT_PART ? 'アカウント名' : p.day ? '日付' : [...p.text.replace(/\s+/g, ' ')].slice(0, 30).join('');
  const makeCanvas = (w, h) => Object.assign(document.createElement('canvas'), { width: w, height: h });
  const layers = wipLayers(makeCanvas, width, height, picture, size, shownView, shownLook,
    shownParts.map(p => ({ ...p, name: layerName(p) })), shownShape.id, shownStamps);
  return encodePsd({ width, height, flat: flat.getContext('2d').getImageData(0, 0, width, height).data, layers });
}

async function save(type, [width, height], ext) {
  if (saving || loading || !image || !prepared || !framePicture()) return;
  saving = true;
  updateSaveButtons();
  try {
    // The picture can be another one by the time the file is ready.
    const fileName = `${name}_wip.${ext}`;
    const out = document.createElement('canvas');
    out.width = width;
    out.height = height;
    const size = wipPicturePixels(width, height, placed(), shape, view);
    const from = image;
    const shownLook = look();
    const shownView = view;
    const shownShape = shape;
    const shownParts = parts.filter(p => !p.sample);
    const shownStamps = new Map(stamps);
    const leftOut = shownParts.length < parts.length;
    const shown = asShown();
    const picture = await shrunk(from, size) ?? from;
    if (image !== from) { toast('書き出しの途中で画像が替わりました'); return; }
    const layered = drawWithNoise(() => {
      drawWip(out.getContext('2d'), width, height, picture, size, shownView, shownLook);
      drawWipParts(out.getContext('2d'), width, height, shownParts, shownShape.id, shownStamps);
      return type === PSD ? layeredFile(out, picture, size, shownView, shownLook, shownShape, shownParts, shownStamps) : null;
    }, { once: true });
    const blob = layered ?? await new Promise(resolve => out.toBlob(resolve, type, 0.92));
    out.width = 0;
    if (blob?.type !== type) throw new Error('指定の形式で画像を圧縮できませんでした');
    if (tauri) {
      // Use the WebView's binary request body without Tauri invoke's JSON fallback.
      const url = new URL(tauri.core.convertFileSrc('save', 'wip-save'));
      url.searchParams.set('name', fileName);
      let response;
      try {
        response = await fetch(url, {
          method: 'POST',
          headers: { 'Content-Type': blob.type },
          body: await blob.arrayBuffer(),
        });
      } catch (e) {
        throw new Error(`画像データを送れませんでした: ${e}`);
      }
      if (!response.ok) throw new Error(await response.text() || `保存要求に失敗しました (${response.status})`);
      // 202: the dialog was closed without saving.
      if (response.status !== 202 && image === from) {
        unsavedPicture = false;
        savedLooks.add(shown);
      }
      if (response.status !== 202 && leftOut) toast(`見本の${ACCOUNT_SAMPLE}は入れていません`);
      return;
    }
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = fileName;
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 10000);
  } catch (e) {
    console.error('画像を書き出せませんでした', e);
    toast(tauri ? `画像を書き出せませんでした: ${e?.message ?? e}` : '画像を書き出せませんでした');
  } finally {
    saving = false;
    updateSaveButtons();
  }
}

const SAVE_FORMATS = {
  png: () => save('image/png', shape.png, 'png'),
  jpeg: () => save('image/jpeg', shape.jpeg, 'jpg'),
  psd: () => save(PSD, shape.png, 'psd'),
};
const saveItems = () => [...$('save-menu').querySelectorAll('button')];
/** Above the button, as wide as it at least, with the right edges in line. */
function showSaveMenu(on) {
  const menu = $('save-menu');
  if (menu.hidden === !on) return;
  menu.hidden = !on;
  $('save').setAttribute('aria-expanded', String(on));
  if (!on) return;
  const at = $('save').getBoundingClientRect();
  menu.style.width = `${Math.max(at.width, 96)}px`;
  menu.style.left = `${at.right - menu.offsetWidth}px`;
  menu.style.top = `${Math.max(8, at.top - 4 - menu.offsetHeight)}px`;
}
$('save').addEventListener('click', e => {
  showSaveMenu($('save-menu').hidden);
  // From the keyboard, go on to the list.
  if (e.detail === 0 && !$('save-menu').hidden) saveItems()[0].focus();
});
$('save-menu').addEventListener('click', async e => {
  const format = e.target.closest('[data-format]')?.dataset.format;
  if (!format) return;
  showSaveMenu(false);
  await SAVE_FORMATS[format]();
  // From the keyboard, go back to the button; it was disabled meanwhile.
  if (e.detail === 0 && document.activeElement === document.body) $('save').focus();
});
$('save-menu').addEventListener('keydown', e => {
  const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
  if (!step) return;
  e.preventDefault();
  const items = saveItems();
  items[(items.indexOf(document.activeElement) + step + items.length) % items.length].focus();
});
$('save-menu').addEventListener('focusout', e => {
  if (e.relatedTarget && !$('save-menu').contains(e.relatedTarget)) showSaveMenu(false);
});
window.addEventListener('pointerdown', e => { if (!e.target.closest?.('#save, #save-menu')) showSaveMenu(false); }, true);
window.addEventListener('keydown', e => {
  if (e.key !== 'Escape' || $('save-menu').hidden) return;
  e.stopImmediatePropagation();
  showSaveMenu(false);
  $('save').focus();
}, true);
for (const gone of ['resize', 'blur']) window.addEventListener(gone, () => showSaveMenu(false));

function newPartId() {
  // Some WebViews do not expose randomUUID on the app's custom scheme.
  return crypto.randomUUID?.() ?? crypto.getRandomValues(new Uint32Array(4)).join('-');
}

/** A new text whose start (`side` -1), middle (0) or end (1) is at `x` in every shape. */
function newPart(text, place, extra = {}) {
  const part = { id: newPartId(), text, font: layoutLook(accountLayout()).font ?? WIP_FONTS[0].name, color: textColor(), ...extra };
  const w = boxOf(part).w;
  const spots = Object.fromEntries(WIP_SHAPES.map(s => {
    const { x, y, size, side, angle = 0 } = place(s);
    const half = side * w * size / 2;
    const turn = angle * Math.PI / 180;
    return [s.id, { x: x - half * Math.cos(turn), y: y - half * Math.sin(turn), size, angle }];
  }));
  return { ...part, spots };
}
/** Where something of a layout goes in a shape; a text ends there on the side it belongs to. */
const layoutPlace = part => s => {
  const { at: [ax, ay], inset: [dx, dy], size, angle = 0 } = part[s.id] ?? part;
  return { x: ax * s.w / 2 + (ax ? -ax * dx : dx), y: ay * s.h / 2 + (ay ? -ay * dy : dy), size, angle, side: ax };
};
const layoutLook = ({ font, color, light }) => ({ ...(font && { font }), ...(color && { color }), ...(light && { light }) });
function stampPart(stamp, place) {
  const spots = Object.fromEntries(WIP_SHAPES.map(s => {
    const { x, y, size, angle = 0 } = place(s);
    return [s.id, { x, y, size, angle }];
  }));
  return { id: newPartId(), stamp, spots };
}
/** What the taste lays out, but for the account name. */
const firstParts = today => taste.layout.filter(p => p.what !== 'account').map(p => p.stamp
  ? stampPart(p.stamp, layoutPlace(p))
  : newPart(p.what === 'day' ? today : p.text, layoutPlace(p), { ...layoutLook(p), ...(p.what === 'day' && { day: today }) }));
function arrange() {
  accountStyle = undefined;
  parts = firstParts(wipDay(new Date()));
  parts = applyAccountName(accountName);
  keepParts();
  select(null);
  render();
}
function touch() {
  if (!arranged) return;
  arranged = false;
  try {
    localStorage.setItem(ofTaste(TOUCHED), '1');
  } catch (e) {
    console.error('WIP の編集を保存できませんでした', e);
  }
}

function untouch() {
  arranged = true;
  try {
    localStorage.removeItem(ofTaste(TOUCHED));
  } catch (e) {
    console.error('WIP の編集を保存できませんでした', e);
  }
}

async function readAccountName() {
  if (!tauri) return accountName;
  try {
    return await tauri.core.invoke('wip_account_name');
  } catch (e) {
    console.error(e);
    toast(`アカウント名を読み込めませんでした: ${e}`);
    return '';
  }
}

/** What was typed over the sample is the name from now on. That alone does not count as changing the parts by hand. */
async function nameAccount(typed) {
  if (arrangedBefore && !arranged) untouch();
  if (typed === ACCOUNT_SAMPLE) return;
  parts = parts.map(p => p.id === ACCOUNT_PART ? { ...p, sample: undefined } : p);
  accountName = typed;
  keepParts();
  // It goes to the settings, so it is not taken back with the rest.
  rebase();
  if (!tauri) return;
  try {
    accountName = await tauri.core.invoke('name_wip_account', { name: typed });
  } catch (e) {
    console.error(e);
    toast(`アカウント名を保存できませんでした: ${e}`);
  }
}

function hideAccount(on) {
  accountHidden = on;
  try {
    if (on) localStorage.setItem(ACCOUNT_HIDDEN, '1');
    else localStorage.removeItem(ACCOUNT_HIDDEN);
  } catch (e) {
    console.error('アカウント名の表示を保存できませんでした', e);
  }
}

const accountLayout = () => taste.layout.find(p => p.what === 'account');
function applyAccountName(name) {
  const otherParts = parts.filter(p => p.id !== ACCOUNT_PART);
  if (accountHidden) return inLayers(otherParts);
  const shown = (pictureName ?? name).trim();
  const text = shown || ACCOUNT_SAMPLE;
  const sample = shown ? undefined : true;
  const account = accountStyle
    ? { ...accountStyle, text, sample }
    : newPart(text, layoutPlace(accountLayout()), { ...layoutLook(accountLayout()), id: ACCOUNT_PART, sample });
  accountStyle = { ...account, text: '', sample: undefined };
  return inLayers([account, ...otherParts]);
}

function storedParts() {
  try {
    // Trial only: ?reset starts again from the account name and the day.
    if (trialParams.has('reset')) {
      for (const { id } of WIP_TASTES) for (const key of [STORE, TOUCHED, SEEN_IN]) localStorage.removeItem(ofTaste(key, id));
      localStorage.removeItem(ACCOUNT_HIDDEN);
      history.replaceState(null, '', location.pathname);
      trialParams.delete('reset');
      return null;
    }
    // Nothing was changed by hand: laid out anew.
    if (localStorage.getItem(ofTaste(TOUCHED)) !== '1') return null;
    arranged = false;
    partsShape = WIP_SHAPES.find(s => s.id === localStorage.getItem(ofTaste(SEEN_IN))) ?? shape;
    return usableParts(JSON.parse(localStorage.getItem(ofTaste(STORE)) ?? 'null'), WIP_STAMPS.map(s => s.id));
  } catch (e) {
    console.error('覚えていた WIP の文字を読めませんでした', e);
    return null;
  }
}

function addText() {
  const part = clearOfButton(newPart('text', () => ({ x: 0, y: 0, size: WIP_TEXT_SIZE * 3, side: 0 })));
  parts = [...parts, part];
  touch();
  keepParts();
  select(part.id);
  startEditing();
}
function addAccount() {
  hideAccount(false);
  parts = applyAccountName(accountName);
  touch();
  keepParts();
  select(ACCOUNT_PART);
}
/** Everything as the taste lays it out, or nothing at all. The picture stays. Either can be taken back, so it does not ask. */
function resetParts() {
  pictureName = null;
  hideAccount(false);
  untouch();
  arrange();
  partsShape = shape;
  settle();
}
function removeParts() {
  hideAccount(true);
  parts = [];
  touch();
  keepParts();
  select(null);
  settle();
}
/** A menu below its button, with the left edges in line. `choose` gets the item. Returns what shows or hides it. */
function dropMenu(button, menu, width, choose) {
  const items = () => [...menu.querySelectorAll('button')];
  const show = (on, byKey = false) => {
    if (menu.hidden === !on) return;
    menu.hidden = !on;
    button.setAttribute('aria-expanded', String(on));
    if (!on) return;
    const at = button.getBoundingClientRect();
    menu.style.minWidth = '0';
    menu.style.width = `${width}px`;
    menu.style.left = `${Math.min(at.left, window.innerWidth - width - 8)}px`;
    menu.style.top = `${at.bottom + 4}px`;
    if (byKey) items()[0].focus();
  };
  menu.addEventListener('click', e => {
    const item = e.target.closest('button');
    if (!item) return;
    show(false);
    choose(item);
  });
  menu.addEventListener('keydown', e => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (!step) return;
    e.preventDefault();
    const all = items();
    all[(all.indexOf(document.activeElement) + step + all.length) % all.length].focus();
  });
  menu.addEventListener('focusout', e => {
    if (e.relatedTarget && !menu.contains(e.relatedTarget)) show(false);
  });
  window.addEventListener('pointerdown', e => { if (!button.contains(e.target) && !menu.contains(e.target)) show(false); }, true);
  window.addEventListener('keydown', e => {
    if (e.key !== 'Escape' || menu.hidden) return;
    e.stopImmediatePropagation();
    show(false);
    button.focus();
  }, true);
  return show;
}
const showAddMenu = dropMenu($('add-text'), $('add-menu'), 148, item => { if (item.dataset.add === 'account') addAccount(); else addText(); });
// The name is offered only while it is taken away; otherwise the button adds a text at once.
$('add-text').addEventListener('click', e => {
  if (!accountHidden) { addText(); return; }
  showAddMenu($('add-menu').hidden, e.detail === 0);
});
const showResetMenu = dropMenu($('reset'), $('reset-menu'), 184, item => { if (item.dataset.reset === 'first') resetParts(); else removeParts(); });
$('reset').addEventListener('click', e => showResetMenu($('reset-menu').hidden, e.detail === 0));
$('add-stamp').addEventListener('click', () => {
  const on = !picking;
  select(null);
  showStamps(on);
});
$('stamps').append(...WIP_STAMPS.map(s => {
  const b = document.createElement('button');
  b.type = 'button';
  b.dataset.stamp = s.id;
  b.disabled = true;
  b.title = s.label;
  b.setAttribute('aria-label', s.label);
  const picture = document.createElement('img');
  picture.src = s.src;
  picture.alt = '';
  picture.draggable = false;
  b.append(picture);
  b.addEventListener('click', () => {
    const part = clearOfButton(stampPart(s.id, () => ({ x: 0, y: 0, size: s.size ?? STAMP_SIZE })));
    parts = inLayers([...parts, part]);
    touch();
    keepParts();
    select(part.id);
  });
  return b;
}));
$('fonts').append(...WIP_FONTS.map(f => {
  const b = document.createElement('button');
  b.type = 'button';
  b.dataset.font = f.name;
  b.textContent = 'Aa';
  b.style.font = wipFont(f.name, 18);
  b.style.lineHeight = '0';
  b.title = f.label ?? f.name;
  b.setAttribute('role', 'radio');
  b.setAttribute('aria-label', f.label ?? f.name);
  b.addEventListener('click', () => { if (!selected() || selected().stamp) return; restyle(selected(), { font: f.name }); showStyle(selected()); });
  return b;
}));
// The system's color panel can stay open after the text is let go.
/** `own`: chosen by hand, so it stays whatever the frame is. */
const pickColor = (color, own) => { if (!selected() || selected().stamp) return; changePart(selectedId, { color, ownColor: own || undefined }); showStyle(selected()); };
function showColors() {
  const part = selected();
  showStyle(part && !part.stamp ? part : null);
}
$('colors').append((() => {
  const b = document.createElement('button');
  b.type = 'button';
  b.setAttribute('aria-label', '配色の色');
  b.addEventListener('click', () => pickColor(textColor(selected()), false));
  return b;
})(), (() => {
  const b = document.createElement('button');
  b.type = 'button';
  b.setAttribute('aria-label', '前に選んだ色');
  b.addEventListener('click', () => pickColor(usedColor, true));
  return b;
})(), (() => {
  const input = document.createElement('input');
  input.type = 'color';
  input.setAttribute('aria-label', 'ほかの色');
  input.addEventListener('input', () => {
    if (!selected() || selected().stamp) return;
    usedColor = input.value.toUpperCase();
    try {
      localStorage.setItem(USED_COLOR, usedColor);
    } catch (e) {
      console.error('WIP の文字の色を保存できませんでした', e);
    }
    pickColor(usedColor, true);
  });
  return input;
})());

try {
  toneIds = usableTones(JSON.parse(localStorage.getItem(TONES)));
} catch (e) {
  console.error('WIP の色を読めませんでした', e);
}
try {
  const color = localStorage.getItem(USED_COLOR);
  if (/^#[0-9A-F]{6}$/.test(color)) usedColor = color;
} catch (e) {
  console.error('WIP の文字の色を読めませんでした', e);
}
showStamps(false);
const today = wipDay(new Date());
try {
  accountHidden = localStorage.getItem(ACCOUNT_HIDDEN) === '1';
} catch (e) {
  console.error('アカウント名の表示を読めませんでした', e);
}
/** The parts of the taste that were changed by hand; null when there are none. */
let stored = null;
function readParts() {
  arranged = true;
  partsShape = shape;
  const day = wipDay(new Date());
  stored = storedParts()?.map(p => withToday(p, day)) ?? null;
  const account = stored?.find(p => p.id === ACCOUNT_PART);
  accountStyle = account && retoned(account, textColor(account));
  parts = (stored ?? []).filter(p => p.id !== ACCOUNT_PART).map(p => retoned(p, textColor(p)));
  partsRead = stored !== null;
}
setTaste(taste);
readParts();
setShape(shape);

/** The map of where `picture` is painted. */
function inkOf(picture) {
  const { w, h } = wipStampBox(picture);
  const width = Math.max(1, Math.round(w * INK_CELLS));
  const height = Math.max(1, Math.round(h * INK_CELLS));
  const c = document.createElement('canvas');
  c.width = width;
  c.height = height;
  const ctx = c.getContext('2d', { willReadFrequently: true });
  ctx.drawImage(picture, 0, 0, width, height);
  const { data } = ctx.getImageData(0, 0, width, height);
  return inkMap(i => data[i * 4 + 3], width, height);
}

async function loadStamp(stamp) {
  const { id } = stamp;
  const [picture] = await Promise.all(stampFiles(stamp).map(async file => {
    const read = new Image();
    read.src = file;
    await read.decode();
    read.noisy = stamp.noisy;
    read.tone = stampTone(stamp, file);
    stampPictures.set(file, read);
    return read;
  }));
  inks.set(id, inkOf(picture));
  for (const b of $('stamps').children) if (b.dataset.stamp === id) b.disabled = false;
}
// The canvas does not wait for fonts by itself, and the widths are measured with them. A font that is not there gives an empty list.
async function loadFont({ name: family }) {
  const faces = await document.fonts.load(wipFont(family, 20));
  if (!faces.length) throw new Error(`書体がありません: ${family}`);
}
const [stampResults, fontResults] = await Promise.all([
  Promise.allSettled(WIP_STAMPS.map(loadStamp)),
  Promise.allSettled(WIP_FONTS.map(loadFont)),
]);
toneStamps();
for (const [results, what] of [[stampResults, 'スタンプ'], [fontResults, '書体']]) {
  const failed = results.filter(r => r.status === 'rejected');
  if (!failed.length) continue;
  for (const r of failed) console.error(r.reason);
  toast(`${what}を読み込めませんでした`);
}
// The tone can have been changed meanwhile.
parts = parts.map(p => retoned(p, textColor(p)));
if (accountStyle) accountStyle = retoned(accountStyle, textColor(accountStyle));
if (!stored) parts = firstParts(today);
if (!image) accountName = await readAccountName();
parts = applyAccountName(accountName);
partsRead = true;
prepared = true;
// They can have been left in another shape than the one shown.
followShape(shape);
showPicture();
render();
rebase();
