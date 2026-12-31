import { forElsewhere, isBindingEmpty, LONG_FIELDS, normalizeAppId, unfinished } from './actions-ui.js?v=c09bd06f';
import { tr } from './i18n.js?v=c09bd06f';

const TAP_FIELDS = ['press', 'pressDraft', 'label', 'icon', 'iconImage', 'highlight', 'highlightStart', 'highlightEnd'];

/** Matches the app target using the same rules as the runtime. */
export function findProfileForApp(profiles, appName) {
  const target = normalizeAppId(appName);
  if (!target) return undefined;
  return profiles.find(p => p.id !== 'common' && normalizeAppId(p.app ?? p.name) === target);
}

/** What a new profile can be copied from, in the order given. An empty 標準 is left out: a copy of it is a blank one. */
export function copySources(profiles) {
  return profiles.filter(p => p.id !== 'common' || Object.values(p.bindings ?? {}).some(b => !isBindingEmpty(b)));
}

function withoutMenu(action) {
  if (action.type === 'menu') return null;
  if (action.type !== 'sequence') return action;
  const steps = action.steps.filter(step => step.type !== 'menu');
  return steps.length ? { ...action, steps } : null;
}

/** Whether an action picks a menu item, itself or as a step. Those only work in the profile of an app, never in 標準. */
export function usesMenu(action) {
  return action?.type === 'menu' || (action?.type === 'sequence' && action.steps.some(step => step.type === 'menu'));
}

/** The name of an app without its version: "Adobe Photoshop 2026" and "Adobe Photoshop 2027" have the same menus, near enough. */
function appFamily(app) {
  const id = normalizeAppId(app);
  const words = id.replace(/\(beta\)/g, ' ').split(/\s+/).filter(Boolean);
  // A name of numbers alone is no version.
  return words.filter(word => !/^v?\d+(\.\d+)*$/.test(word)).join(' ') || words.join(' ') || id;
}

const isSameApp = (a, b) => appFamily(a) === appFamily(b);

/**
 * Why `actions` cannot be pasted into the profile `target`, to follow the name of the button, or null when they can. A menu item only works in the app it is from.
 * `from`: the app of the profile they were copied in, with the name it is shown by; null when that is not known, and then they can.
 */
export function menuPasteRefusal(actions, from, target) {
  if (!actions.some(usesMenu)) return null;
  if (target.id !== 'common' && (!from || isSameApp(from.app, target.app ?? target.name))) return null;
  return tr`は、${from?.name ?? tr('メニューを選択したアプリケーション')}のプロファイルで設定してください`;
}

/** Copies only the source profile's own bindings, including those of devices not currently shown. Menu items only go to the same app, whatever its version. */
export function copyProfileBindings(source, targetApp) {
  const bindings = Object.fromEntries(Object.entries(source?.bindings ?? {}).map(([key, b]) => [key, forElsewhere(b)]).filter(([, b]) => !isBindingEmpty(b)));
  if (source && source.id !== 'common' && isSameApp(source.app ?? source.name, targetApp)) {
    return bindings;
  }
  for (const [key, binding] of Object.entries(bindings)) {
    for (const [slot, fields] of [['press', TAP_FIELDS], ['longPress', LONG_FIELDS]]) {
      const draft = binding[`${slot}Draft`];
      if (draft) {
        const left = unfinished(withoutMenu(draft));
        if (left) binding[`${slot}Draft`] = left;
        else delete binding[`${slot}Draft`];
      }
      if (!binding[slot]) continue;
      const action = withoutMenu(binding[slot]);
      if (action) {
        binding[slot] = action;
      } else {
        for (const field of fields) delete binding[field];
      }
    }
    if (isBindingEmpty(binding)) delete bindings[key];
  }
  return bindings;
}
