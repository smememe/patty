// The action sets of a device (A-07), each profile and each device with its own. On the FM-1 the MASTER knob
// picks one by the side it is turned to; on the others the buttons 1, 2 and 3 do, which are the same three
// sides here. A preset is named after its side, and null is the first one. Alone on an FM-1 it goes with the
// knob, on the others it is always 1. The same rules as `Preset` in config.rs.

export const SIDES = ['left', 'top', 'right'];
export const PRESET_NAME_MAX = 10;
export const MASTER = 'knob.MASTER';
/** What is selected while the sets of a device without the knob are in the right column. */
export const SETS = 'sets';

const KNOB_NAMES = { left: 'Left', top: 'Top', right: 'Right' };
const NUMBERS = { left: '1', top: '2', right: '3' };

/** Told by the id, which starts with the model, as in config.rs. */
export const hasKnob = device => /^fm1(-|$)/.test(device);

/** The sets of one device in a profile, as the functions below take them. */
export const setsOf = (profile, device) => ({ on: [], off: [], names: {}, ...profile?.actionSets?.[device], device });

/** 'on': can be used, 'off': kept but turned off by the user, 'none': not made. */
export function presetState(sets, preset) {
  if (sets.off.includes(sideOf(sets, preset))) return 'off';
  return !preset || sets.on.includes(preset) ? 'on' : 'none';
}

/** The presets that are on, the nearest first: what is used on a side that has none. As `ActionSets::in_use` in config.rs. */
const presetsOn = sets => (hasKnob(sets.device) ? ['top', 'left', 'right'] : SIDES)
  .map(side => presetAt(sets, side)).filter(preset => presetState(sets, preset) === 'on');

/** Whether there is one to switch to. */
export const hasPresets = sets => presetsOn(sets).length > 1;

/** Whether one was made besides the first, turned off or not. */
export const madePresets = sets => !!sets.on.length || !!sets.off.length;

/** The side of a preset. `turned`: where the knob is. */
export const sideOf = (sets, preset, turned) => preset ?? (hasKnob(sets.device) ? (madePresets(sets) ? sets.home : turned) ?? 'top' : 'left');

/** The preset of a side, made or not. */
export const presetAt = (sets, side, turned) => (side === sideOf(sets, null, turned) ? null : side);

/** The name the user gave it, or ''. */
export const givenName = (sets, preset) => sets.names[preset ?? 'default'] ?? '';

/** The number of a set without the knob, or ''. */
export const numberOf = (sets, preset) => (hasKnob(sets.device) ? '' : NUMBERS[sideOf(sets, preset)]);

/** How it is called: `Left`, `2`, `2 モノクロ`, or on an FM-1 the name alone. */
export function presetName(sets, preset, turned) {
  const name = givenName(sets, preset);
  return hasKnob(sets.device) ? name || KNOB_NAMES[sideOf(sets, preset, turned)] : [numberOf(sets, preset), name].filter(Boolean).join(' ');
}

/** What is used on this side: the nearest that is on where it has none, or while the side is not known. */
export function presetInUse(sets, side) {
  const on = presetsOn(sets), here = side ? presetAt(sets, side) : undefined;
  return on.includes(here) ? here : on[0] ?? null;
}

/** The MASTER knob in the picture of a sheet; as it was where it changes nothing. `at`: where it is turned to, when not to that preset. */
export const knobOnSheet = (sets, preset, at) => (hasKnob(sets.device) && hasPresets(sets) ? { used: sideOf(sets, preset), title: presetName(sets, preset), ...(at && { at }) } : null);

/**
 * The sheets of a device: one for each preset, and one for each side where the knob uses that of another.
 * `side`, which names the sheet, is null for the first preset.
 */
export const sheetsOf = sets => [
  { side: null, preset: null },
  ...sets.on.map(side => ({ side, preset: side })),
  ...(hasKnob(sets.device) && hasPresets(sets) ? SIDES : [])
    .filter(side => presetState(sets, presetAt(sets, side)) !== 'on')
    .map(side => ({ side, preset: presetInUse(sets, side), at: side })),
];

/** The buttons 1, 2 and 3 in the picture of a sheet: those that can be picked. None where there is nothing to pick. */
export const setsOnSheet = (sets, preset) => (hasKnob(sets.device) || !hasPresets(sets) ? null
  : SIDES.filter(side => presetState(sets, presetAt(sets, side)) === 'on').map(side => ({ side, number: NUMBERS[side], used: side === sideOf(sets, preset) })));

/** `fm1` in a preset: `@left:fm1`. The keys of its controls start with it, and a sheet is named after its profile the same way. */
export const inPreset = (id, preset) => (preset ? `@${preset}:${id}` : id);

/** @returns {[string, 'left' | 'top' | 'right' | null]} */
export function splitPreset(id) {
  const m = /^@(left|top|right):(.*)$/s.exec(id);
  return m ? [m[2], m[1]] : [id, null];
}

/** The device and the preset of a binding key. Only the first slash: a control can have one in its name (PLAY/STOP). */
export const ownerOfKey = key => splitPreset(key.slice(0, key.indexOf('/')));

const without = (list, preset) => list.filter(p => p !== preset);
const isOf = (key, device, preset) => key.startsWith(`${inPreset(device, preset)}/`);
const withSets = (profile, { device, ...sets }) => ({ ...profile, actionSets: { ...profile.actionSets, [device]: sets } });

/** Whether the preset of a device has an action, turned off or not. */
export const hasActions = (profile, device, preset) => Object.keys(profile?.bindings ?? {}).some(key => isOf(key, device, preset));

/** The other presets that a new one can be copied from: those with an action, turned off or not. */
export function presetSources(profile, device, preset, turned) {
  const sets = setsOf(profile, device);
  return SIDES.map(side => presetAt(sets, side, turned)).filter(p => p !== preset && hasActions(profile, device, p));
}

/** A new profile with the preset made: a copy of `from` (null is the first one), or empty without it.
    With the second one, the first stays on the side where the knob is. */
export function makePreset(profile, device, preset, from, turned) {
  const sets = setsOf(profile, device), all = Object.entries(profile.bindings ?? {});
  const bindings = Object.fromEntries(all.filter(([key]) => !isOf(key, device, preset)));
  if (from !== undefined) {
    for (const [key, binding] of all) {
      if (isOf(key, device, from)) bindings[inPreset(device, preset) + key.slice(key.indexOf('/'))] = structuredClone(binding);
    }
  }
  const home = hasKnob(device) ? { home: sideOf(sets, null, turned) } : {};
  const on = preset ? [...without(sets.on, preset), preset] : sets.on;
  return withSets({ ...profile, bindings }, { ...sets, ...home, on, off: without(sets.off, sideOf(sets, preset, turned)) });
}

/** Its actions and its name are kept when it is turned off. The last one stays on. */
export function usePreset(profile, device, preset, on) {
  const sets = setsOf(profile, device), side = sideOf(sets, preset);
  if (!on && !hasPresets(sets)) return profile;
  const next = { ...sets, on: without(sets.on, preset), off: without(sets.off, side) };
  if (!on) next.off.push(side);
  else if (preset) next.on.push(preset); // the first one is on when it is not off
  return withSets(profile, next);
}

/** Empty gives it its own name back. */
export function renamePreset(profile, device, preset, name, turned) {
  const sets = setsOf(profile, device), key = preset ?? 'default', next = name.trim();
  const { [key]: _, ...names } = sets.names;
  if (next && !(hasKnob(device) && next === KNOB_NAMES[sideOf(sets, preset, turned)])) names[key] = next;
  return withSets(profile, { ...sets, names });
}

/** What a copy of the profile takes along besides the bindings. */
export const presetFields = source => structuredClone({ actionSets: source?.actionSets ?? {} });
