// The settings of 1.2.0 can have up to three action sets for each device of a profile. There is nothing to
// switch them with any more: each device uses one, and the others stay in the settings as they are.
// The bindings of a set start with its mark, `@left:fm1/btn.FX`; those of the first one, null here, have none.
// The same rules as `Preset` in config.rs.

/** Told by the id, which starts with the model, as in config.rs. */
const isFm1 = device => /^fm1(-|$)/.test(device);

/** The set a device uses: Top on an FM-1 and 1 on the others, or the nearest that is on. As `ActionSets::in_use` in config.rs. */
export function usedPreset(profile, device) {
  const { on = [], off = [], home } = profile?.actionSets?.[device] ?? {};
  const first = isFm1(device) ? home ?? 'top' : 'left';
  const isOn = side => (side === first ? !off.includes(side) : on.includes(side));
  const used = (isFm1(device) ? ['top', 'left', 'right'] : ['left', 'top', 'right']).find(isOn) ?? first;
  return used === first ? null : used;
}

/** `fm1` in a set: `@left:fm1`. The keys of its controls start with it. */
export const inPreset = (id, preset) => (preset ? `@${preset}:${id}` : id);

/** @returns {[string, 'left' | 'top' | 'right' | null]} */
export function splitPreset(id) {
  const m = /^@(left|top|right):(.*)$/s.exec(id);
  return m ? [m[2], m[1]] : [id, null];
}

/** The device and the set of a binding key. Only the first slash: a control can have one in its name (PLAY/STOP). */
export const ownerOfKey = key => splitPreset(key.slice(0, key.indexOf('/')));

/** What a copy of the profile takes along besides the bindings. */
export const presetFields = source => structuredClone({ actionSets: source?.actionSets ?? {} });
