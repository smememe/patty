// Device body & key colour themes for the on-screen board (task 56).
// Cheat sheets can use them too; actual-size seals do not.

import { tr } from './i18n.js?v=57e61ce6';

export function darkenHex(hex, factor) {
  const m = /^#([0-9a-fA-F]{6})$/.exec(String(hex ?? '').trim());
  if (!m) return '#555555';
  const n = parseInt(m[1], 16);
  const r = Math.max(0, Math.min(255, Math.round(((n >> 16) & 0xff) * factor)));
  const g = Math.max(0, Math.min(255, Math.round(((n >> 8) & 0xff) * factor)));
  const b = Math.max(0, Math.min(255, Math.round((n & 0xff) * factor)));
  const h = v => v.toString(16).padStart(2, '0').toUpperCase();
  return `#${h(r)}${h(g)}${h(b)}`;
}

function splitLineColor(atHex) {
  const clean = String(atHex ?? '').trim().toUpperCase();
  if (clean === '#FFFFFF') return 'rgba(255, 255, 255, 0.45)';
  const m = /^#([0-9A-F]{6})$/.exec(clean);
  if (!m) return 'rgba(61, 49, 24, 0.35)';
  const n = parseInt(m[1], 16);
  return `rgba(${(n >> 16) & 0xff}, ${(n >> 8) & 0xff}, ${n & 0xff}, 0.35)`;
}

/** `taken` is the button being dragged, or the side of it: the colour of the keys, dark enough for white text (or `takenInk`) and to stand apart from `key` and `off`.
 * `restOpacity` is for the text on the other side of it, where that would be as dark or as light as the text on the side taken. */
function makeTheme(raw) {
  return {
    ...raw,
    bodySide: raw.bodySide ?? darkenHex(raw.body, 0.78),
    assignedSide: raw.assignedSide ?? darkenHex(raw.key, 0.46),
    offSide: raw.offSide ?? darkenHex(raw.off, 0.6),
    takenSide: darkenHex(raw.taken, 0.6),
    takenInk: raw.takenInk ?? '#FFFFFF',
    restOpacity: raw.restOpacity ?? 1,
    takenSplit: splitLineColor(raw.takenInk ?? '#FFFFFF'),
    splitLine: splitLineColor(raw.at),
    selectRing: raw.selectRing ?? raw.at,
    bodySelectRing: raw.bodySelectRing ?? raw.ink,
    bodyUnassignedSelectRing: raw.bodyUnassignedSelectRing ?? raw.bodySelectRing ?? raw.ink,
    hoverOpacity: raw.hoverOpacity ?? 0.45,
    swatch: raw.swatch ?? [raw.body, raw.key],
  };
}

const FM1_COMMON = {
  knob: '#57514E',
  knobSide: '#35302E',
  screen: '#57514E',
  bezel: '#3A3533',
  bodyDepth: 14,
  keyDepth: 4,
  padRadius: null,
  assignedBorder: null,
};

const SMC_COMMON = {
  panel: null,
  knob: null,
  knobSide: null,
  screen: null,
  bezel: null,
  bodyDepth: 18,
  bodyBevelWidth: 8.4,
  keyDepth: 7,
  padRadius: 10,
  padGrid: { x0: 52.5, y0: 52.5, w: 107.25, h: 107.625, gap: 14 },
};

export const DEVICE_THEMES = {
  fm1: [
    makeTheme({
      ...FM1_COMMON,
      id: 'orange-orange',
      label: tr('オレンジ×オレンジ'),
      body: '#FF6A2B',
      panel: '#E24A12',
      key: '#FF9965',
      assignedSide: darkenHex('#FF8A3D', 0.46),
      taken: '#B83C0C',
      off: '#EE9A78',
      at: '#4A1B06',
      ink: '#FFFFFF',
      offInk: 'rgba(80, 28, 8, 0.8)',
      hoverOpacity: 0.8,
    }),
    makeTheme({
      ...FM1_COMMON,
      id: 'pink-purple',
      label: tr('ピンク×紫'),
      body: '#EA9EDC',
      panel: '#A470D5',
      key: '#CE9FED',
      assignedSide: darkenHex('#B463F2', 0.46),
      taken: '#7A45AD',
      off: '#B795D3',
      at: '#32104B',
      ink: '#4A1F40',
      offInk: 'rgba(50, 16, 75, 0.85)',
      bodySelectRing: '#A470D5',
    }),
    makeTheme({
      ...FM1_COMMON,
      id: 'white-blue',
      label: tr('白×青'),
      body: '#F0E8DD',
      panel: '#4C7090',
      key: '#7C99BB',
      taken: '#34526D',
      off: '#9AACBA',
      at: '#14293B',
      ink: '#3A2E24',
      offInk: 'rgba(25, 42, 56, 0.78)',
      bodySelectRing: '#4C7090',
    }),
    makeTheme({
      ...FM1_COMMON,
      id: 'white-mint',
      label: tr('白×ミント'),
      body: '#F0E8DD',
      panel: '#3FC79A',
      key: '#7CE3BF',
      assignedSide: '#3E6457',
      taken: '#1E7D5E',
      off: '#8FD0B8',
      at: '#0F3D2E',
      ink: '#3A2E24',
      offInk: 'rgba(15, 61, 46, 0.78)',
      bodySelectRing: '#3FC79A',
    }),
    makeTheme({
      ...FM1_COMMON,
      id: 'white-purple',
      label: tr('白×紫'),
      body: '#F0E8DD',
      panel: '#A470D5',
      key: '#CE9FED',
      assignedSide: darkenHex('#B463F2', 0.46),
      taken: '#7A45AD',
      off: '#B795D3',
      at: '#32104B',
      ink: '#3A2E24',
      offInk: 'rgba(50, 16, 75, 0.85)',
      bodySelectRing: '#A470D5',
    }),
    makeTheme({
      ...FM1_COMMON,
      id: 'white-black',
      label: tr('白×黒'),
      body: '#F0E8DD',
      panel: '#6A625E',
      key: '#564E4B',
      assignedSide: darkenHex('#4A4542', 0.46),
      taken: '#2F2A28',
      off: '#857E78',
      at: '#FFFFFF',
      ink: '#3A2E24',
      offInk: 'rgba(40, 32, 28, 0.85)',
      bodySelectRing: '#8A827C',
      bodyUnassignedSelectRing: '#3A2E24',
    }),
    makeTheme({
      ...FM1_COMMON,
      id: 'black-mint',
      label: tr('黒×ミント'),
      body: '#6E6662',
      panel: '#3FC79A',
      key: '#7CE3BF',
      assignedSide: '#3E6457',
      taken: '#1E7D5E',
      off: '#8FD0B8',
      at: '#0F3D2E',
      ink: '#FFFFFF',
      offInk: 'rgba(15, 61, 46, 0.78)',
    }),
    makeTheme({
      ...FM1_COMMON,
      id: 'black-black',
      label: tr('黒×黒'),
      body: '#6E6662',
      panel: '#544D4A',
      key: '#3A3533',
      // Darker keys would look the same: the light colour of the other devices.
      taken: '#F0E8DD',
      takenInk: '#3A2E24',
      restOpacity: 0.6,
      off: '#958D87',
      at: '#FFFFFF',
      ink: '#FFFFFF',
      offInk: 'rgba(40, 32, 28, 0.85)',
    }),
  ],
  'smc-pad-pocket': [
    makeTheme({
      ...SMC_COMMON,
      id: 'white-white',
      label: tr('白×白'),
      body: '#FDFDFA',
      key: '#FFFFFE',
      taken: '#776F69',
      off: '#E2E6EA',
      at: '#3A2E24',
      ink: '#3A2E24',
      offInk: 'rgba(70, 62, 54, 0.8)',
      assignedBorder: '#D4CFC6',
      assignedSide: '#C4C0B8',
      offSide: '#B5BBC1',
      bodyBevel: '#F2EEE9',
      bodyFaces: { top: '#F7F4EF', right: '#EEE9E3', bottom: '#E7E3DB', left: '#F2EEE9' },
      bodySide: '#D4D0C8',
      selectRing: '#8A827C',
    }),
    makeTheme({
      ...SMC_COMMON,
      id: 'black-black',
      label: tr('黒×黒'),
      body: '#4A4542',
      key: '#7A726D',
      taken: '#2A2624',
      restOpacity: 0.6,
      off: '#5F5854',
      at: '#FFFFFF',
      ink: '#FFFFFF',
      offInk: 'rgba(255, 255, 255, 0.8)',
      assignedBorder: null,
      bodyBevel: '#706964',
      bodyFaces: { top: '#807873', right: '#67605B', bottom: '#534D4A', left: '#706964' },
      bodySide: '#383432',
    }),
    makeTheme({
      ...SMC_COMMON,
      id: 'black-white',
      label: tr('黒×白'),
      body: '#4A4542',
      key: '#FFFFFF',
      taken: '#776F69',
      off: '#E2E6EA',
      at: '#3A2E24',
      ink: '#FFFFFF',
      offInk: 'rgba(50, 42, 36, 0.85)',
      assignedBorder: null,
      offSide: '#B5BBC1',
      bodyBevel: '#706964',
      bodyFaces: { top: '#807873', right: '#67605B', bottom: '#534D4A', left: '#706964' },
      bodySide: '#383432',
      selectRing: '#7FD3EE',
    }),
  ],
};

export const DEFAULT_DEVICE_COLOR = {
  fm1: 'orange-orange',
  'smc-pad-pocket': 'white-white',
};

/** Returns all available colour themes for `layoutId` (or empty array if unknown). */
export function deviceThemesForLayout(layoutId) {
  return DEVICE_THEMES[layoutId] ?? [];
}

/** Resolves a device colour theme for `layoutId` and `colorId`, falling back to the default colour. */
export function resolveDeviceTheme(layoutId, colorId) {
  const list = deviceThemesForLayout(layoutId);
  if (!list.length) return null;
  if (typeof colorId === 'string') {
    const found = list.find(t => t.id === colorId);
    if (found) return found;
  }
  const defId = DEFAULT_DEVICE_COLOR[layoutId];
  return list.find(t => t.id === defId) ?? list[0];
}
