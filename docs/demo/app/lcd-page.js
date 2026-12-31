// The window that sets what the FM-1 screen shows, and its brightness.
// The device and this preview share the Rust renderer.
import { date, draw, SIZE } from './js/lcd-draw.js?v=bdb72029';
import { addPicture, asChosen, choose, covered, FIRST, focusAfterSync, isOff as off, PICTURES, readSettings, removePicture, screen, stripOptions } from './js/lcd-state.js?v=bdb72029';
import { loadLcdFonts, readImage } from './js/lcd-run.js?v=bdb72029';
import { ACCENT } from './js/accent.js?v=bdb72029';
import { isImeKey } from './js/keys.js?v=bdb72029';
import { blockBrowserKeys } from './js/browser-keys.js?v=bdb72029';
import { checkedImageSize, IMAGE_MAX_BYTES, IMAGE_TOO_LARGE, IMAGE_UNREADABLE } from './js/image-limits.js?v=bdb72029';
import { createUndo, losesPicture, typesText, undoKey } from './js/undo.js?v=bdb72029';
import { tr } from './js/i18n.js?v=bdb72029';

// [value, name, icon]
const TILES = {
  main: [['clock', tr('時計'), 'clock'], ['calendar', tr('カレンダー'), 'calendar-days'], ['picture', tr('画像'), 'image'], ['jacket', tr('ジャケット'), 'music']],
};
// The strips have little room: what they show is chosen by its name, from a list.
const SONG = [['song', tr('曲名'), 'music']];
const STRIPS = {
  top: [['profile', tr('アプリケーション名'), 'app-window'], ['date', tr('日時'), 'clock'], ...SONG],
  foot: [['clock', tr('日時'), 'clock'], ...SONG],
};
const $ = s => document.querySelector(s);
const tauri = undefined;
if (tauri) document.documentElement.classList.add('lcd-native');
const ctx = $('#canvas').getContext('2d');
const el = (tag, props) => Object.assign(document.createElement(tag), props);

// Heard before what is shown is asked for: a song that changes while the window opens is not missed.
let early = null, live = null;
await tauri?.event.listen('lcd-live', e => { if (live) live(e.payload); else early = e.payload; });
// The MASTER knob switched the screen while this is open: what is saved from here must not take it back.
let switched = false, onSwitched = null;
await tauri?.event.listen('lcd-switched', () => { if (onSwitched) onSwitched(); else switched = true; });
const view = await tauri?.core.invoke('lcd_view');
const fresh = !view?.settings;
const state = { ...readSettings(view?.settings), ...(fresh ? { ...FIRST, foot: 'song' } : {}) }; // デモ: 上はアプリケーション、下は曲名
/** What is chosen for the strips but gives way to the middle for now. */
let kept = covered(view?.settings);
/** Goes on with `next`: what gave way comes back when it can. */
function settle(next) {
  const all = { ...next, ...kept };
  kept = covered(all);
  Object.assign(state, readSettings(all));
}
let profile = { name: 'CLIP STUDIO PAINT', image: null }, picture = null, song = { name: 'Burger Blues' }, cover = null;

/** デモ: 今の液晶の絵。明るさの分だけ暗くする。 */
function shownNow() {
  const c = document.createElement('canvas'), from = $('#canvas');
  c.width = from.width; c.height = from.height;
  const g = c.getContext('2d');
  draw(g, screen(state, Date.now(), { profile, image: picture, cover, song: song?.name })); // 設定の絵と違い、MASTER で隠したバーは出さない
  g.fillStyle = `rgba(0, 0, 0, ${isOff() ? 1 : [0, .35, .62][state.light] ?? 0})`;
  g.fillRect(0, 0, c.width, c.height);
  return c.toDataURL();
}
/** デモ: MASTER ノブで変えた分 (src-tauri/src/master.rs と同じ区切り)。 */
window.demoMaster = (what, step, turn) => {
  if (what === 'light') state.light = ['off', 2, 1, 0][step];
  if (what === 'main') settle({ ...state, main: ['clock', 'calendar', 'picture', 'jacket'][step] });
  if (what === 'strips') {
    const both = state.top && state.foot, at = both ? Math.min(2, Math.floor(turn / 43)) : Number(turn >= 64) * 2;
    Object.assign(state, { topHidden: at === 0, footHidden: at < 2 });
  }
  render();
  paint();
};

/** Its own undo: the main window's does not reach the pictures, and this one reaches nothing else. */
const undo = createUndo();
const isMacos = /Mac/i.test(navigator.platform);
blockBrowserKeys(() => isMacos);

let saving = 0;
/** What is chosen here and not saved yet, and how often that was: what MASTER sets meanwhile can be from before or after. */
let onTheWay = Promise.resolve(), saves = 0;
function saveWith(work) {
  saves += 1;
  onTheWay = Promise.allSettled([onTheWay, work]);
  return work;
}
/** Whether it was saved. The title says when it was not. */
async function save() {
  clearTimeout(saving);
  saving = 0;
  let saved = true;
  try {
    await saveWith(tauri?.core.invoke('set_lcd_settings', { settings: { ...state, ...kept } }));
  } catch (e) {
    saved = false;
    console.error('could not save the screen:', e);
  }
  $('#title').textContent = saved ? tr('ディスプレイ設定') : tr('保存できませんでした');
  return saved;
}
/** While something is dragged or typed. */
const saveSoon = () => { undo.clear(); saving ||= setTimeout(save, 150); };
const set = (key, value) => {
  undo.clear();
  wake();
  delete kept[key];
  settle(choose(state, key, value));
  render();
  save();
};
let waking = false; // the control in use lights the screen when it chooses something
/** Choosing anything lights the screen again. */
function wake() {
  if (waking) { state.light = state.lit; showAwake(); }
  waking = false;
}
/** Off is all black at the lowest brightness. What was chosen is kept, and comes back with any brightness. */
const isOff = () => off(state);
const mark = (b, on) => { b.classList.toggle('on', on); b.setAttribute('aria-checked', String(on)); };

const art = new Map();
const read = name => art.get(name) ?? art.set(name, fetch(`icons/${name}.svg`).then(r => r.text())).get(name);
/** Puts an icon at the head of a button, in place of the one it has. */
async function setIcon(button, name) {
  if (button.dataset.icon === name) return;
  button.dataset.icon = name;
  const source = (await read(name)).replace(/<!--.*?-->/g, '').trim();
  if (button.dataset.icon !== name) return; // another one was asked for meanwhile
  button.querySelector('svg')?.remove();
  button.insertAdjacentHTML('afterbegin', source);
  // Under the rest, so that their ends do not show on the outline.
  const svg = button.firstElementChild, parts = ACCENT[name].map(i => svg.children[i]);
  for (const part of parts) part.classList.add('accent');
  svg.prepend(...parts);
}
for (const [key, list] of Object.entries(TILES)) {
  for (const [value, name, file] of list) {
    const b = el('button', { type: 'button', className: 'lcd-tile', title: key === 'main' ? '' : name });
    b.append(el('span', { textContent: name }));
    b.setAttribute('aria-label', name);
    b.setAttribute('role', 'radio');
    b.addEventListener('click', () => set(key, value));
    $(`#${key}`).append(b);
    setIcon(b, file);
  }
}

/** A name with a few buttons of which one is on. */
function chips(name, key, list) {
  const row = el('div', { className: 'chips' });
  row.setAttribute('role', 'radiogroup');
  row.setAttribute('aria-label', name);
  list.forEach((item, i) => {
    const [value, label, file] = Array.isArray(item) ? item : [i, item];
    const b = el('button', { type: 'button', className: 'chip-filter', textContent: label });
    b.setAttribute('role', 'radio');
    mark(b, state[key] === value);
    if (file) setIcon(b, file);
    b.addEventListener('click', () => set(key, value));
    row.append(b);
  });
  return row;
}

/** One button in two halves: this or that. The brightness is the one with more, as its steps are a scale. */
const either = (name, key, names, values = [false, true]) =>
  Object.assign(chips(name, key, names.map((label, i) => [values[i], label])), { className: 'lcd-either' });

// The date and the time are written the same way wherever they show.
const hours = () => either(tr('時刻'), 'half', ['24H', '12H']);
const dates = () => either(tr('日付'), 'english', [date(new Date()), date(new Date(), true)]);
// The short form, for the strips above and below.
const both = () => [hours(), either(tr('曜日'), 'english', [tr('(日)'), 'SUN'])];
// `small` is for the strip below.
const OPTIONS = {
  clock: small => (small ? both() : [hours(), dates()]),
  calendar: () => [either(tr('週の始まり'), 'start', [tr('日曜始まり'), tr('月曜始まり')], [0, 1]), either(tr('曜日'), 'week', [tr('日月火'), 'SMT'])],
  picture() {
    const row = el('div', { className: 'lcd-pictures' });
    for (let i = 0; i < PICTURES; i += 1) {
      const url = state.images[i], slot = el('div', { className: 'lcd-picture' });
      const b = el('button', { type: 'button', className: url ? '' : 'is-free' });
      b.setAttribute('aria-label', url ? tr`画像${i + 1}` : tr('画像を選択'));
      b.addEventListener('click', url ? () => change({ image: i }) : () => $('#file').click());
      slot.append(b);
      if (url) {
        mark(b, i === state.image);
        b.append(el('img', { src: url, alt: '', draggable: false }));
        const gone = el('button', { type: 'button', className: 'lcd-picture-clear', title: tr('削除') });
        gone.setAttribute('aria-label', tr`画像${i + 1}を削除`);
        gone.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 5l14 14M19 5 5 19"/></svg>';
        gone.addEventListener('click', () => change(removePicture(state, i)));
        slot.append(gone);
      } else b.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 5v14M5 12h14"/></svg>';
      row.append(slot);
    }
    return [row];
  },
  jacket: () => [el('span', { className: 'lcd-song', textContent: song?.error ?? song?.name ?? tr('再生中の曲なし') })],
};

const row = children => { const r = el('div', { className: 'lcd-row' }); r.append(...children); return r; };

const sizes = () => either(tr('大きさ'), 'full', [tr('縮小'), tr('全面')]);

function mainOption() {
  const own = OPTIONS[state.main]?.(false) ?? [];
  if (state.main === 'picture') return [row([sizes()]), ...own];
  if (state.main === 'jacket') return [row([sizes(), ...own])];
  return [row(own)];
}

/** The list of what a strip can show, as the menus of the main window. `listed` is the strip it is open for. */
const menu = $('#menu');
let listed = null;
const opener = key => $(`#${key} .lcd-pick`);

function closeList({ focus = false } = {}) {
  if (!listed) return;
  const key = listed;
  listed = null;
  menu.hidden = true;
  opener(key).setAttribute('aria-expanded', 'false');
  if (focus) opener(key).focus();
}

const listEntries = key => [[null, tr('なし')], ...STRIPS[key]];

/** Keeps an open strip menu aligned with `state` without moving it or stealing focus unless the focused item becomes disabled. */
function syncList() {
  if (!listed) return;
  const items = [...menu.querySelectorAll('button')];
  const options = stripOptions(state, listed, listEntries(listed).map(([value]) => value));
  const focused = items.indexOf(document.activeElement);
  options.forEach(({ checked, disabled }, i) => {
    const b = items[i];
    if (!b) return;
    b.disabled = disabled;
    b.setAttribute('aria-checked', String(checked));
    b.querySelector('.check').textContent = checked ? '✓' : '';
  });
  const next = focusAfterSync(options, focused);
  if (next >= 0 && next !== focused) items[next]?.focus();
}

/** `keys`: opened with the keyboard. With the mouse no item is marked: the ring is for the keys alone. */
function openList(key, keys) {
  closeList();
  listed = key;
  menu.setAttribute('aria-label', key === 'top' ? tr('上') : tr('下'));
  menu.replaceChildren(...listEntries(key).map(([value, name, file]) => {
    const b = el('button', { type: 'button', className: 'menu-item' });
    b.setAttribute('role', 'menuitemradio');
    const icon = el('span', { className: 'lcd-menu-icon' });
    if (file) setIcon(icon, file);
    b.append(el('span', { className: 'check' }), icon, el('span', { className: 'txt', textContent: name }));
    b.addEventListener('click', e => {
      closeList();
      waking = isOff(); // choosing here lights the screen too
      set(key, value);
      // A click with the keyboard counts none.
      opener(key).classList.toggle('no-ring', e.detail > 0);
      opener(key).focus();
    });
    return b;
  }));
  syncList();
  menu.hidden = false;
  const r = opener(key).getBoundingClientRect(), gap = 4;
  menu.style.left = `${r.left}px`;
  menu.style.top = `${r.bottom + gap + menu.offsetHeight > innerHeight - gap ? r.top - gap - menu.offsetHeight : r.bottom + gap}px`;
  opener(key).setAttribute('aria-expanded', 'true');
  if (keys) firstItem().focus(); else menu.focus();
}
const firstItem = () => menu.querySelector('[aria-checked="true"]:not(:disabled)') ?? menu.querySelector('button:not(:disabled)');

menu.addEventListener('keydown', e => {
  if (isImeKey(e)) return;
  const items = [...menu.querySelectorAll('button:not(:disabled)')], at = items.indexOf(document.activeElement);
  const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: -1 }[e.key];
  if (to !== undefined) (at < 0 && e.key.startsWith('Arrow') ? firstItem() : items.at(to % items.length)).focus();
  else if (e.key === 'Escape' || e.key === 'Tab') closeList({ focus: true });
  else return;
  // Esc closes the list alone, not the window.
  e.preventDefault();
  e.stopPropagation();
});
document.addEventListener('pointerdown', e => {
  if (listed && !menu.contains(e.target) && !opener(listed).contains(e.target)) closeList();
}, true);
window.addEventListener('blur', () => closeList());

/** What the strip at `key` shows, and how. */
function strip(key) {
  const [, name = tr('なし'), file] = STRIPS[key].find(([value]) => value === state[key]) ?? [];
  const pick = el('button', { type: 'button', className: file ? 'lcd-pick' : 'lcd-pick is-none' });
  pick.append(el('span', { textContent: name }));
  pick.setAttribute('aria-label', `${key === 'top' ? tr('上') : tr('下')}: ${name}`);
  pick.setAttribute('aria-haspopup', 'menu');
  pick.setAttribute('aria-expanded', String(listed === key));
  pick.addEventListener('click', e => { if (listed === key) closeList(); else openList(key, e.detail === 0); });
  pick.addEventListener('keydown', e => {
    pick.classList.remove('no-ring');
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    e.preventDefault();
    openList(key, true);
  });
  if (file) setIcon(pick, file);
  const own = key === 'top' ? (state.top === 'date' ? both() : []) : OPTIONS[state.foot]?.(true) ?? [];
  return [pick, ...own];
}

/** The images the picture is drawn with, as PNGs no larger than the app takes. */
function png(image) {
  if (!image) return null;
  const scale = Math.min(1, 1024 / Math.max(image.naturalWidth || image.width, image.naturalHeight || image.height));
  const c = el('canvas', { width: Math.max(1, Math.round((image.naturalWidth || image.width) * scale)), height: Math.max(1, Math.round((image.naturalHeight || image.height) * scale)) });
  c.getContext('2d').drawImage(image, 0, 0, c.width, c.height);
  return c.toDataURL('image/png');
}

// In the app the picture is drawn by the app, as it is for the device (src-tauri/src/lcd/draw.rs).
const SLOTS = ['picture', 'icon', 'cover'];
let handed = [], drawn = '', drawing = false, again = false;
async function paintFromApp() {
  if (drawing) { again = true; return; }
  drawing = true;
  try {
    const images = [picture, profile?.image ?? null, cover];
    const changed = SLOTS.filter((_, i) => images[i] !== handed[i]);
    if (changed.length) {
      const urls = Object.fromEntries(SLOTS.map((slot, i) => [slot, changed.includes(slot) ? png(images[i]) : null]));
      await tauri.core.invoke('lcd_preview_images', { slots: changed, ...urls });
      handed = images;
    }
    const d = new Date();
    // The pictures that may be chosen are not needed to draw, only the one handed over.
    const { images: _, ...settings } = asChosen(state);
    const ask = {
      settings,
      now: [d.getFullYear(), d.getMonth() + 1, d.getDate(), d.getHours(), d.getMinutes()],
      profile: profile && { name: profile.name, dots: profile.dots ?? null, image: Boolean(profile.image) },
      song: song?.name ?? null,
    };
    const key = JSON.stringify(ask);
    if (key === drawn && !changed.length) return;
    const pixels = await tauri.core.invoke('lcd_preview', ask);
    // Something changed while it was drawn: the newer one is drawn next, and this one is not shown.
    if (again) return;
    ctx.putImageData(new ImageData(new Uint8ClampedArray(pixels), SIZE, SIZE), 0, 0);
    drawn = key;
  } catch (e) {
    console.error('could not draw the screen:', e);
  } finally {
    drawing = false;
    if (again) { again = false; paintFromApp(); }
  }
}

function paint() {
  if (tauri) { paintFromApp(); return; }
  draw(ctx, screen(asChosen(state), Date.now(), { profile, image: picture, cover, song: song?.name }));
  window.parent.demo.drawn(shownNow(), isOff());
}

const LIGHTS = [[0, '100%'], [1, '50%'], [2, '25%'], ['off', 'OFF']];
/** What tells that the screen is off, without making the controls again: one of them may be in use. */
function showAwake() {
  choices.classList.toggle('is-off', isOff());
  [...$('#light').children].forEach((b, i) => mark(b, LIGHTS[i]?.[0] === state.light));
}

function render() {
  if (!isOff()) state.lit = state.light;
  showAwake();
  for (const [key, list] of Object.entries(TILES)) {
    list.forEach(([value], i) => mark($(`#${key}`).children[i], state[key] === value));
  }
  $('#main-option').replaceChildren(...mainOption());
  for (const key of ['top', 'foot']) $(`#${key}`).replaceChildren(...strip(key));
  const faces = Object.assign(chips(tr('書体'), 'face', ['12', '12', '12']), { id: 'face', className: 'lcd-either', title: tr('書体') });
  // Each is shown as it is: the names are only for those who cannot see it.
  [tr('丸'), tr('ゴシック'), tr('ドット')].forEach((name, i) => faces.children[i].setAttribute('aria-label', name));
  $('#face').replaceWith(faces);
  $('#light').replaceWith(Object.assign(chips(tr('ディスプレイの明るさ'), 'light', LIGHTS), { id: 'light', className: 'lcd-either', title: tr('ディスプレイの明るさ') }));
  $('#main-box').hidden = !state.main;
  $('#empty').hidden = isOff() || state.main !== 'picture' || Boolean(picture);
  syncList();
  paint();
}

/** Other pictures, or another one of them. */
async function change(pictures) {
  const before = { images: [...state.images], image: state.image };
  const after = { images: [...(pictures.images ?? state.images)], image: pictures.image ?? state.image };
  // A picture that is gone (removed, or another took its place) can be taken back with ⌘Z / Ctrl+Z, once.
  if (losesPicture(before.images, after.images)) undo.record({ before, after });
  else undo.clear();
  await show(pictures);
}

async function runUndo(way) {
  const entry = way === 'undo' ? undo.takeUndo() : undo.takeRedo();
  if (!entry) return;
  const to = way === 'undo' ? entry.before : entry.after;
  // Not saved: the title says so, and nothing claims it went back.
  if (!await show({ images: [...to.images], image: to.image })) return;
  toast(way === 'undo' ? tr('元に戻しました') : tr('やり直しました'), { done: true });
}

const show = pictures => saveWith(showPictures(pictures));
async function showPictures(pictures) {
  wake();
  Object.assign(state, pictures);
  // At once: the buttons of the old list would change the wrong picture while the next one is read.
  render();
  const url = state.images[state.image];
  const next = await readImage(url);
  if (state.images[state.image] !== url) return true;
  picture = next;
  render();
  return save();
}

let toastTimer = 0;
/** `done`: what was asked for went well. */
function toast(message, { done = false } = {}) {
  $('#toast').textContent = message;
  $('#toast').classList.toggle('is-done', done);
  $('#toast').hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { $('#toast').hidden = true; }, 5000);
}

let pictureRequest = 0;
/** デモ: 本体の import_picture (lcd.rs) と同じく、真ん中を正方形に切って液晶の大きさにし、透明な所は黒にする。ブラウザの中だけで持つ。 */
async function squared(file) {
  if (!await checkedImageSize(file)) throw new Error(IMAGE_UNREADABLE);
  const url = URL.createObjectURL(file), image = new Image();
  try {
    image.src = url;
    try { await image.decode(); } catch { throw new Error(IMAGE_UNREADABLE); }
    const c = document.createElement('canvas'), g = c.getContext('2d');
    const side = Math.min(image.naturalWidth, image.naturalHeight);
    c.width = c.height = SIZE;
    g.fillStyle = '#000';
    g.fillRect(0, 0, SIZE, SIZE);
    g.imageSmoothingQuality = 'high';
    g.drawImage(image, (image.naturalWidth - side) / 2, (image.naturalHeight - side) / 2, side, side, 0, 0, SIZE, SIZE);
    return c.toDataURL();
  } finally { URL.revokeObjectURL(url); }
}
async function pick(file) {
  if (!file) return;
  const request = ++pictureRequest;
  if (file.size > IMAGE_MAX_BYTES) { toast(IMAGE_TOO_LARGE); return; }
  try {
    const pictureUrl = await squared(file);
    if (request !== pictureRequest) return;
    if (isOff()) state.light = state.lit;
    settle({ ...state, main: 'picture' });
    await change(addPicture(state, pictureUrl));
  } catch (e) {
    console.error('could not import the picture:', e);
    if (request === pictureRequest) toast(typeof e === 'string' ? e : e.message || IMAGE_UNREADABLE);
  }
}

$('#main-clear').addEventListener('click', () => set('main', null));
// Before the control does its own work; what it does with it is in `wake`.
const choices = $('.lcd-choices');
for (const [type, control] of [['click', 'button'], ['input', 'input'], ['change', 'input']]) {
  choices.addEventListener(type, e => { waking = Boolean(e.target.closest(control)) && isOff(); }, true);
  choices.addEventListener(type, () => { waking = false; });
}
$('#empty').addEventListener('click', () => $('#file').click());
$('#file').addEventListener('change', e => { const f = e.target.files[0]; e.target.value = ''; pick(f); });
const stage = $('#stage');
// A near miss must not open the picture in place of this page.
for (const type of ['dragover', 'drop']) window.addEventListener(type, e => e.preventDefault());
stage.addEventListener('dragover', e => { e.preventDefault(); stage.classList.add('is-over'); });
stage.addEventListener('dragleave', () => stage.classList.remove('is-over'));
stage.addEventListener('drop', e => { e.preventDefault(); stage.classList.remove('is-over'); pick(e.dataTransfer.files[0]); });

let newest = null;
async function showLive(next) {
  newest = next;
  const image = profile?.url === next.profile?.image ? profile?.image : await readImage(next.profile?.image);
  const playing = next.profile?.song ?? null;
  const art = song?.art === playing?.art ? cover : await readImage(playing?.art);
  if (newest !== next) return; // a newer one came while the image was read
  profile = next.profile && { name: next.profile.name, url: next.profile.image, image, dots: next.profile.dots };
  cover = art;
  if (JSON.stringify(song) === JSON.stringify(playing)) { paint(); return; }
  song = playing;
  if (state.main === 'jacket') render(); else paint();
}
let warned = false;
/** Stays open once when it cannot be saved. */
async function close() {
  if (!await save() && !warned) { warned = true; return; }
  window.parent.demo.displayClosed();
}
$('#close').addEventListener('click', close);
document.addEventListener('keydown', e => {
  if (e.key === 'Escape' && !isImeKey(e)) { close(); return; }
  const way = undoKey(e, isMacos);
  if (way && !isImeKey(e) && !typesText(e.target)) {
    e.preventDefault();
    if (!e.repeat) runUndo(way);
  }
});

picture = await readImage(state.images[state.image]);
render();
if (fresh) save();
// Drawn again once the faces are read; the app has its own.
loadLcdFonts().then(paint).finally(() => window.parent.demo.lcdReady());
setInterval(paint, 5000);
if (!picture) { const sample = new Image(); sample.src = 'app-icon.png'; sample.decode().then(() => { picture ??= sample; paint(); }); } // デモ: 表示内容の「画像」の見本
// Drawn again when the minute turns, each time from the clock as it is now. The app also says when the minute
// turned and when the computer woke: the timers of a page can be late after sleep.
function atNextMinute() { setTimeout(() => { paint(); atNextMinute(); }, 60_000 - Date.now() % 60_000 + 50); }
atNextMinute();
await tauri?.event.listen('lcd-tick', () => paint());
const showSwitched = next => {
  const { light, lit, main, top, foot, topHidden, footHidden } = readSettings(next);
  kept = covered(next);
  Object.assign(state, { light, lit, main, top, foot, topHidden, footHidden });
  render();
};
/** Asked for again and not taken from the event: that one can be older than what was chosen here since. */
onSwitched = async () => {
  try {
    for (;;) {
      await onTheWay;
      const before = saves;
      const now = await tauri.core.invoke('lcd_view');
      if (saves !== before) continue; // chosen meanwhile
      if (now?.settings) showSwitched(now.settings);
      return;
    }
  } catch (e) {
    console.error('could not read what MASTER set:', e);
  }
};
if (switched) onSwitched();
live = showLive;
if (early ?? view) await showLive(early ?? view);
