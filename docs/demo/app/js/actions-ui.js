import { demoRuns } from '../demo-runs.js?v=bdb72029';
// Editors for one action: hotkey, menu item, mouse click, text, or a sequence of those with
// waits. Pure DOM; the caller passes what it needs (saving, recording, the backend).

import { ICONS } from './icon-data.js?v=bdb72029';
import { SOUND_GROUPS, soundById } from './sounds.js?v=bdb72029';
import { modifierChips, modifierChipLabel, shortcutText, recordShortcut, isImeKey } from './keys.js?v=bdb72029';
import { stepper } from './stepper.js?v=bdb72029';
import {
  TEXT_TOKEN_PRESETS,
  TEXT_TOKEN_PARTS,
  expandTextTemplate,
  hasDateTimeToken,
} from './text-template.js?v=bdb72029';
import { tr } from './i18n.js?v=bdb72029';

export const COMMON_MENU_MESSAGE = tr('メニューは、アプリケーション別のプロファイルで設定してください');
export const WINDOWS_MENU_MESSAGE = tr('Windowsではメニューのアクションは使用できません。ショートカットのアクションを使用してください');

const ICON_VOLUME = `<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICONS['volume-2']}</svg>`;
const ICON_MUSIC = '<svg viewBox="0 0 20 20" width="18" height="18" aria-hidden="true"><g transform="rotate(-8 10 10)" fill="#F2601F"><path d="M6.2 4.9 16.8 2.8V7L6.2 9.1Z" stroke="#F2601F" stroke-width="1.4" stroke-linejoin="round"/><path d="M6.7 6v9M16.3 4v9" stroke="#F2601F" stroke-width="2.4" stroke-linecap="round"/><ellipse cx="4.9" cy="15.4" rx="3.1" ry="2.5"/><ellipse cx="14.5" cy="13.4" rx="3.1" ry="2.5"/></g></svg>';
const ICON_FLOATING_WINDOW = '<svg viewBox="0 0 20 20" width="18" height="18" aria-hidden="true"><path d="M2.2 12.4V4.6a2.4 2.4 0 0 1 2.4-2.4h7.8" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/><rect x="5.6" y="5.6" width="12.6" height="12.2" rx="2.2" fill="#FFFFFF"/><path d="M5.6 9.6V7.8a2.2 2.2 0 0 1 2.2-2.2H16a2.2 2.2 0 0 1 2.2 2.2v1.8Z" fill="#F2601F"/><rect x="5.6" y="5.6" width="12.6" height="12.2" rx="2.2" fill="none" stroke="currentColor" stroke-width="1.6"/></svg>';
const ICON_WIP = '<svg viewBox="0 0 20 20" width="18" height="18" aria-hidden="true"><rect x="2.2" y="3" width="15.6" height="14" rx="2.4" fill="none" stroke="currentColor" stroke-width="1.6"/><path d="m4.6 14.4 3.7-4.6 2.7 3 1.9-2.1 2.6 3.7Z" fill="#F2601F" stroke="#F2601F" stroke-width="1.2" stroke-linejoin="round"/><circle cx="13.4" cy="6.9" r="1.4" fill="currentColor"/></svg>';

const ICON_KEY = '<svg viewBox="0 0 20 20" width="18" height="18" aria-hidden="true"><rect x="1.8" y="4.2" width="16.4" height="11.6" rx="2.4" fill="none" stroke="currentColor" stroke-width="1.6"/><path d="M5.2 8h.01M8.4 8h.01M11.6 8h.01M14.8 8h.01" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/><path d="M6.4 12.2h7.2" stroke="#F2601F" stroke-width="2" stroke-linecap="round"/></svg>';
const ICON_MENU = '<svg viewBox="0 0 20 20" width="18" height="18" aria-hidden="true"><rect x="2.8" y="2.6" width="14.4" height="14.8" rx="2.4" fill="none" stroke="currentColor" stroke-width="1.6"/><path d="M6.2 6.6h7.6M6.2 13.4h7.6" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/><path d="M6.2 10h7.6" stroke="#F2601F" stroke-width="2" stroke-linecap="round"/></svg>';
const ICON_MOUSE = '<svg viewBox="0 0 20 20" width="18" height="18" aria-hidden="true"><path d="M10 1.8v6.6H4.4V7.2A5.5 5.5 0 0 1 10 1.8Z" fill="#F2601F"/><g fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="4.4" y="1.8" width="11.2" height="16.4" rx="5.6"/><path d="M4.4 8.4h11.2M10 1.8v6.6"/></g></svg>';
const ICON_TEXT = '<svg viewBox="0 0 20 20" width="18" height="18" aria-hidden="true"><path d="M2.6 6V3.6h9.8V6M7.5 3.6v12.8M5.4 16.4h4.2" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/><path d="M15.6 6.4v10M13.9 5.6c.9 0 1.7.3 1.7.8 0-.5.8-.8 1.7-.8M13.9 17.2c.9 0 1.7-.3 1.7-.8 0 .5.8.8 1.7.8" fill="none" stroke="#F2601F" stroke-width="1.5" stroke-linecap="round"/></svg>';
const ICON_OPEN = '<svg viewBox="0 0 20 20" width="18" height="18" aria-hidden="true"><path d="M2 15.4V4.8a1.6 1.6 0 0 1 1.6-1.6h3.3l1.9 2.2h6a1.6 1.6 0 0 1 1.6 1.6v1.4" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/><path d="M2.2 16.6 4.6 9.6a1.6 1.6 0 0 1 1.5-1.1h11a1.2 1.2 0 0 1 1.1 1.6l-2 5.6a1.6 1.6 0 0 1-1.5 1.1H2.6Z" fill="#F2601F" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"/></svg>';
const ICON_MACRO = '<svg viewBox="0 0 20 20" width="18" height="18" aria-hidden="true"><path d="M11.4 1.8 3.8 11.4h5.4l-.8 6.8 7.8-9.8h-5.6Z" fill="#F2601F" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/></svg>';

const ICON_OPEN_FILE = '<svg viewBox="0 0 20 20" width="16" height="16" aria-hidden="true"><rect x="2.6" y="2.6" width="14.8" height="14.8" rx="3.4" fill="#F2601F" stroke="currentColor" stroke-width="1.6"/></svg>';
const ICON_OPEN_FOLDER = '<svg viewBox="0 0 20 20" width="16" height="16" aria-hidden="true"><path d="M2 15V5a1.7 1.7 0 0 1 1.7-1.7h3.2l1.9 2.3h7.5A1.7 1.7 0 0 1 18 7.3V15a1.7 1.7 0 0 1-1.7 1.7H3.7A1.7 1.7 0 0 1 2 15Z" fill="#F2601F" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"/></svg>';
const ICON_OPEN_URL = '<svg viewBox="0 0 20 20" width="16" height="16" aria-hidden="true"><path d="M5 3.6A1.6 1.6 0 0 1 6.6 2h6.8A1.6 1.6 0 0 1 15 3.6V18l-5-3.6L5 18Z" fill="#F2601F" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"/></svg>';

const OPEN_KINDS = [
  { id: 'file', name: tr('アプリケーション・ファイル'), icon: ICON_OPEN_FILE, blank: { type: 'open', target: '' } },
  { id: 'folder', name: tr('フォルダ'), icon: ICON_OPEN_FOLDER, blank: { type: 'open', target: '', folder: true } },
  { id: 'url', name: 'URL', icon: ICON_OPEN_URL, blank: { type: 'url', url: '' } },
];
/** Types edited under another type's chip. */
const TYPE_GROUP = { media: 'music', sound: 'music', url: 'open' };

export const ACTION_TYPES = [
  { id: 'key', name: tr('ショートカット'), icon: ICON_KEY },
  { id: 'menu', name: tr('メニュー'), icon: ICON_MENU },
  { id: 'mouse', name: tr('マウス'), title: tr('マウス'), icon: ICON_MOUSE },
  { id: 'text', name: tr('テキスト'), title: tr('テキスト'), icon: ICON_TEXT },
  { id: 'open', name: tr('開く'), title: tr('開く'), icon: ICON_OPEN },
  { id: 'sequence', name: tr('マクロ'), title: tr('マクロ'), icon: ICON_MACRO },
  { id: 'memo', name: tr('フロートメモ'), title: tr('フロートメモを表示 / 隠す'), icon: ICON_FLOATING_WINDOW },
  { id: 'wip', name: tr('WIP画像'), title: tr('WIP画像'), icon: ICON_WIP },
  { id: 'music', name: 'Music', title: 'Music', icon: ICON_MUSIC },
];
/** What Patty shows or plays itself: small underlined names below the framed buttons of the others. */
const LINK_TYPES = ['memo', 'wip', 'music'];
const KNOB_TYPES = ['key', 'menu', 'mouse'];
/** All a knob takes of 「Music」. */
const KNOB_VOLUME = { id: 'music', name: tr('音量'), title: tr('音量'), icon: ICON_VOLUME };
const STEP_TYPES = [...ACTION_TYPES.filter(t => !['sequence', 'music', 'memo', 'wip'].includes(t.id)), { id: 'wait', name: tr('待機') }];

/** Normalizes an application name or path to match `config.rs::normalize_app_id`. */
export function normalizeAppId(raw) {
  const trimmed = String(raw ?? '').trim().replace(/[/\\]+$/, '');
  const base = (trimmed.split(/[/\\]/).pop() ?? trimmed).trim();
  const stem = base.replace(/\.(app|APP|exe|EXE)$/, '');
  return stem.trim().toLowerCase();
}

/** Whether menu actions can be added in the current OS and profile (macOS app-specific profiles only). */
export function isMenuAllowed({ isCommonProfile = false, isMacos = true } = {}) {
  return Boolean(isMacos) && !isCommonProfile;
}

/** Action types selectable in the given profile (menu actions are only for app-specific profiles, music where the caller allows it). */
export function availableActionTypes({ allowMenu = true, allowMusic = false, allowFloat = false, knob = false } = {}) {
  // A knob fires on every notch, so it only takes what is fine to repeat (same rule as config.rs).
  const types = ACTION_TYPES.filter(t => (!knob || KNOB_TYPES.includes(t.id)) && (allowMenu || t.id !== 'menu') && (allowMusic || t.id !== 'music') && (allowFloat || !['memo', 'wip'].includes(t.id)));
  return knob && allowMusic ? [...types, KNOB_VOLUME] : types;
}

/** Macro step types selectable in the given profile. */
export function availableStepTypes({ allowMenu = true } = {}) {
  return allowMenu ? STEP_TYPES : STEP_TYPES.filter(t => t.id !== 'menu');
}

/** An empty action of a type (menu / mouse / text are not valid until filled in). */
export function blankAction(type) {
  switch (type) {
    case 'key': return { type: 'key', key: '', mods: [], hold: false };
    case 'menu': return { type: 'menu', path: [] };
    case 'mouse': return { type: 'mouse', at: 'cursor', x: null, y: null, button: 'left', clicks: 1 };
    case 'text': return { type: 'text', text: '' };
    case 'open': return { type: 'open', target: '' };
    case 'url': return { type: 'url', url: '' };
    case 'media': return { type: 'media', key: 'playPause' };
    case 'memo':
    case 'wip': return { type };
    case 'music': return { type: 'music', service: 'appleMusic', id: '', name: '', artist: '' };
    case 'sound': return { type: 'sound', id: '' };
    case 'wait': return { type: 'wait', ms: 300 };
    case 'sequence': return { type: 'sequence', steps: [] };
    default: throw new Error('unknown action type ' + type);
  }
}

/** As in `validate_action` in config.rs. */
const TEXT_MAX = 100;
const TEXT_PROBLEM = tr`${TEXT_MAX}文字以内で入力してください`;
const GRAYED_HINT = tr('現在は使用できないメニュー項目はグレーで表示されます。\nアクションに設定することは可能です');
const SEQUENCE_MAX = 10;
const OPEN_MAX = 1024;

/** Why this text cannot be saved, or null. */
export const textProblem = text => [...text].length > TEXT_MAX ? TEXT_PROBLEM : null;

/** Why this path cannot be saved, or null. */
export function targetProblem(target) {
  const t = target.trim();
  if ([...target].length > OPEN_MAX) return tr`場所は${OPEN_MAX}文字までです`;
  return /^(\/|\\\\|[A-Za-z]:[\\/])/.test(t) && !/\p{Cc}/u.test(t) ? null : tr('場所は絶対パスで指定してください');
}

let home = null;
export const setHome = path => { home = path; };

/** The path that `~/…` stands for, as in `expand` in home_path.rs, or null when it is no such path. */
export function fromHome(target, folder = home) {
  if (!folder || !/^~($|[\\/])/.test(target)) return null;
  const windows = /^([A-Za-z]:|\\\\)/.test(folder);
  const separator = windows ? '\\' : '/';
  const rest = target.slice(2);
  // A name on a Mac can have a `\` in it, but then the path does not start with one.
  const tidied = windows ? rest.replaceAll('/', '\\') : target[1] === '\\' ? rest.replaceAll('\\', '/') : rest;
  const path = target === '~' ? folder : folder.replace(windows ? /\\+$/ : /\/+$/, '') + separator + tidied;
  return targetProblem(path) === null ? path : null;
}

/** The path that was last put right for the user, while the same control is chosen: it says so under the field. */
let putRight = null;
export const forgetPutRight = () => { putRight = null; };

/** Whether the action can be saved (the backend checks again). */
export function isComplete(a) {
  if (!a) return false;
  switch (a.type) {
    case 'key': return !!a.key;
    case 'menu': return a.path.length > 0 && a.path.every(p => p.trim());
    case 'mouse': return a.at === 'cursor' || (Number.isFinite(a.x) && Number.isFinite(a.y));
    case 'text': return a.text.length > 0 && textProblem(a.text) === null;
    case 'open': return a.target.trim().length > 0 && targetProblem(a.target) === null;
    case 'url': return validateUrl(a.url) === null;
    case 'memo':
    case 'wip': return true;
    case 'media': return ALL_MEDIA_KEYS.some(k => k.id === a.key);
    case 'music': return a.service === 'spotify' ? SPOTIFY_ID.test(a.id) : /^[0-9A-Fa-f]{16}$/.test(a.id) && !!a.name?.trim();
    case 'sound': return soundById(a.id) !== null;
    case 'wait': return Number.isFinite(a.ms) && a.ms >= 0;
    case 'sequence': return a.steps.length > 0 && a.steps.length <= SEQUENCE_MAX && a.steps.every(isComplete);
    default: return false;
  }
}

/** Whether what it does was taken out by hand, as opposed to being wrong or half typed. */
export function isEmptied(a) {
  switch (a?.type) {
    case 'key': return !a.key && !a.mods?.length;
    case 'text': return a.text === '';
    case 'open': return a.target.trim() === '';
    case 'url': return !a.url?.trim();
    default: return false;
  }
}

/** Whether what was typed is wrong, as opposed to not there yet. */
const isMistyped = a => ['text', 'open', 'url'].includes(a?.type) && !isEmptied(a) && !isComplete(a);

/** What an action last was when it could be saved, for one that has something wrong typed over it: that goes on running until it is put right. */
const lastReady = new WeakMap();
export function changedAction(before, after) {
  const ready = isComplete(before) ? before : isMistyped(before) ? lastReady.get(before) : null;
  if (after !== before && ready && isMistyped(after)) lastReady.set(after, ready);
  return after;
}

/** An action as it runs: without what was there before under other kinds (`was`, see `chooseKind`). */
export function bare(a) {
  if (!a) return a;
  const { was, ...rest } = a;
  return rest.type === 'sequence' ? { ...rest, steps: rest.steps.map(bare) } : rest;
}

/** What a macro on screen does: the steps that are ready, in order. Null when none is, and when it is no macro. */
export function runningMacro(a) {
  if (a?.type !== 'sequence') return null;
  const steps = a.steps.map(s => (isComplete(s) ? s : lastReady.get(s))).filter(Boolean);
  return steps.length ? bare({ ...a, steps }) : null;
}

/**
 * `~/…` typed for a path is wrong here, but in the settings file it stands for the home folder: read again, it would be
 * right, and run. With a space before it, it is kept as it was typed.
 */
const asTyped = s => (s.type === 'open' && s.target.startsWith('~') ? { ...s, target: ` ${s.target}` } : s);

/**
 * What is kept in the settings beside the action that runs (`pressDraft`, `longPressDraft`), as it is on screen: a macro
 * with steps still to be set, and anything with something from before to go back to. Else undefined.
 */
export function unfinished(a) {
  if (a?.type !== 'sequence') return a?.was?.length ? a : undefined;
  // Something wrong typed over what is right is not kept, as in a single action.
  const steps = a.steps.map(s => (isMistyped(s) && lastReady.get(s)) || asTyped(s));
  return steps.some(s => s.was?.length || !isComplete(s)) ? { ...a, steps } : undefined;
}

/** The action of one side of `b` as it is on screen: with what was there before under other kinds. */
export function savedForm(b, slot) {
  const draft = b[`${slot}Draft`];
  return draft && sameAction(bare(draft), b[slot]) ? draft : b[slot];
}

/** `b` for another place: steps still to be set go with it, what was there before under other kinds does not. */
export function forElsewhere(b) {
  const copy = structuredClone(b);
  for (const field of ['pressDraft', 'longPressDraft']) {
    const left = copy[field] && unfinished(bare(copy[field]));
    if (left) copy[field] = left;
    else delete copy[field];
  }
  return copy;
}

/** What the app leaves out when it saves, because it is what stands for nothing there (`Action` in src-tauri/src/config.rs). */
const LEFT_OUT = { mouse: { at: 'point', button: 'left', clicks: 1 }, music: { kind: 'track' } };
/** The same for an action as it is here and as it came back from the app: without what is empty or left out, in one order. */
const actionKey = action => JSON.stringify(action ?? null, (_, v) => (v && typeof v === 'object' && !Array.isArray(v)
  ? Object.fromEntries(Object.entries(v)
    .filter(([k, x]) => x != null && x !== false && x !== '' && !(Array.isArray(x) && !x.length) && LEFT_OUT[v.type]?.[k] !== x)
    .sort(([a], [b]) => (a < b ? -1 : 1)))
  : v));
export const sameAction = (a, b) => actionKey(a) === actionKey(b);

/** True when a cleaned binding carries no label, icon, image or action. */
export function isBindingEmpty(b) {
  if (!b) return true;
  return !b.label
    && !b.icon
    && !b.iconImage
    && !b.longLabel
    && !b.longIcon
    && !b.longIconImage
    && !b.press
    && !b.longPress
    && !b.pressDraft
    && !b.longPressDraft;
}

/**
 * Serializes async saves per queue key (or across multiple keys for swaps/paste/clear) so a second
 * edit always reads the updated binding after earlier saves finish. Also exposes `flushAll()` to
 * wait for every in-flight save before app exit.
 */
export function createBindingSaveQueue() {
  const chains = new Map();
  /** The last task that runs alone; everything after it waits for it. */
  let alone = Promise.resolve();
  function enqueue(queueKeyOrKeys, task) {
    const keys = Array.isArray(queueKeyOrKeys)
      ? [...new Set(queueKeyOrKeys.filter(Boolean))]
      : [queueKeyOrKeys];
    const prevs = keys.map(k => chains.get(k) ?? alone);
    const barrier = prevs.length === 1
      ? prevs[0].catch(() => {})
      : Promise.all(prevs.map(p => p.catch(() => {})));
    const next = barrier.then(task);
    const tracked = next.finally(() => {
      for (const k of keys) {
        if (chains.get(k) === tracked) chains.delete(k);
      }
    });
    for (const k of keys) chains.set(k, tracked);
    return next;
  }
  /** For a task that writes whole lists: after everything already waiting, and before everything that comes later. */
  enqueue.alone = task => {
    const next = Promise.all([alone, ...chains.values()].map(p => p.catch(() => {}))).then(task);
    const key = Symbol('alone');
    const tracked = next.finally(() => { chains.delete(key); }).catch(() => {});
    // Keys waiting now are behind it already; a later task on one of them must wait for it too.
    chains.clear();
    chains.set(key, tracked);
    alone = tracked;
    return next;
  };
  enqueue.hasPending = () => chains.size > 0;
  enqueue.flushAll = () => Promise.all([...new Set(chains.values())].map(p => p.catch(() => {})));
  return enqueue;
}

/**
 * Tracks per-key destructive mutations (clear / paste / swap) so stale inspector controls for
 * mutated keys cannot write back old values, while normal re-renders and edits on other keys
 * remain unaffected.
 */
export function createBindingMutationGuard() {
  const versions = new Map();
  const lockedCounts = new Map();
  const versionOf = scopeKey => versions.get(scopeKey) ?? 0;
  const beginMutation = scopeKeyOrKeys => {
    const keys = Array.isArray(scopeKeyOrKeys)
      ? [...new Set(scopeKeyOrKeys.filter(Boolean))]
      : [scopeKeyOrKeys].filter(Boolean);
    for (const k of keys) {
      versions.set(k, versionOf(k) + 1);
      lockedCounts.set(k, (lockedCounts.get(k) ?? 0) + 1);
    }
    let ended = false;
    return () => {
      if (ended) return;
      ended = true;
      for (const k of keys) {
        const next = (lockedCounts.get(k) ?? 0) - 1;
        if (next > 0) lockedCounts.set(k, next);
        else lockedCounts.delete(k);
      }
    };
  };
  const canSave = (scopeKey, capturedVersion) =>
    !lockedCounts.has(scopeKey) && versionOf(scopeKey) === capturedVersion;
  return { versionOf, beginMutation, canSave };
}

/**
 * Resolves an action update (`action | (prev) => next`) against the unsaved draft when present,
 * falling back to the latest saved action so rapid edits preserve earlier saves while completing
 * a draft never drops unsaved intermediate steps or type-change edits.
 */
export function applyActionUpdate(actionOrUpdater, savedAction, draftAction = undefined) {
  if (typeof actionOrUpdater !== 'function') return actionOrUpdater ?? undefined;
  const base = draftAction ?? savedAction;
  return actionOrUpdater(base) ?? undefined;
}

/** The drafts that were completed and saved: an update that was made on one goes on what is saved now. */
const savedDrafts = new WeakSet();
export const draftSaved = draft => { if (draft) savedDrafts.add(draft); };

/**
 * `saved => action to save` for an update made on `draft`. It can be asked again when it could not be written: it gives
 * the same action as long as the same is saved, whatever is on screen by then, and else only makes its change to that.
 */
export function actionToSave(update, draft) {
  let first = null;
  return saved => {
    if (first && sameAction(first.saved, saved)) return first.made;
    const made = applyActionUpdate(update, saved, first || savedDrafts.has(draft) ? undefined : draft);
    first ??= { saved, made };
    return made;
  };
}

/**
 * What macros are on their way to the file as, by profile, button and side. Until one is there, what is saved is older
 * than what the user made: the panel is drawn from this, and the next edit goes on it.
 */
export function createMacrosOnTheWay() {
  const all = new Map();
  return {
    /**
     * `over`: the draft it was made from, which it hides; null when the draft is the newer one, with steps this leaves out.
     * Returns what to call once it is written, or could not be.
     */
    set(slot, action, over) {
      const mine = { action, over };
      all.set(slot, mine);
      return () => { if (all.get(slot) === mine) all.delete(slot); };
    },
    /** The action the slot has, or is about to have. */
    current(slot, saved) {
      const mine = all.get(slot);
      return (mine ? mine.action : saved) ?? null;
    },
    /** What the panel shows. `isSaved`: the draft is only what is saved, and so older than what is on its way. */
    shown(slot, draft, saved, isSaved = false) {
      const mine = all.get(slot);
      if (mine && (!draft || isSaved || draft === mine.over)) return mine.action;
      return draft ?? saved ?? null;
    },
  };
}

/** Marks an update that sets one thing of an action without looking at what was there. */
export const setting = (what, update) => Object.assign(update, { sets: what });

/** Everything a long press keeps in a binding. */
export const LONG_FIELDS = ['longPress', 'longPressDraft', 'longLabel', 'longIcon', 'longIconImage', 'longHighlight', 'longHighlightStart', 'longHighlightEnd'];

/** A knob direction's binding key; a knob has one line per direction, a small icon at its start. */
export const isKnobKey = key => /:(cw|ccw)$/.test(key);

/** Icon drawn on a control in place of the action's name while it has no title, icon or image of its own. */
export function untitledIcon(action, label, icon, iconImage) {
  return action?.type === 'memo' && !label && !icon && !iconImage ? 'floating-window' : null;
}

/** Short text for the control on the drawing. */
export function actionText(a) {
  if (!a) return '';
  switch (a.type) {
    case 'key': return shortcutText(a);
    case 'menu': return a.path[a.path.length - 1] ?? '';
    case 'mouse': {
      const base = a.clicks > 1
        ? { right: tr('右ダブルクリック'), middle: tr('中ダブルクリック') }[a.button] ?? tr('ダブルクリック')
        : { right: tr('右クリック'), middle: tr('中クリック') }[a.button] ?? tr('クリック');
      return a.at === 'cursor' ? tr`その場で${base}` : base;
    }
    case 'text': return a.text.replace(/\s+/g, ' ');
    case 'open': return openName(a.target);
    case 'url': return urlHostName(a.url);
    case 'memo': return tr('フロートメモ');
    case 'wip': return tr('WIP画像');
    case 'media': return ALL_MEDIA_KEYS.find(k => k.id === a.key)?.name ?? '';
    case 'music': return `♪ ${a.name || (a.service === 'spotify' ? 'Spotify' : '')}`.trim();
    case 'sound': { const s = soundById(a.id); return s?.song ? `♪ ${s.name}` : s?.name ?? ''; }
    case 'wait': return tr`${a.ms / 1000}秒待機`;
    case 'sequence': return tr`マクロ ${a.steps.length}`;
    default: return '';
  }
}

/** "TextEdit" for /Applications/TextEdit.app, "memo.txt" for a file path. */
export function openName(target) {
  const last = target.replace(/[\\/]+$/, '').split(/[\\/]/).pop() ?? target;
  return last.replace(/\.app$/i, '');
}

const SPOTIFY_ID = /^[0-9A-Za-z]{22}$/;

/** `{ kind, id }` from a Spotify song, album or playlist link (`https://open.spotify.com/track/…`) or URI, or null. */
export function spotifyTarget(raw) {
  const s = String(raw ?? '').trim();
  const m = /^spotify:(track|album|playlist):([0-9A-Za-z]{22})$/.exec(s)
    ?? /^https:\/\/open\.spotify\.com\/(?:intl-[a-z-]+\/)?(track|album|playlist)\/([0-9A-Za-z]{22})(?:[/?#]|$)/i.exec(s);
  return m ? { kind: m[1].toLowerCase(), id: m[2] } : null;
}

/** What is shown under the field, whatever is wrong with the address. */
const URL_PROBLEM = tr('URLが正しくありません');
const URL_MAX_LEN = 2048;

/**
 * Validates an `Action::Url` value (mirrors `config.rs::validate_action_url`).
 * Returns `null` when valid, or an error message string when invalid.
 */
export function validateUrl(raw) {
  const s = typeof raw === 'string' ? raw : '';
  if (!s) return tr('URLを入力してください');
  if ([...s].length > URL_MAX_LEN) return tr`URLは${URL_MAX_LEN}文字までです`;
  if (/[\s\u0000-\u001F\u007F-\u009F]/.test(s)) return tr('URLに空白や制御文字は含められません');
  const m = /^https?:\/\//i.exec(s);
  if (!m) return tr('URLはhttp://またはhttps://で始めてください');
  const rest = s.slice(m[0].length);
  const authEnd = rest.search(/[/?#]/);
  const authority = authEnd === -1 ? rest : rest.slice(0, authEnd);
  if (!authority) return tr('URLのホスト名が空です');
  if (authority.includes('@')) return tr('URLにユーザー名やパスワードは含められません');
  if (authority.startsWith('[')) {
    const close = authority.indexOf(']');
    if (close <= 1) return tr('URLのホスト名が正しくありません');
    const ipv6 = authority.slice(1, close);
    if (ipv6.includes('[') || ipv6.includes(']')) return tr('URLのホスト名が正しくありません');
    const tail = authority.slice(close + 1);
    if (tail) {
      if (!/^:\d+$/.test(tail) || Number(tail.slice(1)) > 65535) return tr('URLのポート番号が正しくありません');
    }
  } else {
    const colon = authority.indexOf(':');
    const host = colon === -1 ? authority : authority.slice(0, colon);
    const port = colon === -1 ? null : authority.slice(colon + 1);
    if (!host || /[[\]\\:]/.test(host) || /^\.+$/.test(host)) return tr('URLのホスト名が正しくありません');
    if (port !== null && (!/^\d+$/.test(port) || Number(port) > 65535)) return tr('URLのポート番号が正しくありません');
  }
  return null;
}

/** Extracts the site host name for display when no label is set (`www.` stripped, fallback `'URL'`). */
export function urlHostName(raw) {
  const s = String(raw ?? '').trim();
  if (!s) return 'URL';
  try {
    const u = new URL(s);
    if ((u.protocol === 'http:' || u.protocol === 'https:') && u.hostname) {
      return u.hostname.replace(/^www\./i, '') || 'URL';
    }
  } catch {
    // fall through
  }
  return 'URL';
}

const el = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
};

export const ICON_CLOSE = '<svg viewBox="0 0 24 24" width="18" height="18"><path d="M6.4 5 12 10.6 17.6 5 19 6.4 13.4 12 19 17.6 17.6 19 12 13.4 6.4 19 5 17.6 10.6 12 5 6.4z"/></svg>';

export function iconButton(svg, title, onClick) {
  const b = el('button', 'icon-small');
  b.innerHTML = svg;
  b.title = title;
  b.setAttribute('aria-label', title);
  b.addEventListener('click', onClick);
  return b;
}

let countdownBox = null;
let countdownHideTimer = null;
let countdownBusy = false;
let countdownController = null;
let lastRecordedUntil = 0;

/** Cancels any active countdown ("試す" or mouse position recording). True when one was running. */
export function cancelCountdown() {
  if (!countdownController) return false;
  countdownController.abort();
  countdownController = null;
  hideCountdown();
  return true;
}

function sleepAbortable(ms, signal) {
  return new Promise(resolve => {
    if (signal?.aborted) { resolve(); return; }
    const id = setTimeout(() => {
      signal?.removeEventListener('abort', onAbort);
      resolve();
    }, ms);
    const onAbort = () => {
      clearTimeout(id);
      resolve();
    };
    signal?.addEventListener('abort', onAbort, { once: true });
  });
}

function showCountdown(numText, subText) {
  clearTimeout(countdownHideTimer);
  if (!countdownBox) {
    countdownBox = el('div', 'countdown-badge');
    countdownBox.setAttribute('aria-live', 'polite');
    countdownBox.append(el('div', 'countdown-num'), el('div', 'countdown-sub'));
    document.body.append(countdownBox);
  }
  const numEl = countdownBox.querySelector('.countdown-num');
  const subEl = countdownBox.querySelector('.countdown-sub');
  numEl.textContent = numText;
  numEl.classList.toggle('done', String(numText).length > 2);
  subEl.textContent = subText ?? '';
  countdownBox.hidden = false;
}

function finishCountdown(doneText, subText, holdMs = 750) {
  showCountdown(doneText, subText);
  countdownHideTimer = setTimeout(() => {
    if (countdownBox) countdownBox.hidden = true;
  }, holdMs);
}

function hideCountdown() {
  clearTimeout(countdownHideTimer);
  if (countdownBox) countdownBox.hidden = true;
}

/**
 * ctx: {
 *   onChange(action|null)   save (only called with complete actions or null),
 *   onDraft(action, emptied) keep an incomplete action on screen; `emptied`: the user took out what it does,
 *   removing(fn)            optional: runs `fn`, and what it saves can be taken back (the × of a part, a STEP that is moved),
 *   allowHold, toast(msg), backend {mousePosition(), showMain(), tryAction(a, delay)},
 *   recording: {get(), set(ctrl|null)}
 * }
 */
export function actionBody(action, ctx, { inSequence = false } = {}) {
  const box = el('div', 'action-body');
  let latest = action; // with the edits made here since it was drawn, saved or not
  ctx = { removing: fn => fn(), ...ctx, latest: () => latest };
  const commit = nextOrUpdater => {
    if (typeof nextOrUpdater === 'function') {
      const update = nextOrUpdater;
      nextOrUpdater = Object.assign(prev => withWas(prev, update(prev)), update);
      const preview = changedAction(latest, nextOrUpdater(latest));
      latest = preview;
      // A macro is saved as it is on screen: a change to its rows by their place could hit another one later.
      if (isComplete(preview)) ctx.onChange(preview?.type === 'sequence' ? preview : nextOrUpdater);
      else ctx.onDraft(preview, isEmptied(preview));
      return;
    }
    nextOrUpdater = withWas(latest, nextOrUpdater);
    latest = nextOrUpdater;
    if (isComplete(nextOrUpdater)) ctx.onChange(nextOrUpdater);
    else ctx.onDraft(nextOrUpdater, isEmptied(nextOrUpdater));
  };

  if (action.type === 'key') box.append(...keyEditor(action, commit, ctx, inSequence));
  if (action.type === 'menu') box.append(...menuEditor(action, commit, ctx, inSequence));
  if (action.type === 'mouse') box.append(...mouseEditor(action, commit, ctx, inSequence));
  if (action.type === 'text') box.append(...textEditor(action, commit, ctx));
  if (action.type === 'open' || action.type === 'url') box.append(openKindChips(action, ctx));
  if (action.type === 'open') box.append(...openEditor(action, commit, ctx));
  if (action.type === 'url') box.append(...urlEditor(action, commit, ctx));
  if (['music', 'media', 'sound'].includes(action.type) && !ctx.isKnob) box.append(soundKindChips(action, ctx));
  if (['music', 'media', 'sound'].includes(action.type)) {
    const nest = el('div', 'sound-nest');
    nest.append(...(action.type === 'sound' ? soundEditor : isVolume(action) ? volumeEditor : musicEditor)(action, commit, ctx));
    box.append(nest);
  }
  if (['memo', 'wip'].includes(action.type) || (['open', 'url'].includes(action.type) && !inSequence)) box.append(tryButton(action, ctx));
  if (action.type === 'wait') box.append(...waitEditor(action, commit));
  if (action.type === 'sequence') box.append(...sequenceEditor(action, commit, ctx));
  return box;
}

function keyEditor(action, commit, ctx, inSequence) {
  const out = [];
  const row = el('div', 'action-row');
  const has = !!action.key;
  const rec = el('button', 'shortcut' + (has ? '' : ' empty'), has ? shortcutText(action) : tr('クリックしてキーを押す'));
  rec.title = tr('クリックしてから、設定するキーを押します。修飾キーのみも設定することができます');
  const resetRecLabel = () => {
    rec.classList.remove('recording');
    rec.textContent = has ? shortcutText(action) : tr('クリックしてキーを押す');
  };
  rec.addEventListener('click', async () => {
    if (ctx.recording.get()) { ctx.recording.get().abort(); return; }
    const ctrl = new AbortController();
    ctx.recording.set(ctrl);
    rec.classList.add('recording');
    rec.textContent = tr('キーを押してください…');
    try {
      const got = await recordShortcut(ctrl.signal);
      if (ctrl.signal.aborted || !got) {
        resetRecLabel();
        return;
      }
      commit(setting('shortcut', prev => ({ ...(prev?.type === 'key' ? prev : action), key: got.key, mods: got.mods })));
    } catch (e) {
      resetRecLabel();
      if (!ctrl.signal.aborted) ctx.toast(e.message);
    } finally {
      if (ctx.recording.get() === ctrl) ctx.recording.set(null);
    }
  });
  row.append(rec);
  out.push(row);
  if (has) {
    const chips = el('div', 'chips mod-chips');
    // A shortcut of modifiers only keeps the last one as its key: that one is on as well.
    const KEY_OF_MOD = { ctrl: 'ControlLeft', alt: 'AltLeft', shift: 'ShiftLeft', cmd: 'MetaLeft' };
    for (const m of modifierChips()) {
      const on = action.mods?.includes(m.id) || action.key === KEY_OF_MOD[m.id];
      const text = modifierChipLabel(m);
      const mark = text.startsWith(`${m.symbol} `) ? m.symbol : '';
      const chip = el('button', 'chip-filter mod-chip' + (on ? ' on' : ''), mark ? text.slice(mark.length + 1) : text);
      if (mark) chip.setAttribute('data-mark', mark);
      chip.addEventListener('click', () => {
        commit(prev => {
          const cur = prev?.type === 'key' ? prev : action;
          const curMods = cur.mods ?? [];
          if (cur.key === KEY_OF_MOD[m.id]) {
            // Turning off the modifier that is the key: another modifier takes its place, or none is left.
            const [next, ...rest] = curMods;
            return next ? { ...cur, key: KEY_OF_MOD[next], mods: rest } : { ...cur, key: '', mods: [] };
          }
          const hasMod = curMods.includes(m.id);
          const mods = hasMod ? curMods.filter(x => x !== m.id) : [...curMods, m.id];
          return { ...cur, mods };
        });
      });
      chips.append(chip);
    }
    out.push(chips);
  }
  if (has && !inSequence && ctx.allowHold) {
    const hold = el('label', 'check hold-check');
    hold.innerHTML = '<input type="checkbox"><span>' + tr('押している間入力し続ける') + '</span>';
    const cb = hold.querySelector('input');
    cb.checked = !!action.hold;
    cb.addEventListener('change', () => {
      const hold = cb.checked;
      commit(prev => ({ ...(prev?.type === 'key' ? prev : action), hold }));
    });
    out.push(hold);
  }
  return out;
}

/**
 * The song a "試す" started (12-21): { button, service, stop, playing, stopAsked }.
 * The next click anywhere but on a "試す" of a song stops it; a click while it is still starting
 * is kept and stops it once it plays.
 */
let triedMusic = null;
/** Plays and pauses go one after another, so a late pause cannot stop the song tried after it. */
let musicChain = Promise.resolve();
const inTurn = job => (musicChain = musicChain.catch(() => {}).then(job));
if (typeof document !== 'undefined') {
  document.addEventListener('pointerdown', e => {
    if (!triedMusic || e.target.closest?.('.try-music')) return;
    const t = triedMusic;
    triedMusic = null;
    t.stopAsked = true;
    if (t.playing) inTurn(t.stop);
  }, true);
}

/** Runs the "試す" of a song; see `triedMusic`. */
async function tryMusic(action, button, ctx, tryOpts) {
  const prev = triedMusic;
  const run = () => inTurn(() => ctx.backend.tryAction(action, 0, tryOpts));
  if (prev?.button === button && prev.playing) {
    // Pressed again: the button pauses it itself.
    triedMusic = null;
    await run();
    return;
  }
  if (prev?.playing && prev.service !== action.service) inTurn(prev.stop); // the other player would go on
  const toast = ctx.toast;
  const t = {
    button,
    service: action.service,
    playing: false,
    stopAsked: false,
    stop: () => Promise.resolve(ctx.backend.pauseMusic?.(action.service)).catch(e => toast(String(e))),
  };
  triedMusic = t;
  try {
    await run();
  } catch (e) {
    if (triedMusic === t) triedMusic = null;
    throw e;
  }
  t.playing = true;
  if (t.stopAsked) inTurn(t.stop);
}

function tryButton(drawn, ctx) {
  let action = drawn;
  if (!demoRuns(action)) return document.createComment('');
  const opens = ['memo', 'wip', 'open', 'url', 'sound'].includes(action.type);
  const immediate = true; // デモ: 前面に出すアプリが無いので待たない
  const b = el('button', 'link-btn' + (action.type === 'music' ? ' try-music' : action.type === 'sound' ? ' try-sound' : ''), tr('試す'));
  b.title = action.type === 'media' || opens
    ? tr('すぐに実行します')
    : action.type === 'music'
      ? tr('設定した曲をすぐに再生します。Pattyのウィンドウ内をクリックすると停止します')
    : immediate
      ? tr('対象アプリケーションを自動で前面に表示して、メニューを実行します')
      : tr('5秒後に実行します。その間に対象アプリケーションを前面に表示してください');
  b.disabled = !isComplete(action);
  const tryOpts = {
    isCommon: Boolean(ctx.isCommonProfile),
    profileApp: ctx.profileApp ?? null,
  };
  // A click goes to its point whatever is in front; everything else goes to the app in front.
  const startsWithClick = action.type === 'mouse' || (action.type === 'sequence' && action.steps?.[0]?.type === 'mouse');
  const countdownText = startsWithClick
    ? tr('アクションを実行します')
    : tr`${tryOpts.isCommon || !tryOpts.profileApp ? tr('Patty以外のアプリケーション') : tryOpts.profileApp}を\n前面に表示してください`;
  b.addEventListener('click', async () => {
    if (countdownBusy) return;
    // This click also ended the typing in a field: what was typed is newer than what was drawn.
    action = ctx.latest?.() ?? drawn;
    if (!isComplete(action)) return;
    const ctrl = new AbortController();
    countdownController = ctrl;
    countdownBusy = true;
    b.disabled = true;
    try {
      if (!immediate) {
        for (let n = 5; n > 0; n--) {
          b.textContent = `${n}…`;
          showCountdown(String(n), countdownText);
          await sleepAbortable(1000, ctrl.signal);
          if (ctrl.signal.aborted) return;
        }
        b.textContent = tr('試す');
        if (countdownController === ctrl) countdownController = null;
        finishCountdown(tr('実行'), actionText(action), 600);
      } else if (countdownController === ctrl) {
        countdownController = null;
      }
      if (action.type === 'sound' && ctx.sound) {
        // Heard as while choosing: the next click elsewhere, or turning 試聴 off, stops it (12-21).
        await ctx.sound.preview(action.id);
      } else if (action.type === 'music') {
        await tryMusic(action, b, ctx, tryOpts);
      } else {
        await ctx.backend.tryAction(action, 0, tryOpts);
      }
    } catch (e) {
      if (!ctrl.signal.aborted) {
        hideCountdown(); // "実行" would stay up for something that did not run
        ctx.toast(String(e));
      }
    } finally {
      if (countdownController === ctrl) countdownController = null;
      b.textContent = tr('試す');
      b.disabled = !isComplete(action);
      countdownBusy = false;
    }
  });
  return b;
}

/** Fills `node` with a menu path, the levels separated by a chevron. */
function withMenuPath(node, path) {
  path.forEach((name, i) => {
    if (i > 0) {
      const sep = el('span', 'menu-sep');
      sep.innerHTML = '<svg viewBox="0 0 8 14" width="6" height="10" aria-hidden="true"><path d="M1.5 1.5 6.5 7l-5 5.5" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/></svg>';
      node.append(sep);
    }
    node.append(el('span', null, name));
  });
  return node;
}

function menuEditor(action, commit, ctx, inSequence) {
  if (ctx.isMacos === false || ctx.isCommonProfile) {
    const msg = ctx.isMacos === false ? WINDOWS_MENU_MESSAGE : COMMON_MENU_MESSAGE;
    const out = [el('p', 'menu-picker-status error', msg)];
    if (action.path.length > 0) {
      out.push(withMenuPath(el('p', 'hint-small', tr('設定済み: ')), action.path));
    }
    return out;
  }

  const hasPath = action.path.length > 0;
  const startOpen = !hasPath;
  const targetAppKey = (ctx.profileApp ?? '').trim();
  const targetAppDisplay = (ctx.profileAppLabel ?? ctx.profileApp ?? '').trim();

  const summaryRow = el('div', 'action-row menu-picked-row');
  const chosenLabel = el(
    'span',
    'menu-picked' + (hasPath ? '' : ' empty'),
    hasPath ? '' : tr('メニュー項目を選択してください'),
  );
  if (hasPath) {
    withMenuPath(chosenLabel, action.path);
    chosenLabel.title = action.path.join(' > ');
  }
  const pickBtn = el('button', 'btn-tonal small-btn', startOpen ? tr('閉じる') : tr('変更…'));
  pickBtn.type = 'button';
  summaryRow.append(chosenLabel, pickBtn);

  const picker = el('div', 'menu-picker');
  picker.hidden = !startOpen;

  let currentTree = [];
  let loadSeq = 0;

  const topRow = el('div', 'menu-picker-bar');
  const appFixed = el('div', 'menu-app-fixed');
  const appIconEl = el('img', 'app-icon');
  appIconEl.alt = '';
  appIconEl.hidden = true;
  const appNameEl = el('span', 'menu-app-name', targetAppDisplay || tr('(対象アプリケーションなし)'));
  appFixed.append(appIconEl, appNameEl);

  const reloadBtn = iconButton(
    '<svg viewBox="0 0 24 24" width="18" height="18"><path d="M17.65 6.35A7.95 7.95 0 0 0 12 4a8 8 0 1 0 7.73 10h-2.08A6 6 0 1 1 12 6c1.66 0 3.14.69 4.22 1.78L13 11h7V4l-2.35 2.35z"/></svg>',
    tr('メニュー項目を再取得'),
    () => loadTargetAppMenus(),
  );
  reloadBtn.type = 'button';
  topRow.append(appFixed, reloadBtn);

  function setFixedAppIcon(iconUrl) {
    if (iconUrl) {
      appIconEl.src = iconUrl;
      appIconEl.hidden = false;
    } else {
      appIconEl.removeAttribute('src');
      appIconEl.hidden = true;
    }
  }

  const searchInput = el('input', 'text-input menu-search');
  searchInput.type = 'search';
  searchInput.placeholder = tr('メニュー項目を検索…');
  searchInput.setAttribute('aria-label', tr('メニュー項目を検索'));

  const statusBox = el('div', 'menu-picker-status');
  statusBox.hidden = true;
  const treeBox = el('div', 'menu-tree');

  picker.append(topRow, searchInput, statusBox, treeBox);

  function setStatus(text, isError = false) {
    statusBox.textContent = text;
    statusBox.classList.toggle('error', isError);
    statusBox.hidden = !text;
  }

  function selectPath(path) {
    picker.hidden = true;
    pickBtn.textContent = tr('変更…');
    commit({ ...action, path });
  }

  function renderTree() {
    treeBox.replaceChildren();
    if (!currentTree.length) return;
    const q = searchInput.value.trim().toLowerCase();
    const currentJoined = action.path.join(' > ');

    if (q) {
      const flat = [];
      const walk = (nodes, prefix, enabledSoFar) => {
        for (const n of nodes) {
          const path = [...prefix, n.title];
          const en = enabledSoFar && n.enabled !== false;
          if (n.children && n.children.length > 0) {
            walk(n.children, path, en);
          } else if (path.some(seg => seg.toLowerCase().includes(q))) {
            flat.push({ path, enabled: en });
          }
        }
      };
      walk(currentTree, [], true);
      if (!flat.length) {
        treeBox.append(el('p', 'menu-empty', tr('一致するメニュー項目がありません')));
        return;
      }
      for (const item of flat) {
        const joined = item.path.join(' > ');
        const btn = el(
          'button',
          'menu-leaf' + (!item.enabled ? ' is-disabled' : '') + (joined === currentJoined ? ' current' : ''),
        );
        withMenuPath(btn, item.path);
        btn.type = 'button';
        if (!item.enabled) btn.title = GRAYED_HINT;
        btn.addEventListener('click', () => selectPath(item.path));
        treeBox.append(btn);
      }
      return;
    }

    const buildNode = (node, prefix, enabledSoFar) => {
      const path = [...prefix, node.title];
      const en = enabledSoFar && node.enabled !== false;
      if (node.children && node.children.length > 0) {
        const det = el('details', 'menu-branch' + (!en ? ' is-disabled' : ''));
        if (action.path.length > prefix.length && action.path[prefix.length] === node.title) {
          det.open = true;
        }
        const sum = el('summary', 'menu-branch-title', node.title);
        det.append(sum);
        const list = el('div', 'menu-branch-children');
        for (const child of node.children) {
          list.append(buildNode(child, path, en));
        }
        det.append(list);
        return det;
      }
      const joined = path.join(' > ');
      const btn = el(
        'button',
        'menu-leaf' + (!en ? ' is-disabled' : '') + (joined === currentJoined ? ' current' : ''),
        node.title,
      );
      btn.type = 'button';
      if (!en) btn.title = GRAYED_HINT;
      btn.addEventListener('click', () => selectPath(path));
      return btn;
    };

    for (const root of currentTree) {
      treeBox.append(buildNode(root, [], true));
    }
  }

  async function loadTargetAppMenus() {
    const seq = ++loadSeq;
    reloadBtn.disabled = true;
    currentTree = [];
    treeBox.replaceChildren();
    if (!targetAppKey) {
      setStatus(tr('対象アプリケーションが見つかりません'), true);
      reloadBtn.disabled = false;
      return;
    }
    setStatus(tr('メニューを読み込み中…'));
    try {
      if (!ctx.backend?.runningApps) {
        throw new Error(tr('この環境ではメニューの一覧取得に対応していません'));
      }
      const apps = await ctx.backend.runningApps();
      if (seq !== loadSeq) return;
      const list = Array.isArray(apps) ? apps : [];
      const targetNorm = normalizeAppId(targetAppKey);
      const targetApp = list.find(a => normalizeAppId(a.name) === targetNorm) ?? null;
      if (!targetApp) {
        if (ctx.backend?.appIcon) {
          const fallbackIcon = await ctx.backend.appIcon(targetAppKey).catch(() => null);
          if (seq === loadSeq) setFixedAppIcon(fallbackIcon);
        }
        setStatus(tr`${targetAppDisplay || targetAppKey}を起動してから、メニュー項目を再取得してください`);
        return;
      }
      appNameEl.textContent = targetApp.label || targetAppDisplay || targetApp.name;
      setFixedAppIcon(targetApp.icon);
      const tree = await ctx.backend.appMenus(Number(targetApp.pid));
      if (seq !== loadSeq) return;
      currentTree = Array.isArray(tree) ? tree : [];
      setStatus('');
      renderTree();
    } catch (e) {
      if (seq !== loadSeq) return;
      setStatus(String(e), true);
    } finally {
      if (seq === loadSeq) reloadBtn.disabled = false;
    }
  }

  searchInput.addEventListener('input', () => renderTree());

  pickBtn.addEventListener('click', () => {
    const opening = picker.hidden;
    picker.hidden = !opening;
    pickBtn.textContent = opening ? tr('閉じる') : (hasPath ? tr('変更…') : tr('選択…'));
    if (opening) loadTargetAppMenus();
  });

  if (startOpen) {
    loadTargetAppMenus();
  }

  const out = [summaryRow, picker];
  if (!inSequence) out.push(tryButton(action, ctx));
  return out;
}

const MOUSE_BUTTONS = [
  { id: 'left', short: tr('左'), name: tr('左クリック'), fill: '<path d="M12 2.5v8H5.5V9A6.5 6.5 0 0 1 12 2.5Z" fill="#F2601F"/>', lines: '<path d="M5.5 10.5h13M12 2.5v8"/>' },
  { id: 'middle', short: tr('中'), name: tr('中クリック'), fill: '<rect x="10" y="4.8" width="4" height="6.4" rx="2" fill="#F2601F"/>', lines: '' },
  { id: 'right', short: tr('右'), name: tr('右クリック'), fill: '<path d="M12 2.5v8h6.5V9A6.5 6.5 0 0 0 12 2.5Z" fill="#F2601F"/>', lines: '<path d="M5.5 10.5h13M12 2.5v8"/>' },
];

/** A mouse with the pressed button filled in the accent colour. */
const mouseIcon = b => `<svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true">${b.fill}<g fill="none" stroke="currentColor" stroke-width="1.6"><rect x="5.5" y="2.5" width="13" height="19" rx="6.5"/>${b.lines}</g></svg>`;

function checkField(text, checked, onToggle) {
  const label = el('label', 'check');
  label.innerHTML = `<input type="checkbox"><span>${text}</span>`;
  const cb = label.querySelector('input');
  cb.checked = checked;
  cb.addEventListener('change', () => onToggle(cb.checked));
  return label;
}

/** Clicks where the pointer is, unless a position was set; × on the position goes back to that. */
function mouseEditor(action, commit, ctx, inSequence) {
  const out = [];
  const patch = fields => commit(prev => ({ ...(prev?.type === 'mouse' ? prev : action), ...fields }));
  // A position goes with the display it was recorded on (B-03), and leaves with it.
  const place = (fields, display) => commit(prev => {
    const { display: _, ...rest } = prev?.type === 'mouse' ? prev : action;
    return { ...rest, ...fields, ...(display ? { display } : {}) };
  });

  const buttons = el('div', 'mouse-buttons');
  buttons.setAttribute('role', 'group');
  for (const b of MOUSE_BUTTONS) {
    const on = action.button === b.id;
    const c = el('button', 'mouse-button' + (on ? ' on' : ''));
    c.type = 'button';
    c.innerHTML = mouseIcon(b);
    c.append(el('span', null, b.short));
    c.title = b.name;
    c.setAttribute('aria-label', b.name);
    c.setAttribute('aria-pressed', String(on));
    c.addEventListener('click', () => patch({ button: b.id }));
    buttons.append(c);
  }
  out.push(buttons);
  out.push(checkField(tr('ダブルクリック'), action.clicks > 1, on => patch({ clicks: on ? 2 : 1 })));

  const hasPos = action.at !== 'cursor' && Number.isFinite(action.x) && Number.isFinite(action.y);
  const recLabel = hasPos ? tr('設定し直す') : tr('クリックする位置を設定');
  const pos = el('div', 'action-row');
  if (hasPos) {
    const justRecorded = Date.now() < lastRecordedUntil;
    const where = el('span', 'mouse-pos' + (justRecorded ? ' just-recorded' : ''), `x ${Math.round(action.x)} / y ${Math.round(action.y)}`);
    if (justRecorded) {
      setTimeout(() => where.classList.remove('just-recorded'), Math.max(0, lastRecordedUntil - Date.now()));
    }
    pos.append(where, iconButton(ICON_CLOSE, tr('クリックする位置をクリア'), () => ctx.removing(() => place({ at: 'cursor', x: null, y: null }))));
  }
  const rec = el('button', 'btn-tonal small-btn', recLabel);
  rec.title = tr('クリックしてから5秒以内に、記録したい位置にカーソルを移動してください');
  rec.addEventListener('click', async () => {
    if (countdownBusy) return;
    const ctrl = new AbortController();
    countdownController = ctrl;
    countdownBusy = true;
    rec.disabled = true;
    try {
      for (let n = 5; n > 0; n--) {
        rec.textContent = tr`${n}秒後に設定…`;
        showCountdown(String(n), tr('クリックする位置を設定します'));
        await sleepAbortable(1000, ctrl.signal);
        if (ctrl.signal.aborted) return;
      }
      const { x, y, display } = await ctx.backend.mousePosition();
      if (ctrl.signal.aborted) return;
      if (countdownController === ctrl) countdownController = null;
      const coordText = `x ${Math.round(x)} / y ${Math.round(y)}`;
      lastRecordedUntil = Date.now() + 1400;
      finishCountdown(coordText, tr('設定しました'), 900);
      place({ at: 'point', x, y }, display);
      // The app to click in was brought to the front meanwhile: Patty comes back to show what was recorded.
      ctx.backend.showMain?.().catch(e => console.error(e));
    } catch (e) {
      if (!ctrl.signal.aborted) {
        hideCountdown();
        ctx.toast(String(e));
      }
    } finally {
      if (countdownController === ctrl) countdownController = null;
      rec.disabled = false;
      rec.textContent = recLabel;
      countdownBusy = false;
    }
  });
  pos.append(rec);
  out.push(pos);
  if (!inSequence) out.push(tryButton(action, ctx));
  return out;
}

const CAUTION_MARK = '<svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path class="caution-sign" d="M12 4 21.5 20h-19Z"/><path class="caution-bang" d="M12 10v4.6M12 17.6v.01"/></svg>';
const NOTICE_MARK = '<svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><circle class="caution-sign" cx="12" cy="12" r="9"/><path class="caution-bang" d="M12 7v6.2M12 16.8v.01"/></svg>';
/** The mark and a few words: for what is still missing or wrong, or with another `mark` for what was done. */
function cautionNote(tag, cls, text, mark = CAUTION_MARK) {
  const note = el(tag, 'caution' + (cls ? ` ${cls}` : ''));
  note.innerHTML = mark;
  note.append(el('span', 'caution-text', text));
  return note;
}

/** Runs `fn` once no pointer is down: what moves between the press and the release makes the click miss. */
let pressed = false;
const afterPresses = [];
if (typeof document !== 'undefined') {
  document.addEventListener('pointerdown', () => { pressed = true; }, true);
  for (const type of ['pointerup', 'pointercancel']) {
    document.addEventListener(type, () => setTimeout(() => {
      pressed = false;
      for (const fn of afterPresses.splice(0)) fn();
    }), true);
  }
}
const afterPress = fn => { if (pressed) afterPresses.push(fn); else fn(); };

let problemNotes = 0;
/**
 * Why a field is red, in a line under it. `live`: it comes and goes while typing. Otherwise it comes
 * after the click that left the field, and `show(false)` keeps its place, so nothing moves while typing.
 * `show(true, why)` changes the line.
 */
function problemNote(input, text, { wrong = false, live = false } = {}) {
  const note = cautionNote('p', 'field-problem', text);
  note.id = `field-problem-${++problemNotes}`;
  note.hidden = !wrong;
  let isWrong = wrong;
  const show = (on, why = null) => {
    isWrong = on;
    if (why) note.querySelector('.caution-text').textContent = why;
    input.classList.toggle('is-invalid', on);
    if (live) note.hidden = !on;
    else {
      note.classList.toggle('is-off', !on);
      if (on) afterPress(() => { if (isWrong) note.hidden = false; });
    }
    input.setAttribute('aria-invalid', String(on));
    if (on) input.setAttribute('aria-describedby', note.id);
    else input.removeAttribute('aria-describedby');
  };
  show(wrong);
  return { note, show };
}

function textEditor(action, commit, ctx) {
  const area = el('textarea', 'text-input');
  area.rows = 3;
  area.value = action.text;
  area.setAttribute('aria-label', tr('入力するテキスト'));

  const problem = problemNote(area, TEXT_PROBLEM, { live: true });
  const preview = el('p', 'text-preview');
  const updatePreview = () => {
    const val = area.value;
    problem.show(textProblem(val) !== null);
    if (hasDateTimeToken(val)) {
      preview.hidden = false;
      preview.textContent = tr`入力イメージ: ${expandTextTemplate(val)}`;
    } else {
      preview.hidden = true;
      preview.textContent = '';
    }
  };
  updatePreview();

  area.addEventListener('input', updatePreview);
  const save = () => {
    const text = area.value;
    commit(setting('text', prev => ({ ...(prev?.type === 'text' ? prev : action), text })));
  };
  area.addEventListener('change', save);

  const insertWrap = el('div', 'text-insert-wrap');
  const toggleBtn = el('button', 'btn-tonal small-btn text-insert-btn', tr('+日時入力 ▾'));
  toggleBtn.type = 'button';
  toggleBtn.setAttribute('aria-expanded', 'false');

  const menu = el('div', 'text-token-menu');
  menu.hidden = true;

  const insertToken = token => {
    const start = area.selectionStart ?? area.value.length;
    const end = area.selectionEnd ?? area.value.length;
    area.value = area.value.slice(0, start) + token + area.value.slice(end);
    area.setSelectionRange?.(start + token.length, start + token.length);
    menu.hidden = true;
    toggleBtn.setAttribute('aria-expanded', 'false');
    area.dispatchEvent(new Event('input', { bubbles: true }));
    save();
  };

  const exampleSpans = [];
  TEXT_TOKEN_PRESETS.forEach(item => {
    const opt = el('button', 'text-token-option');
    opt.type = 'button';
    opt.title = item.token;
    const label = el('span', 'text-token-label', item.label);
    const example = el('span', 'text-token-example', '');
    exampleSpans.push([example, item.token]);
    opt.append(label, example);
    opt.addEventListener('click', () => insertToken(item.token));
    menu.append(opt);
  });

  const partsRow = el('div', 'text-token-parts');
  for (const part of TEXT_TOKEN_PARTS) {
    const btn = el('button', 'text-token-part', part.label);
    btn.type = 'button';
    btn.title = part.token;
    btn.addEventListener('click', () => insertToken(part.token));
    partsRow.append(btn);
  }
  menu.append(partsRow);

  const closeMenu = () => {
    if (menu.hidden) return;
    menu.hidden = true;
    toggleBtn.setAttribute('aria-expanded', 'false');
  };

  toggleBtn.addEventListener('click', e => {
    e.stopPropagation();
    const opening = menu.hidden;
    if (opening) {
      const now = new Date();
      for (const [span, token] of exampleSpans) {
        span.textContent = expandTextTemplate(token, now);
      }
      menu.hidden = false;
      toggleBtn.setAttribute('aria-expanded', 'true');
      const onDocClick = ev => {
        if (!menu.isConnected || !insertWrap.contains(ev.target)) {
          closeMenu();
          document.removeEventListener('click', onDocClick);
        }
      };
      document.addEventListener('click', onDocClick);
    } else {
      closeMenu();
    }
  });

  const hintRow = el('div', 'text-hint-row');
  hintRow.append(toggleBtn);
  insertWrap.append(hintRow, menu);
  // The field keeps the focus: leaving it saves and draws all this again, without the menu and the place to insert.
  insertWrap.addEventListener('mousedown', e => e.preventDefault());

  return [area, problem.note, insertWrap, preview];
}

const groupOf = type => TYPE_GROUP[type] ?? type;
/** Whether both are set under the same type's chip: a file and a URL are. */
export const sameGroup = (a, b) => !!a && !!b && groupOf(a.type) === groupOf(b.type);
function kindOf(a) {
  switch (a.type) {
    case 'open': return a.folder ? 'folder' : 'file';
    case 'music': return a.service;
    case 'media': return isVolume(a) ? 'volume' : 'media';
    default: return a.type;
  }
}

/**
 * What is on screen once another kind is chosen in place of `left`. Only what is on screen runs, so `left` stops; it goes
 * along in `was`, one of each kind and the latest last, and is back once its kind is chosen again: the latest that `fits`,
 * or else `blank`. It stays there until the action is cleared, also when what was chosen has been set.
 */
export function chooseKind(left, blank, fits = a => kindOf(a) === kindOf(blank)) {
  const { was = [], ...mine } = left;
  const others = was.filter(a => kindOf(a) !== kindOf(left));
  const seen = isMistyped(left) ? bare(lastReady.get(left) ?? mine) : mine;
  // A click where the cursor is and the first wait are there without being set.
  const asGiven = ['mouse', 'wait'].includes(seen.type) && sameAction(seen, blankAction(seen.type));
  const isSet = isComplete(seen) && !asGiven;
  const all = isSet ? [...others, seen] : others;
  const back = [...all].reverse().find(fits);
  const rest = all.filter(a => a !== back);
  return { ...(back ?? blank), ...(rest.length && { was: rest }) };
}

/** `next`, just set in place of `prev`, with what there is to go back to. */
function withWas(prev, next) {
  if (!prev || !next || next.type === 'sequence') return next;
  const kept = kindOf(prev) === kindOf(next) ? prev.was : chooseKind(prev, next, () => false).was;
  const was = (kept ?? []).filter(a => kindOf(a) !== kindOf(next));
  const { was: _, ...rest } = next;
  return was.length ? { ...rest, was } : rest;
}

/** Puts what `chooseKind` gave on screen, in place of what was there. */
function show(next, ctx) {
  if (isComplete(next)) ctx.onChange(next);
  else ctx.onDraft(next, true);
}

/** アプリケーション・ファイル / フォルダ / URL, all under 「開く」. */
function openKindChips(action, ctx) {
  const current = kindOf(action);
  const row = el('div', 'chips open-kinds');
  for (const k of OPEN_KINDS) {
    const on = k.id === current;
    const b = el('button', 'chip-filter' + (on ? ' on' : ''), k.name);
    const mark = el('span', 'open-mark');
    mark.innerHTML = k.icon;
    b.prepend(mark);
    b.type = 'button';
    b.setAttribute('aria-pressed', String(on));
    b.addEventListener('click', () => {
      if (on) return;
      show(chooseKind(ctx.latest(), k.blank), ctx);
    });
    row.append(b);
  }
  return row;
}

function openEditor(action, commit, ctx) {
  const row = el('div', 'action-row');
  const target = action.target.trim();
  const name = el('span', 'open-name' + (target ? '' : ' empty'), target ? openName(target) : tr('未選択'));
  name.title = target;
  const pick = el('button', 'btn-tonal small-btn', tr('選択…'));
  pick.addEventListener('click', async () => {
    try {
      const path = await ctx.backend.pickPath(!!action.folder);
      if (path) commit(setting('target', prev => ({ ...(prev?.type === 'open' ? prev : action), target: path })));
    } catch (e) {
      ctx.toast(String(e));
    }
  });
  row.append(name, pick);
  const input = el('input', 'text-input path');
  input.type = 'text';
  input.value = target;
  input.setAttribute('aria-label', action.folder ? tr('開くフォルダの場所') : tr('開くアプリケーションかファイルの場所'));
  const why = value => (value ? targetProblem(value) : null);
  const problem = problemNote(input, why(target) ?? '', { wrong: why(target) !== null });
  const check = () => { const wrong = why(input.value.trim()); problem.show(wrong !== null, wrong); };
  const fixed = cautionNote('p', 'field-fixed', tr('正しいパスに修正しました'), NOTICE_MARK);
  const showFixed = () => { fixed.hidden = input.value !== putRight; };
  showFixed();
  const save = () => {
    const typed = input.value.trim();
    const path = fromHome(typed);
    if (path) {
      input.value = path;
      putRight = path;
    }
    check();
    commit(setting('target', prev => ({ ...(prev?.type === 'open' ? prev : action), target: path ?? typed })));
    if (path) afterPress(showFixed);
  };
  // As with an address: a place is wrong until it is nearly complete.
  input.addEventListener('input', () => {
    problem.show(false);
    forgetPutRight();
    showFixed();
  });
  // One typed before it was put right is there again without a change.
  input.addEventListener('blur', () => { if (fromHome(input.value.trim())) save(); else check(); });
  input.addEventListener('change', save);
  input.addEventListener('keydown', e => { if (e.key === 'Enter' && !isImeKey(e)) input.blur(); });
  return [row, input, problem.note, fixed];
}

function urlEditor(action, commit, ctx) {
  const input = el('input', 'text-input path');
  input.type = 'text';
  input.placeholder = 'https://';
  input.value = action.url ?? '';
  input.title = action.url ?? '';
  input.setAttribute('aria-label', tr('開くURL'));
  const isWrong = url => url !== '' && validateUrl(url) !== null;
  const problem = problemNote(input, URL_PROBLEM, { wrong: isWrong(action.url ?? '') });
  // Not while it is typed: every address is wrong until it is nearly complete.
  input.addEventListener('input', () => {
    input.title = input.value.trim();
    problem.show(false);
  });
  // Also when what was typed is back to what it was, which is no change.
  input.addEventListener('blur', () => problem.show(isWrong(input.value.trim())));
  input.addEventListener('change', () => {
    const url = input.value.trim();
    input.value = url;
    input.title = url;
    problem.show(isWrong(url));
    commit(setting('url', prev => ({ ...(prev?.type === 'url' ? prev : action), url })));
  });
  input.addEventListener('keydown', e => { if (e.key === 'Enter' && !isImeKey(e)) input.blur(); });
  return [input, problem.note];
}

const MUSIC_SERVICES = [
  { id: 'spotify', name: 'Spotify' },
  { id: 'appleMusic', name: 'Apple Music' },
];

const MEDIA_KEYS = [
  { id: 'previous', name: tr('前の曲'), path: 'M6 6h2v12H6zm3.5 6 8.5 6V6z' },
  { id: 'playPause', name: tr('再生 / 停止'), path: 'M3 5v14l9-7zM14 5h3v14h-3zM19 5h3v14h-3z' },
  { id: 'next', name: tr('次の曲'), path: 'M6 18l8.5-6L6 6zM16 6h2v12h-2z' },
  { id: 'shuffle', name: tr('シャッフル'), svg: ICONS.shuffle, macOnly: true },
  { id: 'repeat', name: tr('リピート'), svg: ICONS.repeat, macOnly: true },
];

/** The volume of the computer. A knob turns it up and down; muting on every notch would make no sense. */
const SPEAKER = '<path d="M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z" />';
const VOLUME_KEYS = [
  { id: 'volumeUp', name: tr('音量 +'), text: 'Up', svg: `${SPEAKER}<path d="M16 12h6M19 9v6"/>` },
  { id: 'volumeDown', name: tr('音量 −'), text: 'Down', svg: `${SPEAKER}<path d="M16 12h6"/>` },
  { id: 'mute', name: tr('ミュート'), text: 'Mute', svg: ICONS['volume-x'] },
];
const ALL_MEDIA_KEYS = [...MEDIA_KEYS, ...VOLUME_KEYS];
/** 音量 opened, nothing chosen in it yet. */
const blankVolume = () => ({ type: 'media', key: '' });
const isVolume = a => a.type === 'media' && !MEDIA_KEYS.some(k => k.id === a.key);

/** What a knob direction does as soon as 音量 is picked for it. */
export const knobVolume = key => ({ type: 'media', key: key.endsWith(':cw') ? 'volumeUp' : 'volumeDown' });

const MUSIC_KINDS = { track: tr('曲'), album: tr('アルバム'), playlist: tr('プレイリスト') };

/** A song to be chosen, from the service that was used last. Windows has Spotify alone. */
export function blankMusic({ isMacos, musicService }) {
  const last = isMacos === false ? null : musicService?.get();
  return { ...blankAction('music'), service: MUSIC_SERVICES.some(s => s.id === last) ? last : 'spotify' };
}

/** What moves between the songs, and apart from it what is turned on and off (macOS). */
function mediaKeyRow(list, action, commit) {
  const keys = el('div', 'media-keys');
  const groups = [list.filter(k => !k.macOnly), list.filter(k => k.macOnly)].filter(g => g.length);
  keys.append(...groups.map(g => mediaKeyGroup(g, action, commit)));
  return keys;
}

function mediaKeyGroup(list, action, commit) {
  const group = el('div', 'sound-kinds');
  for (const k of list) {
    const on = action.type === 'media' && k.id === action.key;
    const b = el('button', 'sound-kind media-key' + (on ? ' on' : ''));
    b.type = 'button';
    b.innerHTML = k.svg
      ? `<svg class="lined" viewBox="0 0 24 24" width="17" height="17" aria-hidden="true">${k.svg}</svg>`
      : `<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><path d="${k.path}"/></svg>`;
    b.title = k.name;
    b.setAttribute('aria-label', k.name);
    b.setAttribute('aria-pressed', String(on));
    b.addEventListener('click', () => {
      if (!on) commit(() => ({ type: 'media', key: k.id }));
    });
    group.append(b);
  }
  return group;
}

function musicEditor(action, save, ctx) {
  const spotify = action.service === 'spotify';
  let edits = 0;
  const commit = next => { edits += 1; save(next); };
  const pick = song => commit(() => ({
    type: 'music', service: action.service, ...(song.kind && song.kind !== 'track' ? { kind: song.kind } : {}), id: song.id, name: song.name ?? '', artist: song.artist ?? '',
  }));

  const keys = mediaKeyRow(MEDIA_KEYS.filter(x => !x.macOnly || ctx.isMacos !== false), action, commit);

  const isMacos = ctx.isMacos !== false;
  const visibleServices = isMacos ? MUSIC_SERVICES : MUSIC_SERVICES.filter(s => s.id === 'spotify');
  // One of two: a capsule, as the short choices are (12-21).
  const services = el('div', 'sound-kinds music-services');
  for (const s of visibleServices) {
    const on = action.type === 'music' && s.id === action.service;
    const b = el('button', 'sound-kind' + (on ? ' on' : ''), s.name);
    b.type = 'button';
    b.setAttribute('aria-pressed', String(on));
    b.addEventListener('click', () => {
      if (on) return;
      ctx.musicService?.set(s.id);
      show(chooseKind(ctx.latest(), { ...blankAction('music'), service: s.id }), ctx);
    });
    services.append(b);
  }
  const out = [keys, services];
  if (action.type === 'media') {
    const row = el('div', 'action-row');
    row.append(tryButton(action, ctx));
    return [...out, row];
  }

  const editable = isMacos || spotify;
  const chosen = isComplete(action);
  if (chosen) {
    const song = el('div', 'music-song');
    const text = el('div', 'music-song-text');
    text.append(el('div', 'music-name', action.name ? `『${action.name}』` : tr`Spotifyの${MUSIC_KINDS[action.kind ?? 'track']}`));
    const sub = action.artist || (action.name && action.kind ? MUSIC_KINDS[action.kind] : '');
    if (sub) text.append(el('div', 'music-artist', sub));
    song.append(text);
    if (editable) {
      const change = el('button', 'icon-small music-change');
      change.type = 'button';
      change.innerHTML = ICON_CLOSE;
      change.title = tr('曲をクリア');
      change.setAttribute('aria-label', change.title);
      change.addEventListener('click', () => ctx.onDraft(withWas(ctx.latest(), { ...blankAction('music'), service: action.service }), true));
      song.append(change);
    }
    out.push(song);
  }

  // On Windows, Apple Music cannot be searched or played; keep the saved song title and Try button only.
  if (!editable) {
    const row = el('div', 'action-row');
    row.append(tryButton(action, ctx));
    return [...out, row];
  }

  const input = el('input', 'text-input');
  input.type = 'text';
  input.placeholder = spotify ? tr('Spotifyのリンク') : tr('曲・プレイリストを検索');
  input.setAttribute('aria-label', input.placeholder);
  // A chosen song takes the place of the empty field, which would look as if nothing were set.
  if (!chosen) out.push(input);

  if (chosen) {
    // Nothing to type until the song is cleared.
  } else if (spotify) {
    const accept = () => {
      const raw = input.value.trim();
      if (!raw) return;
      const target = spotifyTarget(raw);
      input.classList.toggle('is-invalid', !target);
      if (!target) { ctx.toast(tr('Spotifyの曲・アルバム・プレイリストのリンクを貼り付けてください')); return; }
      pick(target);
    };
    input.addEventListener('input', () => {
      input.classList.toggle('is-invalid', false);
      if (spotifyTarget(input.value)) accept();
    });
    input.addEventListener('change', accept);
  } else {
    const list = el('div', 'music-list');
    list.hidden = true;
    let timer = null;
    let seq = 0;
    const showStatus = text => {
      list.replaceChildren(el('p', 'menu-picker-status', text));
      list.hidden = false;
    };
    const search = async () => {
      const q = input.value.trim();
      const mine = ++seq;
      if (!q) { list.hidden = true; list.replaceChildren(); return; }
      try {
        const songs = await ctx.backend.searchMusic(q);
        if (mine !== seq) return;
        if (!songs.length) { showStatus(tr('見つかりません')); return; }
        list.replaceChildren(...songs.map(s => {
          const b = el('button', 'music-option');
          b.type = 'button';
          b.append(el('span', 'music-name', s.name), el('span', 'music-artist', s.artist || (s.kind === 'playlist' ? MUSIC_KINDS.playlist : '')));
          b.title = [s.name, s.artist].filter(Boolean).join(' / ');
          b.addEventListener('click', () => pick(s));
          return b;
        }));
        list.hidden = false;
      } catch (e) {
        if (mine === seq) showStatus(String(e));
      }
    };
    const later = () => { clearTimeout(timer); timer = setTimeout(search, 300); };
    input.addEventListener('input', e => { if (!e.isComposing) later(); });
    input.addEventListener('compositionend', later);
    out.push(list);
  }

  const row = el('div', 'action-row');
  if (isMacos) {
    const now = el('button', 'btn-tonal small-btn mini-btn', tr('再生中の曲'));
    now.type = 'button';
    now.title = tr`${spotify ? 'Spotify' : 'Apple Music'}で再生中の曲を設定`;
    now.addEventListener('click', async () => {
      now.disabled = true;
      const before = edits;
      try {
        const song = await ctx.backend.currentMusic(action.service);
        // Something else was chosen while the player was asked.
        if (edits === before && now.isConnected) pick(song);
      } catch (e) {
        ctx.toast(String(e));
      } finally {
        now.disabled = false;
      }
    });
    row.append(now);
  }
  row.append(tryButton(action, ctx));
  out.push(row);
  return out;
}

function volumeEditor(action, commit, ctx) {
  const row = el('div', 'action-row');
  row.append(tryButton(action, ctx));
  const button = (k, className) => {
    const on = k.id === action.key;
    const b = el('button', className + (on ? ' on' : ''));
    b.type = 'button';
    b.innerHTML = `<svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true">${k.svg}</svg>`;
    b.append(k.text);
    b.title = k.name;
    b.setAttribute('aria-pressed', String(on));
    b.addEventListener('click', () => { if (!on) commit(() => ({ type: 'media', key: k.id })); });
    return b;
  };
  const [up, down, mute] = VOLUME_KEYS;
  const keys = el('div', 'chips volume-keys'), way = el('div', 'sound-kinds music-services');
  way.append(button(down, 'sound-kind'), button(up, 'sound-kind')); // louder to the right, as on a slider
  keys.append(way);
  if (!ctx.isKnob) {
    const other = el('div', 'sound-kinds music-services');
    other.append(button(mute, 'sound-kind'));
    keys.append(other);
  }
  return [keys, row];
}

/** 曲 / 効果音 / 音量, all under 「Music」. */
function soundKindChips(action, ctx) {
  const row = el('div', 'sound-kinds');
  const song = blankMusic(ctx);
  const isSong = a => a.type === 'music' || kindOf(a) === 'media';
  for (const [name, on, blank, fits] of [
    [tr('曲'), action.type !== 'sound' && !isVolume(action), song, isSong],
    [tr('効果音'), action.type === 'sound', blankAction('sound')],
    [tr('音量'), isVolume(action), blankVolume()],
  ]) {
    const b = el('button', 'sound-kind' + (on ? ' on' : ''), name);
    b.type = 'button';
    b.setAttribute('aria-pressed', String(on));
    b.addEventListener('click', () => { if (!on) show(chooseKind(ctx.latest(), blank, fits), ctx); });
    row.append(b);
  }
  return row;
}

function soundEditor(action, commit, ctx) {
  const icon = name => {
    const box = el('span', 'sound-icon');
    box.innerHTML = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICONS[name]}</svg>`;
    return box;
  };
  const groups = el('div', 'sound-groups');
  // Only the songs have their names; the others are told apart by their pictures.
  for (const group of SOUND_GROUPS) {
    const row = el('div', 'chips');
    for (const s of group) {
      const on = s.id === action.id;
      const b = el('button', 'chip-filter sound-chip' + (on ? ' on' : '') + (s.song ? '' : ' pictured'));
      b.type = 'button';
      b.setAttribute('aria-label', s.name);
      if (!s.song) b.title = s.name;
      b.append(s.song ? el('span', 'sound-name', `『${s.name}』`) : icon(s.icon));
      b.setAttribute('aria-pressed', String(on));
      b.addEventListener('click', () => {
        if (ctx.sound?.hears()) ctx.sound.preview(s.id);
        if (!on) commit({ type: 'sound', id: s.id });
      });
      row.append(b);
    }
    groups.append(row);
  }
  const row = el('div', 'action-row');
  row.append(tryButton(action, ctx));
  if (!ctx.sound) return [groups, row];
  const label = el('label', 'sound-volume');
  const range = el('input');
  range.type = 'range';
  range.min = '0';
  range.max = '100';
  range.value = String(ctx.sound.volume());
  range.addEventListener('input', () => ctx.sound.setVolume(Number(range.value)));
  label.append(el('span', null, tr('音量')), range);
  const hear = el('button', 'swap-switch sound-hear');
  hear.type = 'button';
  hear.title = tr('選択時に再生');
  hear.setAttribute('role', 'switch');
  hear.setAttribute('aria-checked', String(ctx.sound.hears()));
  const track = el('span', 'swap-switch-track');
  track.setAttribute('aria-hidden', 'true');
  track.append(el('span', 'swap-switch-thumb'));
  hear.append(el('span', 'swap-switch-label', tr('試聴')), track);
  hear.addEventListener('click', () => {
    const on = !ctx.sound.hears();
    ctx.sound.setHears(on);
    hear.setAttribute('aria-checked', String(on));
  });
  row.append(hear, label);
  return [groups, row];
}

function waitEditor(action, commit) {
  const row = el('div', 'action-row');
  const input = el('input', 'text-input num');
  input.type = 'number';
  input.min = '0';
  input.max = '60';
  input.step = '0.1';
  input.value = String(action.ms / 1000);
  // Commit on blur / Enter rather than 'change': WebKit fires 'change' on every arrow-key or spinner step,
  // and the commit re-renders the editor, which would drop focus after one step.
  // Enter commits and re-renders; the blur that follows must not commit the same value again.
  let committedMs = action.ms;
  const save = () => {
    const sec = Math.min(60, Math.max(0, Number(input.value) || 0));
    const ms = Math.round(sec * 1000);
    input.value = String(ms / 1000); // show the clamped value even when nothing changes (e.g. 99 -> 60)
    if (ms === committedMs) return;
    committedMs = ms;
    commit(prev => ({ ...(prev?.type === 'wait' ? prev : action), ms }));
  };
  input.addEventListener('blur', save);
  input.addEventListener('keydown', e => { if (e.key === 'Enter' && !e.isComposing) save(); });
  row.append(stepper(input, { upLabel: tr('長くする'), downLabel: tr('短くする'), onStep: save }), el('span', 'unit', tr('秒')));
  return [row];
}

/**
 * Drag a step by its band to another place. Pointer events, not HTML drag and drop: the window
 * takes file drops on Windows, which turns HTML drag and drop off there.
 */
function dragToReorder(handle, li, list, i, order, editStep) {
  handle.addEventListener('pointerdown', e => {
    if (e.button !== 0 || e.target.closest('button, select, input')) return;
    e.preventDefault();
    handle.setPointerCapture(e.pointerId);
    const items = [...list.children];
    let to = items.indexOf(li);
    li.classList.add('dragging');
    const mark = () => items.forEach((it, j) => {
      it.classList.toggle('drop-before', j === to && to < items.indexOf(li));
      it.classList.toggle('drop-after', j === to && to > items.indexOf(li));
    });
    const id = e.pointerId;
    const onMove = ev => {
      if (ev.pointerId !== id) return;
      const y = ev.clientY;
      const hit = items.findIndex(it => { const r = it.getBoundingClientRect(); return y < r.top + r.height / 2; });
      const from = items.indexOf(li);
      // Above the middle of step `hit`: it goes there (one less when it passes itself going down).
      to = hit < 0 ? items.length - 1 : hit > from ? hit - 1 : hit;
      mark();
    };
    const onUp = ev => {
      if (ev.pointerId !== id) return;
      handle.removeEventListener('pointermove', onMove);
      handle.removeEventListener('pointerup', onUp);
      handle.removeEventListener('pointercancel', onUp);
      handle.removeEventListener('lostpointercapture', onUp);
      items.forEach(it => it.classList.remove('dragging', 'drop-before', 'drop-after'));
      // A cancelled drag puts nothing anywhere.
      if (ev.type !== 'pointerup') return;
      const at = order.indexOf(i);
      if (at < 0 || to === at) return;
      editStep(i, (next, from) => { const [s] = next.splice(from, 1); next.splice(to, 0, s); return next; });
      const [o] = order.splice(at, 1);
      order.splice(to, 0, o);
    };
    handle.addEventListener('pointermove', onMove);
    handle.addEventListener('pointerup', onUp);
    handle.addEventListener('pointercancel', onUp);
    handle.addEventListener('lostpointercapture', onUp);
  });
}

/** Whether nothing has been put in this step yet. Something typed wrong is not empty: its field says so itself. */
export const isUnset = step => isEmptied(step)
  || (step?.type === 'menu' && !step.path.length)
  || (step?.type === 'mouse' && step.at !== 'cursor' && step.x == null && step.y == null);

/** Whether something is typed in this field for the step itself: spaces are a text, a search for a menu is not anything. */
const isTyped = f => !f.matches?.('.menu-search') && !!(f.tagName === 'TEXTAREA' ? f.value : f.value?.trim());

/** Empty steps that are not marked yet, just added, emptied or changed to another type: they are once another is added to their macro or another control is shown. */
let freshSteps = new WeakSet();
/** The latest forms of each macro on screen, by `ctx.slot`: ⌘Z puts back copies of the steps, and those are marked as they were. */
const macroForms = new Map();
export const endFreshSteps = () => { freshSteps = new WeakSet(); macroForms.clear(); };
/** `macro` was pasted into `slot`: its empty steps are marked, even when the same macro was there with steps not marked yet. */
export function markPasted(slot, macro) {
  if (macro?.type !== 'sequence') return;
  for (const form of macroForms.get(slot) ?? []) if (sameAction(form, macro)) form.steps.forEach(s => freshSteps.delete(s));
}
function rememberForm(slot, macro) {
  const others = (macroForms.get(slot) ?? []).filter(f => !sameAction(f, macro));
  macroForms.set(slot, [...others.slice(-19), macro]);
  return macro;
}
function keepMarks(slot, macro) {
  const forms = macroForms.get(slot) ?? [];
  const form = forms.find(f => sameAction(f, macro));
  const isCopy = s => !forms.some(f => f.steps.includes(s));
  form?.steps.forEach((s, i) => { if (freshSteps.has(s) && isCopy(macro.steps[i])) freshSteps.add(macro.steps[i]); });
  rememberForm(slot, macro);
}
const marksUnset = step => isUnset(step) && !freshSteps.has(step);

function sequenceEditor(action, commit, ctx) {
  keepMarks(ctx.slot, action);
  const out = [];
  const list = el('ol', 'steps');
  const steps = action.steps;
  // Where each drawn step is now: an edit can come before the list is drawn again after a move or delete.
  const order = steps.map((_, i) => i);
  /** `change(steps, at)` gets a copy of the steps and the current place of drawn step `i`. */
  const editStep = (i, change) => {
    const at = order.indexOf(i);
    if (at < 0) return; // already deleted
    commit(prev => {
      const cur = prev?.type === 'sequence' ? prev : action;
      return rememberForm(ctx.slot, { ...cur, steps: change([...cur.steps], at) });
    });
  };
  const setStep = (i, stepOrFn, emptied = false) => editStep(i, (next, at) => next.map((s, j) => {
    if (j !== at) return s;
    const after = changedAction(s, typeof stepOrFn === 'function' ? stepOrFn(s) : stepOrFn, emptied);
    // Unless it was marked already.
    if (isUnset(after) && !marksUnset(s)) freshSteps.add(after);
    return after;
  }));
  const stepTypes = availableStepTypes({
    allowMenu: isMenuAllowed({ isCommonProfile: !!ctx.isCommonProfile, isMacos: ctx.isMacos !== false }),
  });
  steps.forEach((step, i) => {
    const unset = marksUnset(step);
    const li = el('li', 'step' + (unset ? ' is-unset' : ''));
    const head = el('div', 'step-head');
    const sel = el('select', 'step-type');
    const options = step.type === 'menu' && !stepTypes.some(t => t.id === 'menu')
      ? [...stepTypes, { id: 'menu', name: tr('メニュー') }]
      : stepTypes;
    for (const t of options) {
      const o = el('option', null, t.name);
      o.value = t.id;
      o.selected = t.id === (TYPE_GROUP[step.type] ?? step.type);
      sel.append(o);
    }
    sel.addEventListener('change', () => setStep(i, s => chooseKind(s, blankAction(sel.value), a => groupOf(a.type) === sel.value)));
    const grip = el('span', 'step-grip');
    grip.innerHTML = '<svg viewBox="3.6 0 16.8 24" width="14" height="20"><path d="M7.5 4.5h3.5v3.5H7.5zm5.5 0h3.5v3.5H13zM7.5 10.25h3.5v3.5H7.5zm5.5 0h3.5v3.5H13zM7.5 16h3.5v3.5H7.5zm5.5 0h3.5v3.5H13z"/></svg>';
    grip.title = tr('ドラッグで並べ替え');
    head.append(grip, el('span', 'step-no', `STEP ${i + 1}`));
    if (unset) {
      const mark = cautionNote('span', '', tr('未設定'));
      head.append(mark);
      // Not drawn again while another field is typed in: what is typed takes the mark away at once, and it is back when that is deleted.
      li.addEventListener('input', e => {
        mark.hidden = isTyped(e.target);
        li.classList.toggle('is-unset', !mark.hidden);
      });
    }
    head.append(el('span', 'spacer'));
    dragToReorder(head, li, list, i, order, (i, change) => ctx.removing(() => editStep(i, change)));
    const swap = (list, a, b) => list.map((s, j) => (j === a ? list[b] : j === b ? list[a] : s));
    const move = (d) => {
      const at = order.indexOf(i);
      if (at < 0 || at + d < 0 || at + d >= order.length) return;
      ctx.removing(() => editStep(i, (next, from) => swap(next, from, from + d)));
      order.splice(0, order.length, ...swap(order, at, at + d));
    };
    const up = iconButton('<svg viewBox="0 0 24 24" width="18" height="18"><path d="M4 15.5l8-8 8 8z"/></svg>', tr('上へ'), () => move(-1));
    up.disabled = i === 0;
    const down = iconButton('<svg viewBox="0 0 24 24" width="18" height="18"><path d="M4 8.5l8 8 8-8z"/></svg>', tr('下へ'), () => move(1));
    down.disabled = i === steps.length - 1;
    const del = iconButton(ICON_CLOSE, tr('STEPを削除'), () => {
      ctx.removing(() => editStep(i, (next, at) => next.filter((_, j) => j !== at)));
      const at = order.indexOf(i);
      if (at >= 0) order.splice(at, 1);
    });
    del.classList.add('step-clear');
    head.append(up, down, del);
    li.append(head, sel);
    li.append(actionBody(step, {
      ...ctx,
      allowHold: false,
      onChange: a => setStep(i, a),
      onDraft: (a, emptied) => setStep(i, a, emptied),
    }, { inSequence: true }));
    list.append(li);
  });
  out.push(list);
  if (action.steps.length < SEQUENCE_MAX) {
    const add = el('button', 'btn-tonal small-btn', tr('+ STEPを追加'));
    add.addEventListener('click', () => {
      const added = blankAction('key');
      commit(prev => {
        const cur = prev?.type === 'sequence' ? prev : action;
        if (cur.steps.length >= SEQUENCE_MAX) return cur;
        cur.steps.forEach(s => freshSteps.delete(s));
        macroForms.delete(ctx.slot);
        freshSteps.add(added);
        return { ...cur, steps: [...cur.steps, added] };
      });
    });
    out.push(add);
  }
  out.push(tryButton(action, ctx));
  return out;
}

/** One type chip: its picture when it has one, otherwise its name. */
function typeChip(tag, className, t) {
  const chip = el(tag, className + (t.icon ? ' type-icon' : ''), t.icon ? '' : t.name);
  if (t.icon) chip.innerHTML = t.icon;
  if (t.title) { chip.title = t.title; chip.setAttribute('aria-label', t.title); }
  return chip;
}

/**
 * The types (ショートカット / メニュー / …) above the editor.
 * When `current` is chosen, shows only that type chip with a clear (×) button next to it;
 * when nothing is chosen yet, shows every type: framed buttons in two columns, then `LINK_TYPES` as underlined names.
 */
export function typeChips(current, onPick, onClear, { allowMenu = true, allowMusic = false, allowFloat = false, knob = false, clearLabel = tr('アクションをクリア') } = {}) {
  if (current) {
    const row = el('div', 'chips type-chips picked');
    const id = TYPE_GROUP[current] ?? current;
    const t = (knob && id === 'music' ? KNOB_VOLUME : ACTION_TYPES.find(x => x.id === id)) ?? { id: current, name: current };
    const chip = typeChip('span', 'chip-filter on', t);
    if (t.icon) chip.append(el('span', 'type-chip-name', t.name));
    row.append(chip);
    if (onClear) {
      row.append(iconButton(ICON_CLOSE, clearLabel, onClear));
    }
    return row;
  }
  const types = availableActionTypes({ allowMenu, allowMusic, allowFloat, knob });
  const link = t => !knob && LINK_TYPES.includes(t.id);
  const wrap = el('div', 'type-pick'), grid = el('div', 'type-chips type-grid'), links = el('div', 'type-links');
  for (const t of types) {
    const c = link(t) ? el('button', 'link-btn type-link') : typeChip('button', 'chip-filter', t);
    c.dataset.demoType = t.id;
    if (link(t)) {
      const icon = el('span', 'type-link-icon');
      icon.innerHTML = t.icon;
      c.append(icon, el('span', 'type-link-name', t.name));
    }
    c.type = 'button';
    if (!link(t)) c.append(el('span', 'type-chip-name', t.name));
    c.addEventListener('click', () => onPick(t.id));
    (link(t) ? links : grid).append(c);
  }
  wrap.append(grid);
  if (links.children.length) wrap.append(links);
  return wrap;
}
