// What the screen of the FM-1 is set to, and what it shows at a moment.
// No timers and no drawing here: everything is given `now`, in milliseconds.
import { lang } from './i18n.js?v=c09bd06f';
import { clock, date, inWords } from './lcd-draw.js?v=c09bd06f';

/** Every character drawn in M PLUS Rounded 1c; the font in src/fonts has only these. */
export const ROUND_TEXT = '0123456789 ()年月火水木金土日時間分午前後終わりですSMTWFAPN:/';

const range = (from, to) => Array.from({ length: to - from + 1 }, (_, i) => String.fromCharCode(from + i)).join('');
/** Every character in the fonts of the other two looks. A name with any other is written in the font of the system. */
export const DEVICE_TEXT = `${range(0x20, 0x7E)}${range(0x3041, 0x3096)}${range(0x30A1, 0x30FC)}年月火水木金土日時間分午前後共通全体…`;

/** How many pictures are kept to change between. */
export const PICTURES = 5;

export const DEFAULTS = {
  face: 0, top: null, main: null, foot: null,
  start: 0, half: false, english: false, week: false,
  full: false, // a picture or a cover on the whole screen, under the strips
  topHidden: false, footHidden: false, // left out by the MASTER knob; what they were set to is kept
  light: 0, lit: 0, images: ['lcd-patty.png'], image: 0,
};
/** What the window starts with when nothing was ever set: all black would not say what it is for. */
export const FIRST = { top: 'profile', main: 'clock', english: lang !== 'ja' };

const oneOf = (...list) => v => list.includes(v);
const isBool = v => typeof v === 'boolean';
const isObject = v => Boolean(v) && typeof v === 'object';
const isLight = oneOf(0, 1, 2);
const SETTINGS = {
  face: oneOf(0, 1, 2), top: oneOf('profile', 'date', 'song', null),
  main: oneOf('clock', 'calendar', 'picture', 'jacket', null), foot: oneOf('clock', 'song', null),
  start: oneOf(0, 1), half: isBool, english: isBool, week: isBool,
  full: isBool, topHidden: isBool, footHidden: isBool,
  light: v => v === 'off' || isLight(v), lit: isLight, images: v => Array.isArray(v) && v.length <= PICTURES && v.every(url => typeof url === 'string'), image: v => Number.isInteger(v) && v >= 0 && v < PICTURES,
};
/** What was saved, with the default for anything missing or unknown: another version may have written it. */
export function readSettings(saved) {
  const read = Object.fromEntries(Object.entries(DEFAULTS)
    .map(([key, value]) => [key, isObject(saved) && SETTINGS[key](saved[key]) ? saved[key] : value]));
  // Something that is not known here gives way to the clock; nothing was chosen when it is null.
  const main = read.main ?? (isObject(saved) && saved.main ? 'clock' : null);
  // The same thing is shown in one place only: the middle first, then the strip above.
  const top = thing('top', read.top) && thing('top', read.top) === thing('main', main) ? null : read.top;
  const foot = [thing('main', main), thing('top', top)].includes(thing('foot', read.foot)) ? null : read.foot;
  return { ...read, main, top, foot };
}

/** What `readSettings` took out of the strips because it is elsewhere too. The MASTER knob puts the clock in the middle and leaves this in the file, for when something else is there again. */
export function covered(saved) {
  const read = readSettings(saved);
  return Object.fromEntries(['top', 'foot'].filter(key => isObject(saved) && saved[key] && SETTINGS[key](saved[key]) && !read[key]).map(key => [key, saved[key]]));
}

/** What `value` at `key` shows, so that the same thing is not chosen in two places: the clock and the date with the time are one. */
export function thing(key, value) {
  if (!value) return null;
  if (value === 'clock' || value === 'date') return 'time';
  if (value === 'song') return 'song';
  return `${key}:${value}`;
}

const STRIPS_SHOWN = Object.freeze({ topHidden: false, footHidden: false });
/** What the window for the screen shows: the strips as they were chosen, also while the MASTER knob leaves them out on the device. */
export const asChosen = settings => ({ ...settings, ...STRIPS_SHOWN });

/** `state` with `value` at `key`, and the same thing taken away from the other places. */
export function choose(state, key, value) {
  const next = { ...state, [key]: value };
  // Choosing for one strip shows both as they are set, also on the device.
  if (key === 'top' || key === 'foot') Object.assign(next, STRIPS_SHOWN);
  const same = thing(key, value);
  if (!same) return next;
  for (const other of ['top', 'main', 'foot']) {
    if (other !== key && thing(other, next[other]) === same) next[other] = null;
  }
  return next;
}

/** Availability and selection of each item in a strip menu (`key`: `'top'` or `'foot'`). */
export function stripOptions(state, key, values) {
  const shown = ['top', 'main', 'foot']
    .filter(other => other !== key)
    .map(other => thing(other, state[other]));
  const current = state[key] ?? null;
  return values.map(value => ({
    value,
    checked: value === current,
    disabled: Boolean(value) && shown.includes(thing(key, value)),
  }));
}

/** Which item keeps keyboard focus after `options` refresh: stays where it is unless that item became disabled. */
export function focusAfterSync(options, focusedIndex) {
  if (focusedIndex < 0) return -1;
  if (options[focusedIndex] && !options[focusedIndex].disabled) return focusedIndex;
  const checked = options.findIndex(o => o.checked && !o.disabled);
  return checked >= 0 ? checked : options.findIndex(o => !o.disabled);
}

/** Without the strips that are hidden. */
const shownParts = settings => ({ ...settings, top: settings.topHidden ? null : settings.top, foot: settings.footHidden ? null : settings.foot });

/** Off is all black at the lowest brightness. */
export const isOff = settings => settings.light === 'off';

/** Whether the song that plays has to be known. */
export const wantsSong = settings => {
  const { top, main, foot } = shownParts(settings);
  return !isOff(settings) && [top, main, foot].some(place => place === 'jacket' || place === 'song');
};

/** `plain`: with a character that only the font of the system has. */
const named = label => ({ ...label, plain: [...label.name].some(c => !DEVICE_TEXT.includes(c)) });
/** What a pill says when it is a name: that of the app or of the song. */
function nameOf(kind, profile, song) {
  if (kind === 'profile') return profile?.name ? named(profile) : null;
  // Nothing plays: the strip stays, with the note alone.
  return kind === 'song' ? named({ name: song || '', mark: 'music', dots: 'music' }) : null;
}
/** What the pill above says: a name, or the date and the time. */
function above(settings, profile, song, now) {
  if (settings.top !== 'date') return nameOf(settings.top, profile, song);
  return { name: `${date(now, settings.english)}  ${inWords(clock(now.getHours(), now.getMinutes(), settings.half, settings.english))}` };
}

/** With one more picture, which is then shown. It takes the place of the one shown when there is no room. */
export function addPicture({ images, image }, url) {
  const at = images.length < PICTURES ? images.length : image;
  return { images: Object.assign([...images], { [at]: url }), image: at };
}

/** Without the picture at `at`. The one shown stays; when it is the one that goes, the next to it is shown. */
export function removePicture({ images, image }, at) {
  const left = images.filter((_, i) => i !== at);
  return { images: left, image: Math.max(0, Math.min(left.length - 1, at < image ? image - 1 : image)) };
}

/** The state for `draw` at `now`. `profile`: the name, and the image before it. `image`: the picture that was chosen. `cover`: that of the song; without one there is a record. `song`: its name. */
export function screen(chosen, now, { profile = null, image = null, cover = null, song = null } = {}) {
  const settings = shownParts(chosen);
  if (isOff(settings)) return {};
  const below = settings.foot === 'song' ? nameOf('song', null, song) : null;
  const at = new Date(now);
  return {
    ...settings, images: null, image, cover, now: at, profile: above(settings, profile, song, at), below,
  };
}

/** The canvas as the screen takes it: RGB565, high byte first. */
export function rgb565(rgba) {
  const out = new Uint8Array(rgba.length / 2);
  for (let i = 0, o = 0; i < rgba.length; i += 4) {
    const v = (rgba[i] >> 3) << 11 | (rgba[i + 1] >> 2) << 5 | rgba[i + 2] >> 3;
    out[o++] = v >> 8;
    out[o++] = v & 255;
  }
  return out;
}
