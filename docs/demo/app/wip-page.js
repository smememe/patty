import { checkedImageSize, IMAGE_UNREADABLE } from './js/image-limits.js?v=bdb72029';
import { pastedPicture, workSize } from './js/wip-limits.js?v=bdb72029';
import {
  INK_CELLS, WIP_FONTS, carrySpot, WIP_TEXT_SIZE, hitsInk, inkMap, clampSpot, drawWipParts, hitsSpot, isSnapped, keepStart, snapAngle, snapPlace, snapReach, spotBounds, turnSpot, usableParts, wipDay, wipFont, wipStampBox, wipTextBox, withToday,
} from './js/wip-parts.js?v=bdb72029';
import { encodePsd } from './js/psd.js?v=bdb72029';
import { wipLayers } from './js/wip-layers.js?v=bdb72029';
import { LARGE_IN_LIST, SMALL_IN_LIST, WIP_STAMPS, WIP_TASTES, inLayers, retoned, stampFiles, stampSrc, stampTone, tonedTaste, usableTones } from './js/wip-tastes.js?v=bdb72029';
import { drawWithNoise } from './js/wip-noise.js?v=bdb72029';
import { createHistory } from './js/wip-history.js?v=bdb72029';
import { isCopyKey, isCutKey, typesText, undoKey } from './js/undo.js?v=bdb72029';
import { blockBrowserKeys } from './js/browser-keys.js?v=bdb72029';
import {
  WIP_BORDER, WIP_SHAPES, clampWipView, drawWip, isSquareAngle, snapPictureAngle, wipPicturePixels, wipPictureSize, zoomWipView,
} from './js/wip.js?v=bdb72029';
import { tr } from './js/i18n.js?v=bdb72029';

const $ = id => document.getElementById(id);
// デモ: 開いている間だけ覚える。閉じれば消える。
const localStorage = (() => {
  const kept = new Map();
  return { getItem: k => kept.get(k) ?? null, setItem: (k, v) => { kept.set(k, String(v)); }, removeItem: k => { kept.delete(k); } };
})();
const tauri = undefined;
document.documentElement.classList.add('wip-native'); // アプリと同じく、1つのウィンドウとして浮かせる
if (tauri) {
  document.documentElement.classList.add('wip-native');
  document.title = tr('WIP画像');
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
/** The tastes whose frame was taken away. It goes and comes like a stamp, but does not move. */
const frameless = new Set();
const FRAMELESS = 'wip-frameless';
const isFramed = () => !frameless.has(taste.id);
/** What the frame covers everywhere. Without a frame the picture goes to the edge. */
const border = () => isFramed() ? taste.border : 0;
const placed = () => ({ width: image.width, height: image.height, loose: outline !== null, border: border() });

const stage = $('stage');
const canvas = $('canvas');
/** Under the frame, where the picture does not reach. */
const color = '#FFFFFF';
let image = null;
/** The file it was read from, copied so it is still there when that one is moved or changed. */
let source = null;
let shape = WIP_SHAPES[0];
let name = 'wip';
const CENTER = { zoom: 1, x: 0, y: 0, angle: 0 };
/** The id the picture has when it is chosen like a part. */
const PICTURE = '#picture';
/** And the frame. */
const FRAME = '#frame';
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
/** What was chosen by hand for the next text while none was selected; without it a text starts as the taste has it. */
let nextFont = null;
let nextColor = null;
/** Taken away by hand: the next pictures come without it too, until it is added again. */
let accountHidden = false;
let parts = [];
/** Whether the parts still lie as the taste put them. */
let arranged = true;
let selectedId = null;
let editing = false;
/** What is on its way from its button to the picture: { pointer, from, make, look, add, ghost }. It has no ghost until it has moved a little. */
let carried = null;
/** The click that ends a drag does not add another one. */
let wasCarried = false;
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
  showToast(message, false);
}
/** In the middle of the picture, where the eyes are, and gone sooner since it covers it. */
function toastOnPicture(message) {
  showToast(message, true);
}
function showToast(message, onPicture) {
  const box = $('toast');
  const { left, top, width, height } = $('stage').getBoundingClientRect();
  box.classList.toggle('on-picture', onPicture);
  // So far only what went well is said there.
  box.classList.toggle('is-done', onPicture);
  box.style.left = onPicture ? `${left + width / 2}px` : '';
  box.style.top = onPicture ? `${top + height / 2}px` : '';
  box.querySelector('span').textContent = message;
  $('toast').hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { $('toast').hidden = true; }, onPicture ? 2000 : 5000);
}

/** Shrinks pictures in a worker; null when there is none, and the browser scales instead. */
function makeShrinker() {
  let worker;
  try {
    worker = new Worker(new URL('./js/shrink-worker.js?v=bdb72029', import.meta.url), { type: 'module' });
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

/** Whether the image can be saved as it is to look. */
const frameReady = () => !isFramed() || framePicture() !== null;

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
    toast(tr('フレームを読み込めませんでした。もう一度選択してください'));
  } finally {
    framesAsked.delete(src);
    updateSaveButtons();
  }
}

/** What the taste adds to the picture. */
function look() {
  const loose = outline !== null;
  const frame = isFramed() ? framePicture() : null;
  if (!loose || !taste.line) return { color, loose, frame, border: border() };
  const line = taste.line;
  const imageWidth = image.width;
  const path = outline;
  return {
    color,
    loose,
    frame,
    border: border(),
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
  {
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
/** The window takes the shape of the picture, as large as the screen lets it. The narrowest has room for the rows of buttons. */
async function fitWindow() {
  const margin = 16, room = window.parent.demo.wipRoom();
  const rest = ['.wip-head', '.wip-band', '.wip-panel'].reduce((sum, part) => sum + document.querySelector(part).offsetHeight, 0) + 4 + margin + 12;
  const k = Math.min(shape.view, (room.w - margin * 2) / shape.w, (room.h - rest) / shape.h);
  const width = Math.max(506, Math.round(shape.w * k)) + margin * 2;
  try {
    window.parent.demo.sizeWip(width, Math.round(shape.h * k) + rest);
  } catch (e) {
    console.error('窓の大きさを変えられませんでした', e);
  }
}
function fitAndRender() {
  fitCanvas();
  render();
}
window.addEventListener('resize', fitAndRender);
new ResizeObserver(fitAndRender).observe($('viewport'));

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
  $('save').disabled = image === null || !prepared || loading || saving || !frameReady();
  $('copy').disabled = $('save').disabled;
  if ($('save').disabled) showSaveMenu(false);
}

/** Shows the sign to choose a picture while there is none. */
function showPicture() {
  const has = image !== null;
  $('empty').hidden = has;
  stage.classList.toggle('has-image', has);
  for (const id of ['add-text', 'add-stamp', 'reset']) $(id).disabled = !prepared;
  showFrameItem();
  updateSaveButtons();
  fitCanvas();
}

/** Counts up with each picture asked for, so a slow one cannot replace a later one. */
let asked = 0;

/** The picture taken away last, kept until another one is there so it can be put back. */
let removed = null;

/** `redone` when it is a step being done again: that makes no new one, which would drop the rest. */
function clearPicture({ redone = false } = {}) {
  asked++;
  loading = false;
  select(null);
  if (!redone) settle();
  // What was typed over the name was only for that picture.
  pictureName = null;
  if (prepared) parts = applyAccountName(accountName);
  clearTimeout(readyTimer);
  readyTimer = 0;
  pictureRequest = null;
  pendingPicture = null;
  ready = null;
  if (image) removed = { image, source, outline, name, unsaved: unsavedPicture, views: new Map(views) };
  image = null;
  source = null;
  unsavedPicture = false;
  outline = null;
  name = 'wip';
  views.clear();
  showPicture();
  setView(CENTER);
  if (!redone) settle();
}
/** The view is put back by the step it belongs to. */
function restorePicture() {
  if (!removed) return;
  ({ image, source, outline, name, unsaved: unsavedPicture } = removed);
  views.clear();
  for (const [id, v] of removed.views) views.set(id, v);
  removed = null;
  showPicture();
}

/** The picture in `file` as an img element, for the canvas fallback. */
async function loadPicture(file, url) {
  const picture = new Image();
  await new Promise((done, fail) => {
    picture.onload = done;
    picture.onerror = () => fail(new Error(tr`読めない画像: ${file.name}`));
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

const copyOf = async file => new File([await file.arrayBuffer()], file.name, { type: file.type });

/** `kept` when it is the picture from before the window was closed, which goes back to where it was. */
async function load(file, kept = null) {
  if (!file) return;
  if (restoring && !kept) {
    // Read at once, it would take the place of the one from before, also when it cannot be opened.
    chosenEarly++;
    await restoredOnce;
    chosenEarly--;
  }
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
    const nextSource = await copyOf(file);
    if (turn !== asked) return;
    const nextAccount = await readAccountName();
    if (turn !== asked) return;
    if (selectedId === ACCOUNT_PART) select(null);
    else letGo();
    settle();
    accountName = nextAccount;
    pictureName = kept?.pictureName ?? null;
    if (prepared) {
      // The window may have been open since yesterday.
      const day = wipDay(new Date());
      parts = parts.map(p => withToday(p, day));
      parts = applyAccountName(accountName);
      keepParts();
    }
    image?.close?.();
    removed?.image.close?.();
    removed = null;
    image = next;
    source = nextSource;
    unsavedPicture = true;
    savedLooks.clear();
    outline = line;
    name = file.name.replace(/\.[^.]+$/, '') || 'wip';
    showPicture();
    views.clear();
    for (const [id, v] of kept?.views ?? []) views.set(id, v);
    setView(views.get(shape.id) ?? CENTER);
    newPicture();
  } catch (e) {
    console.error(e);
    if (turn === asked) toast(e instanceof RangeError ? e.message : tr`画像を開けません: ${file.name}`);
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
  // Those that still lie as the taste put them (`laid`) have a place of their own in each shape; so has everything while a layout is made (tools/wip-arrange).
  if (next.id === from.id || !parts.length || arranged || trialParams.has('arrange')) return;
  parts = parts.map(p => p.laid ? p : ({ ...p, spots: { ...p.spots, [next.id]: carrySpot(from, next, p.spots[from.id], boxOf(p)) } }));
  keepParts();
}
/** So does the picture: the same angle and zoom, its middle at the same place relative to the frame. */
const carriedView = (from, to, v) => clampWipView(placed(), to, { ...v, x: v.x * to.w / from.w, y: v.y * to.h / from.h });

function setShape(next) {
  letGo();
  giveUpCarried();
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
  showFrameItem();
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
  b.title = s.label;
  b.setAttribute('aria-label', s.label);
  // The button shows the shape itself, 14px on its long side.
  const k = 14 / Math.max(s.w, s.h);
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
  giveUpCarried();
  settle();
  keepNow();
  leftAs.set(taste.id, asShown());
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
/** What the frame leaves of the picture has changed: it has to cover that in every shape. */
function refitPicture() {
  if (!image) return;
  for (const s of WIP_SHAPES) if (views.has(s.id)) views.set(s.id, clampWipView(placed(), s, views.get(s.id)));
  view = views.get(shape.id) ?? clampWipView(placed(), shape, view);
}
/** The frame in front of the stamps. There is only one, so it can be added only while it is gone. */
function showFrameItem() {
  const b = $('frame-item');
  b.firstElementChild.src = taste.frames[shape.id];
  b.disabled = !prepared || isFramed();
}
function setFramed(on) {
  if (on === isFramed()) return;
  if (on) frameless.delete(taste.id); else frameless.add(taste.id);
  try {
    localStorage.setItem(FRAMELESS, JSON.stringify([...frameless]));
  } catch (e) {
    console.error('フレームの有無を保存できませんでした', e);
  }
  refitPicture();
  showFrameItem();
  updateSaveButtons();
  render();
}
/** Changes the frame and the stamps to choose from. A color chosen for a text stays; the other texts get the color of the frame. */
function setTaste(next) {
  taste = tonedTaste(next, toneIds[next.id]);
  // The frame of another taste can leave more of the picture in sight; it has to reach the edge there too.
  refitPicture();
  showFrameItem();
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
  for (const b of $('stamp-list').children) b.hidden = !taste.stamps.some(s => s.id === b.dataset.stamp);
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
  // デモ: 案内の札を、選んだスタイルの色に合わせる。淡い色のときは文字を濃くする
  const pale = { brown: '#4A2A1C', lavender: '#4F58A8' }[taste.tone?.id];
  $('empty').style.setProperty('--real', pale ? taste.tone.color : taste.tone?.ink ?? '#FF6010');
  $('empty').style.setProperty('--real-text', pale ?? '#fff');
  showTextTools();
  for (const b of $('frames').querySelectorAll('[data-tone]')) {
    b.setAttribute('aria-checked', String(b.parentElement.dataset.tones === taste.id && b.dataset.tone === taste.tone.id));
  }
}
function toneButtons(owner) {
  const box = document.createElement('div');
  box.className = 'wip-tones';
  box.dataset.tones = owner.id;
  box.setAttribute('role', 'radiogroup');
  box.setAttribute('aria-label', tr`${owner.label}の配色`);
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
  for (const b of $('stamp-list').children) {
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
const SAVING_NOW_QUIT = tr('画像を書き出し中です。完了後にPattyを終了してください');
const SAVING_NOW = tr('画像を書き出し中です。完了後にウィンドウを閉じてください');
window.addEventListener('wip-before-quit', e => {
  if (saving) {
    e.preventDefault();
    toast(e.detail?.update ? SAVING_NOW : SAVING_NOW_QUIT);
    return;
  }
  stopEditing(true);
  if (!keepNow() && e.detail?.update) {
    e.preventDefault();
    toast(tr('WIPの編集を保存できませんでした'));
    return;
  }
  // Quitting does not ask: what was not written to a file is gone with the app.
  if (!e.detail?.update || !isUnsaved()) { finishLayouts(); return; }
  e.preventDefault();
  // An update goes on from its own window once this one is closed.
  if ($('confirm-modal').hidden) closeWip({ asks: true });
});

let closeSaveFailed = false;
/** Whether the picture shown has not been written to a file yet: then it is there again the next time the window is opened. */
let unsavedPicture = false;
/** How it was written to files since it was opened, each as `asShown` tells it. */
const savedLooks = new Set();
/** How each taste looked when another one was opened. */
const leftAs = new Map();
/** All that makes the picture look as it does, in the shape that is shown. */
const asShown = () => JSON.stringify([shape.id, taste.id, toneIds, isFramed(), view, parts.map(({ spots, ...part }) => [part, spots[shape.id]])],
  (_, n) => (typeof n === 'number' ? Math.round(n * 1e4) / 1e4 : n));
const isUnsaved = () => unsavedPicture || (image !== null && !savedLooks.has(asShown()));

const UNSAVED = tr('書き出していない画像');
const CLOSE = { title: UNSAVED, ok: tr('閉じる'), message: tr('書き出さないで閉じますか？') };
/** A paste meant for another app must not take the picture away: it cannot be undone. */
const REPLACE = { title: tr('画像の差し替え'), ok: tr('差し替える'), message: tr('貼り付けた画像に差し替えますか？') };
/** Asks before the picture is lost. */
function confirmLoss({ title, ok, message }) {
  giveUpCarried();
  $('confirm-title').textContent = title;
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

/** Sends to the app what it is to hold while the window is closed, or asks for it. */
async function keptRequest(path, body) {
  const response = await fetch(tauri.core.convertFileSrc(path, 'wip-save'), {
    method: 'POST', headers: { 'Content-Type': 'application/octet-stream' }, body,
  });
  if (!response.ok) throw new Error(await response.text() || String(response.status));
  return response;
}
/** True until the picture from before is there again. */
let restoring = false;
let endRestoring;
const restoredOnce = new Promise(done => { endRestoring = () => { restoring = false; done(); }; });
/** How many pictures were chosen before that. */
let chosenEarly = 0;
/** Whether a picture that was chosen is still on its way. The app still has the one from before. */
const pictureComing = () => restoring ? chosenEarly > 0 : loading;
let keepFailed = false;
/** Leaves the picture with the app until Patty quits, or nothing when it was written to a file. One line tells how it was shown, then comes its file. */
async function keepPicture() {
  // Closed before it was there again: the app still has it.
  if (!tauri || restoring) return;
  const state = { name: source?.name, type: source?.type, shape: shape.id, taste: taste.id, pictureName, views: [...views] };
  try {
    // Its bytes, not the Blob: WebKit brings a Blob to the app as an empty body.
    await keptRequest('keep', isUnsaved() ? await new Blob([`${JSON.stringify(state)}\n`, source]).arrayBuffer() : '');
  } catch (e) {
    console.error('WIP の画像を残せませんでした', e);
    // The next try closes the window without it.
    if (keepFailed) return;
    keepFailed = true;
    throw new Error(tr('WIP画像を残せませんでした'));
  }
}
/** A picture that was written to a file is done with, and so is what was laid out on it: each taste it was written in starts anew,
 * but for one that was changed since. */
function finishLayouts() {
  if (!image || isUnsaved()) return;
  arranged = true;
  try {
    for (const shown of savedLooks) {
      const [, id] = JSON.parse(shown);
      if (id === taste.id || savedLooks.has(leftAs.get(id))) localStorage.removeItem(ofTaste(TOUCHED, id));
    }
  } catch (e) {
    console.error('WIP の配置を戻せませんでした', e);
  }
}
/** What `keepPicture` left, or null. */
async function keptPicture() {
  if (!tauri) return null;
  try {
    const bytes = new Uint8Array(await (await keptRequest('kept')).arrayBuffer());
    if (!bytes.length) return null;
    const end = bytes.indexOf(10);
    const state = JSON.parse(new TextDecoder().decode(bytes.subarray(0, end)));
    return { ...state, file: new File([bytes.subarray(end + 1)], state.name, { type: state.type }) };
  } catch (e) {
    console.error('残していた WIP の画像を読めませんでした', e);
    return null;
  }
}

/** `asks` before an update, which goes on without the picture. */
async function closeWip({ asks = false } = {}) {
  const button = $('close');
  // Something is asked already.
  if (button.disabled || $('confirm-modal').hidden === false) return;
  if (saving) { toast(SAVING_NOW); return; }
  button.disabled = true;
  try {
    stopEditing(true);
    // Closed now, the picture would be lost.
    while (pictureComing()) await new Promise(done => { setTimeout(done, 20); });
    if (!keepNow() && !closeSaveFailed) {
      closeSaveFailed = true;
      throw new Error(tr('WIPの編集を保存できませんでした'));
    }
    if (asks && isUnsaved() && !await confirmLoss(CLOSE)) return;
    await keepPicture();
    finishLayouts();
    if (tauri) await tauri.core.invoke('close_wip');
    else window.parent.demo.wipClosed();
  } catch (e) {
    toast(String(e));
  } finally {
    button.disabled = false;
  }
}
$('close').addEventListener('click', () => closeWip());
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
/** Moved, resized or turned by hand, so in another shape it follows from here. */
const setSpot = (part, spot) => changePart(part.id, { laid: undefined, spots: { ...part.spots, [shape.id]: clampSpot(shape, spot) } });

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
  selectedId = id === PICTURE && !image ? null : id;
  showTextTools();
  if (chosenText()) showStamps(false);
  render();
}

/** How the next text starts. */
const nextLook = () => ({
  font: nextFont ?? layoutLook(accountLayout()).font ?? WIP_FONTS[0].name,
  ...(nextColor === null ? { color: textColor() } : { color: nextColor, ownColor: true }),
});
/** The color the band shows, for a text that comes out of it: that of the chosen text too, if it was chosen by hand. */
const shownColor = () => {
  const part = chosenText();
  if (!part) return {};
  return { light: part.light, ...(part.ownColor ? { color: part.color, ownColor: true } : { color: textColor(part), ownColor: undefined }) };
};
/** The chosen text, whose looks the band changes; without one it is about the next text. */
const chosenText = () => { const part = selected(); return part && !part.stamp ? part : null; };
function showTextTools() { showStyle(chosenText() ?? nextLook()); }

/** The stamps to choose from, in the place of the looks of a text. They stay until the button is pressed again or a text is chosen, so several can be added in a row. */
function showStamps(on) {
  $('stamps').hidden = !on;
  $('text-tools').hidden = on;
  $('add-stamp').classList.toggle('on', on);
  $('add-text').classList.toggle('on', !on);
  $('add-stamp').setAttribute('aria-expanded', String(on));
}

function showStyle(part) {
  // The color that goes with the frame, the one last chosen by hand, and the picker.
  const [preset, used, picker] = $('colors').children;
  preset.style.background = textColor(part);
  used.style.background = usedColor ?? '';
  used.disabled = usedColor === null;
  for (const b of $('fonts').children) {
    const on = b.dataset.font === part.font;
    b.classList.toggle('on', on);
    b.setAttribute('aria-checked', String(on));
  }
  const on = !part.ownColor ? preset : part.color === usedColor ? used : picker;
  for (const b of [preset, used, picker]) b.classList.toggle('on', b === on);
  picker.value = part.color;
}

function removePart(id) {
  if (id === FRAME) { setFramed(false); select(null); return; }
  if (id === PICTURE) { clearPicture(); return; }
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
  const frame = selectedId === FRAME;
  $('part').hidden = part === null && !picture && !frame;
  $('part').classList.toggle('is-frame', frame);
  $('part').classList.toggle('is-picture', picture);
  if (picture) { showPictureBox(); return; }
  if (frame) { showFrameBox(); return; }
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
  // And in sight, when its corner is not.
  Object.assign($('part-remove').style, removeSpot(w, h, spot, unit));
  $('part').classList.toggle('is-editing', editing);
  $('part').classList.toggle('is-snapped', isSnapped(spot.angle));
  if (editing) Object.assign($('part-text').style, { font: wipFont(part.font, spot.size * unit), lineHeight: '1.3', color: part.color, width: `${Math.max(40, w + 12)}px` });
}

/** Where the × goes on a box of `w` x `h`: outside its first corner, but not further out than the edge of the image. */
function removeSpot(w, h, spot, unit) {
  const [border, half, out] = [1.5, 10, 5.5];
  const a = spot.angle * Math.PI / 180;
  const [cos, sin] = [Math.cos(a), Math.sin(a)];
  const middle = { x: canvas.clientWidth / 2 + spot.x * unit, y: canvas.clientHeight / 2 + spot.y * unit };
  const corner = { x: -w / 2 - out, y: -h / 2 - out };
  const within = (v, max) => Math.min(max + 2, Math.max(-2, v));
  const x = within(middle.x + corner.x * cos - corner.y * sin, canvas.clientWidth) - middle.x;
  const y = within(middle.y + corner.x * sin + corner.y * cos, canvas.clientHeight) - middle.y;
  const place = (v, size) => `${v + size / 2 - border - half}px`;
  return { left: place(x * cos + y * sin, w), top: place(y * cos - x * sin, h) };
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
  Object.assign($('part-remove').style, { transform: '', left: '', top: '' });
  $('part').classList.remove('is-editing');
  $('part').classList.toggle('is-snapped', isSquareAngle(view.angle));
}

/** Around the whole image, with the × only: a frame stays where it is. */
function showFrameBox() {
  Object.assign($('part').style, { width: `${canvas.clientWidth}px`, height: `${canvas.clientHeight}px`, left: '0', top: '0', transform: '' });
  Object.assign($('part-remove').style, { transform: '', left: '', top: '' });
  $('part').classList.remove('is-editing', 'is-snapped');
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

const probe = Object.assign(document.createElement('canvas'), { width: 1, height: 1 }).getContext('2d', { willReadFrequently: true });
/** Whether the frame is painted under the point. */
function onFrame(point) {
  const picture = isFramed() ? framePicture() : null;
  if (!picture) return false;
  const x = Math.floor((point.x / shape.w + 0.5) * picture.width);
  const y = Math.floor((point.y / shape.h + 0.5) * picture.height);
  probe.clearRect(0, 0, 1, 1);
  probe.drawImage(picture, x, y, 1, 1, 0, 0, 1, 1);
  return probe.getImageData(0, 0, 1, 1).data[3] > 127;
}

const pointers = new Map();
/** Where the frame was pressed, until the pointer has moved a little: a drag from there moves the picture. */
let frameAt = null;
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
  frameAt = null;
  movingPart = false;
  freeSpot = null;
  freePicture = null;
  turning = null;
  gesture = null;
  showLines();
  stage.classList.remove('is-moving');
}

/** What was there when the drag under way began. */
let dragFrom = null;
const keepDragFrom = () => { dragFrom = { parts, arranged, view }; };
/** Puts back what is being dragged, and ends the drag. False when nothing is. */
function takeBack() {
  if (!dragFrom || !(pointers.size || turning)) return false;
  const was = dragFrom;
  letGo();
  if (parts !== was.parts) {
    parts = was.parts;
    if (was.arranged) untouch();
    keepParts();
  }
  if (image) setView(was.view); else render();
  return true;
}

canvas.addEventListener('pointerdown', e => {
  if (e.button !== 0 || pointers.size >= 2) return;
  if (!pointers.size) {
    const hit = partAt(at(e));
    const had = selectedId !== null;
    // Where there is no part, the picture is taken.
    const frame = !hit && onFrame(at(e));
    const id = hit?.id ?? (frame ? FRAME : image ? PICTURE : null);
    if (selectedId !== id || editing) select(id);
    movingPart = hit !== null;
    frameAt = frame ? { x: e.clientX, y: e.clientY } : null;
    if (!hit && !image) { if (!had && !frame) $('file').click(); return; }
  }
  canvas.setPointerCapture(e.pointerId);
  if (!pointers.size) keepDragFrom();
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
  if (!from) {
    const part = partAt(to) !== null;
    stage.classList.toggle('on-part', part);
    stage.classList.toggle('on-frame', !part && onFrame(to));
    return;
  }
  if (frameAt) {
    if (Math.hypot(e.clientX - frameAt.x, e.clientY - frameAt.y) < CARRY_FROM) return;
    frameAt = null;
    selectedId = PICTURE;
  }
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
      const place = snapPlace(shape, border() ?? WIP_BORDER, bounds, others, snapReach(bounds) * cssPixel());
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
  frameAt = null;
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
  keepDragFrom();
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
  if (carried && e.key === 'Escape') { giveUpCarried(); return; }
  if (e.key === 'Escape' && takeBack()) return;
  if (e.key === 'Escape' && !$('stamps').hidden) {
    const inside = $('stamps').contains(document.activeElement);
    showStamps(false);
    if (inside) $('add-stamp').focus();
    return;
  }
  if (selectedId === null || editing) return;
  if (e.key === 'Escape') { select(null); return; }
  // It takes the chosen part (not the picture) away as Delete does, also right after a button was used: no button has this key.
  if (isCutKey(e, isMacos)) {
    if (selectedId === PICTURE || typesText(e.target) || !$('confirm-modal').hidden) return;
    e.preventDefault();
    removePart(selectedId);
    return;
  }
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
  frame: { framed: isFramed() },
  picture: { there: image !== null },
  view: image && { view, shape: shape.id },
});
const isBusy = () => !prepared || editing || pointers.size > 0 || turning !== null || gesture !== null;
/** Makes a step of what was changed, unless it is still going on. */
function settle() { if (!isBusy()) histories.get(taste.id).settle(undoState()); }
/** What has just changed is not a step. */
function rebase() { if (prepared) histories.get(taste.id).rebase(undoState()); }
/** The steps that moved the picture before, or changed the name for it, belong to another one. */
function newPicture() {
  for (const h of histories.values()) for (const group of ['picture', 'view', 'name']) h.forget(group);
  rebase();
}
const shapeOf = id => WIP_SHAPES.find(s => s.id === id);

function runUndo(way) {
  if (!prepared || editing || !$('confirm-modal').hidden) return;
  letGo();
  giveUpCarried();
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
  if (to.frame) setFramed(to.frame.framed);
  if (to.picture && to.picture.there !== (image !== null)) { if (to.picture.there) restorePicture(); else clearPicture({ redone: true }); }
  if (to.view && image) setView(carriedView(shapeOf(to.view.shape), shape, to.view.view));
  if (selectedId === PICTURE ? !image : selectedId !== null && !selected()) select(null);
  showTextTools();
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

canvas.addEventListener('contextmenu', e => e.preventDefault());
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

// WebKit pastes outside of a text field only when this is taken.
window.addEventListener('beforepaste', e => { if (!typesText(e.target)) e.preventDefault(); });
window.addEventListener('paste', async e => {
  if (typesText(e.target)) return;
  e.preventDefault();
  if (!$('confirm-modal').hidden) return;
  // Read now: the files are gone once the event is over.
  const file = pastedPicture(e.clipboardData?.files);
  if (!file) { toast(tr('クリップボードに画像がありません')); return; }
  if (image && !await confirmLoss(REPLACE)) return;
  load(file);
});
window.addEventListener('keydown', e => {
  if (!isCopyKey(e, isMacos) || typesText(e.target)) return;
  e.preventDefault();
  if (!e.repeat && $('confirm-modal').hidden) SAVE_FORMATS.copy();
});

const PSD = 'image/vnd.adobe.photoshop';
/** The image that was drawn on `flat`, with its layers. */
function layeredFile(flat, picture, size, shownView, shownLook, shownShape, shownParts, shownStamps) {
  const { width, height } = flat;
  const stampIds = shownParts.filter(p => p.stamp).map(p => p.id);
  const layerName = p => p.stamp ? tr`スタンプ${String(stampIds.indexOf(p.id) + 1).padStart(2, '0')}`
    : p.id === ACCOUNT_PART ? tr('アカウント名') : p.day ? tr('日付') : [...p.text.replace(/\s+/g, ' ')].slice(0, 30).join('');
  const makeCanvas = (w, h) => Object.assign(document.createElement('canvas'), { width: w, height: h });
  const layers = wipLayers(makeCanvas, width, height, picture, size, shownView, shownLook,
    shownParts.map(p => ({ ...p, name: layerName(p) })), shownShape.id, shownStamps);
  return encodePsd({ width, height, flat: flat.getContext('2d').getImageData(0, 0, width, height).data, layers });
}

/** Writes the image to a file, or with `copy` puts it on the clipboard. */
async function save(type, [width, height], ext, { copy = false } = {}) {
  if (saving || loading || !image || !prepared || !frameReady()) return;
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
    const shown = asShown();
    const picture = await shrunk(from, size) ?? from;
    if (image !== from) { toast(tr('書き出し中に画像が変更されました')); return; }
    const layered = drawWithNoise(() => {
      drawWip(out.getContext('2d'), width, height, picture, size, shownView, shownLook);
      drawWipParts(out.getContext('2d'), width, height, shownParts, shownShape.id, shownStamps);
      return type === PSD ? layeredFile(out, picture, size, shownView, shownLook, shownShape, shownParts, shownStamps) : null;
    }, { once: true });
    const blob = layered ?? await new Promise(resolve => out.toBlob(resolve, type, 0.92));
    out.width = 0;
    if (blob?.type !== type) throw new Error(tr('指定の形式で画像を圧縮できませんでした'));
    if (tauri) {
      // Use the WebView's binary request body without Tauri invoke's JSON fallback.
      const url = new URL(tauri.core.convertFileSrc(copy ? 'copy' : 'save', 'wip-save'));
      url.searchParams.set('name', fileName);
      let response;
      try {
        response = await fetch(url, {
          method: 'POST',
          headers: { 'Content-Type': blob.type },
          body: await blob.arrayBuffer(),
        });
      } catch (e) {
        throw new Error(tr`画像データを送信できませんでした: ${e}`);
      }
      if (!response.ok) throw new Error(await response.text() || tr`${copy ? tr('コピー') : tr('保存')}できませんでした (${response.status})`);
      // 202: the dialog was closed without saving.
      if (response.status !== 202) {
        if (image === from) {
          unsavedPicture = false;
          savedLooks.add(shown);
        } else if (removed?.image === from) {
          // Taken away meanwhile: it is still saved when it is put back.
          removed.unsaved = false;
          savedLooks.add(shown);
        }
      }
      if (copy) toastOnPicture(tr('クリップボードに保存しました'));
      return;
    }
    if (copy) {
      await navigator.clipboard.write([new ClipboardItem({ [type]: blob })]);
      toastOnPicture(tr('クリップボードに保存しました'));
      return;
    }
    // デモ: iPad の Safari は、重ねたページ (iframe) からのダウンロードを無視する。OS の共有画面で保存してもらう
    if (/iPad|Macintosh/.test(navigator.userAgent) && navigator.maxTouchPoints > 1) {
      const files = [new File([blob], fileName, { type: blob.type })];
      if (navigator.canShare?.({ files })) {
        try { await navigator.share({ files }); return; } catch (e) {
          if (e.name === 'AbortError') return; // 保存せずに閉じた
          console.warn('共有画面を開けないので、ダウンロードにする', e);
        }
      }
    }
    const a = window.parent.document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = fileName;
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 10000);
  } catch (e) {
    const failed = copy ? tr('クリップボードに保存できませんでした') : tr('画像を書き出せませんでした');
    console.error(failed, e);
    toast(tauri ? `${failed}: ${e?.message ?? e}` : failed);
  } finally {
    saving = false;
    updateSaveButtons();
  }
}

const SAVE_FORMATS = {
  // The size of the JPEG: it is for posting, and a larger one is a burden on the clipboard.
  copy: () => save('image/png', shape.jpeg, 'png', { copy: true }),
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
  menu.style.minWidth = `${Math.max(at.width, 96)}px`;
  menu.style.left = `${at.right - menu.offsetWidth}px`;
  menu.style.top = `${Math.max(8, at.top - 4 - menu.offsetHeight)}px`;
}
$('copy').addEventListener('click', async e => {
  await SAVE_FORMATS.copy();
  // From the keyboard, stay on the button; it was disabled meanwhile.
  if (e.detail === 0 && document.activeElement === document.body) $('copy').focus();
});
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
  ? { ...stampPart(p.stamp, layoutPlace(p)), laid: true }
  : newPart(p.what === 'day' ? today : p.text, layoutPlace(p), { ...layoutLook(p), ...(p.what === 'day' && { day: today }), laid: true }));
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
    toast(tr`アカウント名を読み込めませんでした: ${e}`);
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
    toast(tr`アカウント名を保存できませんでした: ${e}`);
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
    : newPart(text, layoutPlace(accountLayout()), { ...layoutLook(accountLayout()), id: ACCOUNT_PART, sample, laid: true });
  accountStyle = { ...account, text: '', sample: undefined };
  return inLayers([account, ...otherParts]);
}

function storedParts() {
  try {
    // Trial only: ?reset starts again from the account name and the day.
    if (trialParams.has('reset')) {
      for (const { id } of WIP_TASTES) for (const key of [STORE, TOUCHED, SEEN_IN]) localStorage.removeItem(ofTaste(key, id));
      localStorage.removeItem(ACCOUNT_HIDDEN);
      localStorage.removeItem(FRAMELESS);
      frameless.clear();
      showFrameItem();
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

const firstText = (look = {}) => newPart('text', () => ({ x: 0, y: 0, size: WIP_TEXT_SIZE * 3, side: 0 }), { ...nextLook(), ...look });
function addText(part = clearOfButton(firstText())) {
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
/** Everything as the taste lays it out, with the picture where it came in. It can be taken back, so it does not ask. */
function resetParts() {
  pictureName = null;
  hideAccount(false);
  untouch();
  arrange();
  setFramed(true);
  if (image) setView(clampWipView(placed(), shape, CENTER));
  partsShape = shape;
  settle();
}
/** A menu below its button, with the left edges in line. `choose` gets the item. Returns what shows or hides it. */
function dropMenu(button, menu, width, choose) {
  const items = () => [...menu.querySelectorAll('button:not(:disabled)')];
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
/** Makes a text come out of `button` when it is dragged to the picture; `look` is what that has of its own. */
function carriesText(button, look = () => ({})) {
  carriedFrom(button, {
    make: () => firstText(look()),
    look: (part, size) => {
      const ghost = document.createElement('span');
      ghost.textContent = part.text;
      Object.assign(ghost.style, { font: wipFont(part.font, size), lineHeight: '1.3', color: part.color, textAlign: 'center', whiteSpace: 'nowrap' });
      return ghost;
    },
    add: addText,
  });
}
carriesText($('add-text'));
// The name is offered only while it is taken away; otherwise the button adds a text at once.
$('add-text').addEventListener('click', e => {
  if (!accountHidden) { addText(); return; }
  showAddMenu($('add-menu').hidden, e.detail === 0);
});
$('reset').addEventListener('click', resetParts);
$('add-stamp').addEventListener('click', e => {
  const on = $('stamps').hidden;
  showStamps(on);
  // From the keyboard, go on to the list.
  if (on && e.detail === 0) $('stamps').querySelector('button:not([hidden], :disabled)')?.focus();
});

function addStamp(part) {
  parts = inLayers([...parts, part]);
  touch();
  keepParts();
  select(part.id);
}
/** Moved aside while another part lies at the very same place, so stamps added in a row do not hide each other. */
function besideOthers(part) {
  const step = 0.04;
  const taken = ({ x, y }) => parts.some(p => Math.hypot(p.spots[shape.id].x - x, p.spots[shape.id].y - y) < step / 2);
  let moved = part;
  for (let i = 0; i < 10 && taken(moved.spots[shape.id]); i++) {
    // Without a picture they stay above its button.
    moved = { ...moved, spots: Object.fromEntries(WIP_SHAPES.map(s => {
      const spot = moved.spots[s.id];
      return [s.id, clampSpot(s, { ...spot, x: spot.x + step, y: spot.y + (image ? step : 0) })];
    })) };
  }
  return moved;
}

const CARRY_FROM = 5;
function dropCarried() {
  carried?.ghost?.remove();
  carried = null;
}
/** Its button is still held, and letting it go is a click that must not add anything. */
function giveUpCarried() {
  if (!carried) return;
  dropCarried();
  wasCarried = true;
}
const isWithin = (box, e) => e.clientX >= box.left && e.clientX <= box.right && e.clientY >= box.top && e.clientY <= box.bottom;
/** The part as large as it will be on the picture, under the pointer. */
function carry(e) {
  if (!carried.ghost) {
    if (Math.hypot(e.clientX - carried.from.x, e.clientY - carried.from.y) < CARRY_FROM) return;
    wasCarried = true;
    const part = carried.make();
    const box = boxOf(part);
    const long = part.spots[shape.id].size / cssPixel();
    const ghost = carried.look(part, long);
    ghost.classList.add('wip-ghost');
    ghost.style.width = `${box.w * long}px`;
    ghost.style.height = `${box.h * long}px`;
    document.body.append(ghost);
    carried.ghost = ghost;
  }
  carried.ghost.style.left = `${e.clientX}px`;
  carried.ghost.style.top = `${e.clientY}px`;
}
/** Lets it go: on the picture it is added there, elsewhere nothing happens. */
function placeCarried(e) {
  const { make, add, ghost } = carried;
  dropCarried();
  if (!ghost || !isWithin(canvas.getBoundingClientRect(), e)) return;
  const part = make();
  const spot = clampSpot(shape, { ...part.spots[shape.id], ...at(e) });
  // In the other shapes it goes to the same place, as when it is moved there by hand.
  add({ ...part, spots: Object.fromEntries(WIP_SHAPES.map(s => [s.id, s.id === shape.id ? spot : carrySpot(shape, s, spot, boxOf(part))])) });
}
/** Lets `button` be dragged to the picture. `make` gives the new part, `look` its ghost, and `add` puts it on the picture. */
function carriedFrom(button, { make, look, add }) {
  const mine = e => carried?.pointer === e.pointerId;
  button.addEventListener('pointerdown', e => {
    if (e.button !== 0 || carried || !prepared) return;
    wasCarried = false;
    carried = { pointer: e.pointerId, from: { x: e.clientX, y: e.clientY }, make, look, add, ghost: null };
    button.setPointerCapture(e.pointerId);
  });
  button.addEventListener('pointermove', e => { if (mine(e)) carry(e); });
  button.addEventListener('pointerup', e => { if (mine(e)) placeCarried(e); });
  for (const type of ['pointercancel', 'lostpointercapture']) button.addEventListener(type, e => { if (mine(e)) dropCarried(); });
  button.addEventListener('click', e => {
    if (!wasCarried || e.detail === 0) return;
    wasCarried = false;
    e.stopImmediatePropagation();
  }, true);
}

// Puts the frame back.
$('frame-item').addEventListener('click', () => { setFramed(true); select(FRAME); });
$('stamp-list').append(...WIP_STAMPS.map(s => {
  const b = document.createElement('button');
  b.type = 'button';
  b.dataset.stamp = s.id;
  b.classList.toggle('small', SMALL_IN_LIST.has(s.id));
  b.classList.toggle('large', LARGE_IN_LIST.has(s.id));
  b.disabled = true;
  b.title = s.label;
  b.setAttribute('aria-label', s.label);
  const picture = document.createElement('img');
  picture.src = s.src;
  picture.alt = '';
  picture.draggable = false;
  b.append(picture);
  const make = () => stampPart(s.id, () => ({ x: 0, y: 0, size: s.size ?? STAMP_SIZE }));
  carriedFrom(b, {
    make,
    look: () => {
      const ghost = document.createElement('img');
      ghost.src = stampSrc(s, toneIds[s.taste]);
      ghost.alt = '';
      return ghost;
    },
    add: part => { b.blur(); addStamp(part); },
  });
  b.addEventListener('click', e => {
    // With the button in hand, Delete would not reach the stamp that was just added.
    if (e.detail > 0) b.blur();
    addStamp(besideOthers(clearOfButton(make())));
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
  carriesText(b, () => ({ font: f.name, ...shownColor() }));
  b.addEventListener('click', () => {
    const part = chosenText();
    if (part) restyle(part, { font: f.name }); else nextFont = f.name;
    showTextTools();
  });
  return b;
}));
/** `own`: chosen by hand, so it stays whatever the frame is. */
function pickColor(color, own) {
  const part = chosenText();
  if (part) changePart(part.id, { color, ownColor: own || undefined }); else nextColor = own ? color : null;
  showTextTools();
}
$('colors').append((() => {
  const b = document.createElement('button');
  b.type = 'button';
  b.setAttribute('aria-label', tr('配色の色'));
  b.addEventListener('click', () => pickColor(textColor(chosenText()), false));
  return b;
})(), (() => {
  const b = document.createElement('button');
  b.type = 'button';
  b.setAttribute('aria-label', tr('最近使った色'));
  b.addEventListener('click', () => pickColor(usedColor, true));
  return b;
})(), (() => {
  const input = document.createElement('input');
  input.type = 'color';
  input.setAttribute('aria-label', tr('ほかの色'));
  input.addEventListener('input', () => {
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
  const ids = JSON.parse(localStorage.getItem(FRAMELESS));
  if (Array.isArray(ids)) for (const { id } of WIP_TASTES) if (ids.includes(id)) frameless.add(id);
} catch (e) {
  console.error('フレームの有無を読めませんでした', e);
}
try {
  const color = localStorage.getItem(USED_COLOR);
  if (/^#[0-9A-F]{6}$/.test(color)) usedColor = color;
} catch (e) {
  console.error('WIP の文字の色を読めませんでした', e);
}
showTextTools();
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
restoring = true;
const kept = await keptPicture();
if (kept) {
  taste = WIP_TASTES.find(t => t.id === kept.taste) ?? taste;
  shape = shapeOf(kept.shape) ?? shape;
}
setTaste(taste);
readParts();
setShape(shape);
// The sign to choose a picture is not shown while one is on its way.
if (kept) $('empty').hidden = true;
const restored = load(kept?.file, kept);
restored.then(endRestoring);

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
  for (const b of $('stamp-list').children) if (b.dataset.stamp === id) b.disabled = false;
}
// The canvas does not wait for fonts by itself, and the widths are measured with them. A font that is not there gives an empty list.
async function loadFont({ name: family }) {
  const faces = await document.fonts.load(wipFont(family, 20));
  if (!faces.length) throw new Error(tr`書体がありません: ${family}`);
}
const [stampResults, fontResults] = await Promise.all([
  Promise.allSettled(WIP_STAMPS.map(loadStamp)),
  Promise.allSettled(WIP_FONTS.map(loadFont)),
]);
toneStamps();
for (const [results, what] of [[stampResults, tr('スタンプ')], [fontResults, tr('書体')]]) {
  const failed = results.filter(r => r.status === 'rejected');
  if (!failed.length) continue;
  for (const r of failed) console.error(r.reason);
  toast(tr`${what}を読み込めませんでした`);
}
await restored;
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

// デモ: 枠の絵と書体がそろい、描き終わってから見せる
while (framesAsked.size) await new Promise(r => { setTimeout(r, 50); });
await document.fonts.ready;
requestAnimationFrame(() => setTimeout(() => window.parent.demo.wipReady(), 0));
