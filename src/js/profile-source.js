import { isBindingEmpty, LONG_FIELDS, normalizeAppId } from './actions-ui.js';

const TAP_FIELDS = ['press', 'label', 'icon', 'iconImage', 'highlight', 'highlightStart', 'highlightEnd', 'repeat'];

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

/** Copies only the source profile's own bindings, including those of devices not currently shown. */
export function copyProfileBindings(source, targetApp) {
  const bindings = structuredClone(source?.bindings ?? {});
  if (source && source.id !== 'common' && normalizeAppId(source.app ?? source.name) === normalizeAppId(targetApp)) {
    return bindings;
  }
  for (const [key, binding] of Object.entries(bindings)) {
    for (const [slot, fields] of [['press', TAP_FIELDS], ['longPress', LONG_FIELDS]]) {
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
