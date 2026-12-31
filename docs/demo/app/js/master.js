// What the MASTER knob of the FM-1 sets: one thing of Patty itself, by how far it is turned.

import { darkenHex } from './device-themes.js?v=46188eed';
import { accented } from './accent.js?v=46188eed';
import { tr } from './i18n.js?v=46188eed';

/** Where the next of the four steps begins (0 to 127). The same as `STEPS` in src-tauri/src/master.rs. */
export const MASTER_STEPS = [22, 64, 108];
/** Which of the four steps the knob is at; null while its turn is not known. */
export const masterStep = turn => (Number.isInteger(turn) ? MASTER_STEPS.filter(from => turn >= from).length : null);

const picture = body => `<svg class="master-picture" viewBox="0 0 26 26" width="21" height="21" aria-hidden="true">${body}</svg>`;
const strip = y => `<rect class="master-frame" x="5.6" y="${y}" width="14.8" height="4" rx=".8"/>`;
/** A plain screen, in the colours of the app: those of the device change. `light`: 0 to 1. */
const screen = (light, top = false, foot = false) => picture('<rect class="master-frame" x="1" y="1" width="24" height="24" rx="5"/><rect class="master-dark" x="4" y="4" width="18" height="18" rx="2"/>'
  + `<rect class="master-light" x="4" y="4" width="18" height="18" rx="2" fill-opacity="${light}"/>${top ? strip(5.6) : ''}${foot ? strip(16.4) : ''}`);
/** A rounded rectangle as a path; one inside another is cut out of it with the even-odd rule. */
const box = (x, y, w, h, r) => `M${x + r} ${y}h${w - 2 * r}a${r} ${r} 0 0 1 ${r} ${r}v${h - 2 * r}a${r} ${r} 0 0 1 ${-r} ${r}h${2 * r - w}a${r} ${r} 0 0 1 ${-r} ${-r}v${2 * r - h}a${r} ${r} 0 0 1 ${r} ${-r}z`;
/** The device: its body, and its screen and its keys. In the mark of the section and in the pictures. */
const DEVICE = box(0, 0, 34, 26, 5.5), DEVICE_PARTS = box(10, 3.6, 9.6, 9.6, 2) + box(4, 16, 26, 6.4, 2.4);
/** How dark the side of the device is: without an outline, a light one would be lost on the pane. */
const SIDE = .6;
/** Where every device stands, whatever its size. */
const FOOT = 22;
/** The line that keeps the shape of a faint cheat sheet. */
const LINE = 1.3;
/** A cheat sheet in the colour of the device, `size` and `opacity` 0 to 1. `line`: one around it that does not get fainter. */
const sheet = (body, size, opacity = 1, line = false) => {
  const scale = 24 / 34 * size, deep = Math.max(1.5, 2 * size), x = 13 - 17 * scale, y = FOOT - deep - 26 * scale;
  const part = (name, down, fill, d) => `<path class="sheet-${name}" transform="translate(${x} ${y + down}) scale(${scale})" fill="${fill}" d="${d}"/>`;
  const around = `<rect class="sheet-line" x="${x + LINE / 2}" y="${y + LINE / 2}" width="${34 * scale - LINE}" height="${26 * scale + deep - LINE}" rx="${5.5 * scale - LINE / 2}" fill="none" stroke="${darkenHex(body, SIDE)}" stroke-width="${LINE}"/>`;
  return picture(`<g opacity="${opacity}">${part('side', deep, darkenHex(body, SIDE), DEVICE)}${part('body', 0, body, DEVICE)}${part('parts', 0, '#3A3533', DEVICE_PARTS)}</g>${line ? around : ''}`);
};

/** What the middle of the screen can show, with the icons of the window for the screen. The same order as `MIDDLE` in src-tauri/src/lcd.rs. */
export const MIDDLE = ['clock', 'calendar', 'picture', 'jacket'];
const MIDDLE_ICONS = { clock: 'clock', calendar: 'calendar-days', picture: 'image', jacket: 'music' };
const middlePictures = () => MIDDLE.map(id => `<svg class="master-icon" viewBox="0 0 24 24" width="23" height="23" aria-hidden="true">${accented(MIDDLE_ICONS[id])}</svg>`);

/** With both strips in use: none, the upper one, both. With one of them: without and with it. */
const stripPictures = ([top, foot]) => (top === foot ? [[false, false], [true, false], [true, true]] : [[false, false], [top, foot]])
  .map(shown => screen(1, ...shown));

/** The marks before the names of the sections, filled: the screen, and the device with its screen and its keys. */
const mark = (view, body) => `<svg viewBox="${view}" width="20" height="16" aria-hidden="true"><path fill="currentColor" fill-rule="evenodd" d="${body}"/></svg>`;
const MARK_SCREEN = mark('0 0 34 27.2', box(4, .6, 26, 26, 5.5) + box(10, 6.6, 14, 14, 2));
const MARK_SHEET = mark('0 -.6 34 27.2', DEVICE + DEVICE_PARTS);

/** By section: [id, name, the pictures for the colour of the body and the strips in use ([upper, lower])]. The ids are those of `MasterSwitch` in src-tauri/src/master.rs. */
export const MASTER_SECTIONS = [
  { name: tr('ディスプレイ'), mark: MARK_SCREEN, rows: [
    ['light', tr('明るさ'), () => [0, .35, .65, 1].map(light => screen(light))],
    ['main', tr('表示内容'), middlePictures],
    ['strips', tr('バー表示'), (_, strips) => stripPictures(strips)],
  ] },
  { name: tr('チートシート'), mark: MARK_SHEET, rows: [
    ['size', tr('大きさ'), body => [.58, .79, 1].map(size => sheet(body, size))],
    ['opacity', tr('不透明度'), body => [.2, .6, 1].map(opacity => sheet(body, 1, opacity, true))],
  ] },
];
export const MASTER_NONE = 'none';
/** Until something is chosen. The same as `MasterSwitch::FIRST` in src-tauri/src/master.rs. */
export const MASTER_FIRST = 'strips';
/** The two lines under the knob: the section and what is chosen in it; null while it is off. */
export const masterSets = (id = MASTER_FIRST) => {
  for (const { name, rows } of MASTER_SECTIONS) {
    const row = rows.find(([known]) => known === id);
    if (row) return [name, row[1]];
  }
  return null;
};

const el = (tag, className, text) => {
  const e = document.createElement(tag);
  e.className = className;
  if (text) e.textContent = text;
  return e;
};
const pictures = list => {
  const e = el('span', 'master-pictures');
  e.innerHTML = list.join('');
  return e;
};

/** The settings of the knob. `chosen`: an id, or undefined before anything was chosen. `body`: the colour of the device.
 *  `kept`: what was chosen before "none", which comes back when that is taken off. `strips`: which are in use, the upper and the lower one. */
export function masterEditor(chosen, onChange, body = '#FF6A2B', kept = null, strips = [true, true]) {
  const now = chosen ?? MASTER_FIRST, none = now === MASTER_NONE;
  const ids = MASTER_SECTIONS.flatMap(s => s.rows.map(([id]) => id));
  const back = ids.includes(kept) ? kept : null;
  const box = el('section', 'slot master-table');
  const list = el('div', `master-list${none ? ' is-off' : ''}`);
  list.setAttribute('role', 'radiogroup');
  list.setAttribute('aria-label', tr('MASTERで変える物'));
  // Faint under "none", but still there to be pressed.
  const row = (id, label, name, drawn) => {
    const b = el('button', `master-row${id === now ? ' on' : none && id === back ? ' kept' : ''}`);
    b.type = 'button';
    b.setAttribute('role', 'radio');
    b.setAttribute('aria-checked', String(id === now));
    b.setAttribute('aria-label', label);
    b.addEventListener('click', () => { if (id !== now) onChange(id); });
    b.append(el('span', 'master-name', name), pictures(drawn));
    return b;
  };
  for (const { name, mark, rows } of MASTER_SECTIONS) {
    const head = el('h3', 'master-section'), before = el('span', 'master-mark');
    before.innerHTML = mark;
    head.append(before, el('span', '', name));
    list.append(head);
    for (const [id, label, draw] of rows) list.append(row(id, `${name}: ${label}`, label, draw(body, strips)));
  }
  const off = el('label', `check master-none${none ? ' on' : ''}`), tick = el('input', '');
  tick.type = 'checkbox';
  tick.checked = none;
  tick.addEventListener('change', () => onChange(tick.checked ? MASTER_NONE : back ?? MASTER_FIRST));
  off.append(tick, el('span', '', 'OFF'));
  box.append(list, off);
  return box;
}
