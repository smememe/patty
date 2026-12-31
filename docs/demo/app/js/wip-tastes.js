// The tastes of the WIP image: each is a set of frames, one for each shape, and the stamps that go with them.
//
// To add the drawn ones, put the files in src/wip/<id>/ and name them here ('wip/<id>/square.png').
// A frame is a PNG with a see-through middle: 1500x1500 (square), 1080x1920 (tall) and 1920x1080 (wide).
// It lies over the picture and has to cover the outer 6% of the short side: 90px in the square, 65px in the others.
// One that is thinner somewhere names what it covers everywhere as `border`, in units of the short side.
// With fringes it is less than that: the picture has to go on below the frame, or the color there shows as a line.
// A stamp is a picture with see-through surroundings. Its id is stored with the parts, so it is never used twice or changed.

import { WIP_LAYOUTS } from './wip-layouts.js?v=bdb72029';
import { textsOnTop } from './wip-parts.js?v=bdb72029';
import { tr } from './i18n.js?v=bdb72029';

/** The drawn stamps of a taste: [file, label, size, white]; a white one is the same in lavender and black. Those that a text goes on start larger; the size is the long side. */
const drawn = (taste, list) => list.map(([name, label, size, white]) => ({
  id: `${taste}-${name}`, label, size, src: `wip/${taste}/${name}.png`, ...(!white && { black: `wip/${taste}/black/${name}.png` }), red: `wip/${taste}/red/${name}.png`,
}));

/** Stands in a layout for the text color of the tone. */
const INK = 'ink';
/** The same for a text that lies on something dark. */
const LIGHT = 'light';

// The marks before the names of the tastes, in a box of 40.
const FRAME = '<rect x="4" y="4" width="32" height="32" rx="8" fill="none" stroke="#7A5C1E" stroke-width="5"/>';
/** The heart on the band of the Cute frame. */
const HEART = '<path fill="#FFC4CE" d="M20 6C22.500 3 26 1.500 29.500 1.500C36 1.500 40 6.500 40 13.500C40 23.500 32 31 21.500 38Q20 39 18.500 38C8 31 0 23.500 0 13.500C0 6.500 4 1.500 10.500 1.500C14 1.500 17.500 3 20 6z"/>';
const BOLT = '<path fill="#B4FF00" stroke="#1D1D1F" stroke-width="3" d="M31 2L7 22.500L18 23.500L8 38L34 16.500L22.500 15.500z"/>';

/** In a tone, `color` is its button, `ink` the texts, and `light` a text on something dark.
 * `noisy` lays color noise and fringes on the frame and the stamps.
 * `grains` are the colors of the noise on what is `light` in the stamps.
 * `spacing` is what follows each letter of the name in pixels, for a font whose letters all take the same width.
 * `line` is the loose line some of them put around a figure with see-through surroundings. */
export const WIP_TASTES = [
  {
    id: 'simple', label: 'Simple', mark: FRAME, layout: WIP_LAYOUTS.simple, border: 0.031,
    frames: { square: 'wip/simple/square.png', tall: 'wip/simple/tall.png', wide: 'wip/simple/wide.png' },
    tones: [
      { id: 'mono', label: tr('黒'), color: '#000000', ink: '#000000', light: '#E5DDDD' },
      { id: 'blue', label: tr('青'), color: '#0025A2', ink: '#0025A2', light: '#EEEEEF', frames: { square: 'wip/simple/blue/square.png', tall: 'wip/simple/blue/tall.png', wide: 'wip/simple/blue/wide.png' } },
      { id: 'brown', label: tr('茶'), color: '#AAE1C3', ink: '#4A2A1C', light: '#AAE1C3', frames: { square: 'wip/simple/brown/square.png', tall: 'wip/simple/brown/tall.png', wide: 'wip/simple/brown/wide.png' } },
    ],
    stamps: [
      ['wip', 'WIP', 0.3], ['checklist', tr('チェックリスト'), 0.22], ['check', tr('チェック'), 0.045], ['ok', 'OK!', 0.144], ['arrow', tr('矢印'), 0.25], ['scribble', tr('走り書き'), 0.7],
      ['bubble', tr('吹き出し'), 0.252], ['bolt', tr('稲妻'), 0.162], ['label', tr('ラベル'), 0.21], ['squares', tr('四角'), 0.06], ['cassette', tr('カセットテープ'), 0.24], ['cameo', tr('横顔'), 0.18],
      ['heart-pink', tr('薄いハート'), 0.096], ['heart-black', tr('濃いハート'), 0.096], ['man', tr('立つ人'), 0.196], ['sitting', tr('座る人'), 0.14],
    ].map(([name, label, size]) => ({ id: `simple-${name}`, label, size, src: `wip/simple/${name}.png`, blue: `wip/simple/blue/${name}.png`, brown: `wip/simple/brown/${name}.png` })),
  },
  {
    id: 'cute', label: 'Cute', mark: HEART, layout: WIP_LAYOUTS.cute, line: { color: '#FF7A9A', width: 0.003 },
    frames: { square: 'wip/cute/square.png', tall: 'wip/cute/tall.png', wide: 'wip/cute/wide.png' },
    tones: [
      {
        id: 'red', label: tr('赤'), color: '#E8001E', ink: '#E8001E',
        frames: { square: 'wip/cute/red/square.png', tall: 'wip/cute/red/tall.png', wide: 'wip/cute/red/wide.png' },
      },
      { id: 'lavender', label: tr('ラベンダー'), color: '#DEE2FE', ink: '#98A0E2' },
      {
        id: 'black', label: tr('黒'), color: '#000000', ink: '#000000',
        frames: { square: 'wip/cute/black/square.png', tall: 'wip/cute/black/tall.png', wide: 'wip/cute/black/wide.png' },
      },
    ],
    stamps: drawn('cute', [
      ['bear', tr('くま')], ['bow', tr('リボン'), 0.18], ['icecream', tr('アイス')], ['heart', tr('ハート')], ['stars', tr('星'), 0.12], ['sparkle', tr('キラキラ'), undefined, true],
      ['cherry', tr('さくらんぼ'), 0.18], ['ribbon', tr('帯'), 0.6], ['label-scallop', tr('波形のラベル'), 0.193], ['label-round', tr('角丸のラベル'), 0.2625],
    ]),
  },
  {
    id: 'cool', label: 'Vivid', mark: BOLT, layout: WIP_LAYOUTS.cool, border: 0.004, noisy: true,
    frames: { square: 'wip/cool/square.png', tall: 'wip/cool/tall.png', wide: 'wip/cool/wide.png' },
    tones: [
      { id: 'violet', label: tr('紫'), color: '#9B00FF', ink: '#9B00FF', light: '#B4FFAC', grains: ['#FFF7A0', '#A0FFF6', '#D8FF9C'] },
      { id: 'black', label: tr('黒'), color: '#111111', ink: '#111111', light: '#E7FFD5', grains: ['#FFF3A6', '#B4FFF0', '#FFD3EC'], frames: { square: 'wip/cool/black/square.png', tall: 'wip/cool/black/tall.png', wide: 'wip/cool/black/wide.png' } },
      { id: 'pink', label: tr('ピンク'), color: '#E11DB3', ink: '#E11DB3', light: '#FFB91F', grains: ['#FFF04A', '#FF8C42', '#FFD21F'], frames: { square: 'wip/cool/pink/square.png', tall: 'wip/cool/pink/tall.png', wide: 'wip/cool/pink/wide.png' } },
    ],
    stamps: [
      ['wip', 'WIP', 0.25], ['label', tr('ラベル'), 0.252], ['window', tr('ウィンドウ'), 0.2362], ['folder', tr('フォルダ'), 0.144], ['arrow', tr('矢印'), 0.09], ['hand', tr('指'), 0.09],
      ['cross', tr('バツ'), 0.075], ['heart', tr('ハート'), 0.108], ['stars', tr('星'), 0.16], ['sparkle', tr('キラキラ'), 0.16], ['planet', tr('惑星'), 0.18], ['bubble', tr('吹き出し'), 0.315], ['burst', tr('ギザギザの吹き出し'), 0.21],
    ].map(([name, label, size]) => ({ id: `cool-${name}`, label, size, src: `wip/cool/${name}.png`, pink: `wip/cool/pink/${name}.png`, black: `wip/cool/black/${name}.png` })),
  },
];
/** The stamps of all tastes: those on a picture stay when another taste is chosen. */
export const WIP_STAMPS = WIP_TASTES.flatMap(t => t.stamps.map(s => ({ ...s, taste: t.id, noisy: t.noisy })));

/** Drawn smaller or larger than the rest in the list to choose from. The size on the picture is another matter (`size`). */
export const SMALL_IN_LIST = new Set([
  'simple-check', 'simple-squares', 'simple-heart-pink', 'simple-heart-black',
  'cool-arrow', 'cool-hand', 'cool-cross', 'cool-heart',
]);
export const LARGE_IN_LIST = new Set(['simple-scribble', 'cute-ribbon']);

/** The stamps that others are put on lie under the rest, and those that nobody could tell with a part hidden lie over it, whichever was added first. */
const UNDER = new Set([
  'simple-checklist', 'simple-label', 'simple-squares', 'simple-bubble', 'simple-man', 'simple-sitting',
  'cute-ribbon', 'cute-label-scallop', 'cute-label-round',
  'cool-label', 'cool-window', 'cool-bubble', 'cool-burst',
]);
const OVER = new Set([
  'simple-check', 'simple-ok', 'simple-arrow', 'simple-heart-pink', 'simple-heart-black',
  'cute-heart', 'cute-stars', 'cute-sparkle', 'cute-cherry', 'cute-icecream', 'cute-bow',
  'cool-arrow', 'cool-hand', 'cool-cross', 'cool-heart', 'cool-stars', 'cool-sparkle',
]);
const layer = part => UNDER.has(part.stamp) ? 0 : OVER.has(part.stamp) ? 2 : 1;
/** The parts from the bottom up: the stamps by their layer, then the texts; in each the one added last is on top. */
export const inLayers = parts => textsOnTop([...parts].sort((a, b) => layer(a) - layer(b)));

/** A taste in one of its tones: the frames and the text colors of that one. A taste without tones stays as it is. */
export function tonedTaste(taste, toneId) {
  const tone = taste.tones?.find(t => t.id === toneId) ?? taste.tones?.[0];
  if (!tone) return taste;
  const { ink, light } = tone;
  const layout = taste.layout.map(p => p.color === INK ? { ...p, color: ink } : p.color === LIGHT ? { ...p, color: light, light: true } : p);
  return { ...taste, tone, frames: tone.frames ?? taste.frames, layout };
}
/** The stored tones (taste id: tone id) that there are. */
export const usableTones = stored =>
  Object.fromEntries(WIP_TASTES.filter(t => t.tones?.some(tone => tone.id === stored?.[t.id])).map(t => [t.id, stored[t.id]]));
/** A text gets the color that goes with the frame, unless its own was chosen by hand (`ownColor`). */
export const retoned = (part, color) => part.stamp || part.ownColor ? part : { ...part, color };
/** The file of a stamp in a tone; without one, in the first tone of its taste. */
export const stampSrc = (stamp, toneId = WIP_TASTES.find(t => t.id === stamp.taste)?.tones?.[0].id) => stamp[toneId] ?? stamp.src;
/** The tone that the file of a stamp is drawn in. */
export const stampTone = (stamp, file) => WIP_TASTES.find(t => t.id === stamp.taste)?.tones?.find(t => stampSrc(stamp, t.id) === file);
/** The files of a stamp in all tones, the first of them `src`. */
export const stampFiles = stamp => [...new Set([stamp.src, ...WIP_TASTES.flatMap(t => t.tones ?? []).map(t => stampSrc(stamp, t.id))])];
