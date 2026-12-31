// Pure logic: which device instance and which control a MIDI message belongs to.
// No DOM and no Tauri here, so it can be tested with plain Node.

import { ownerOfKey } from './preset.js?v=57e61ce6';

/** @typedef {{id:string, layout:string, name:string, shift:number, channel:number|null, unit?:string}} Instance */

export const DEFAULT_INSTANCES = Object.freeze([
  { id: 'fm1', layout: 'fm1', name: 'FM-1', shift: 0, channel: null },
  { id: 'smc-1', layout: 'smc-pad-pocket', name: 'SMC-PAD Pocket 1', shift: 0, channel: null },
]);

function matchesPortExact(lowerName, exact) {
  const target = exact.toLowerCase();
  if (lowerName === target) return true;
  if (lowerName.endsWith(target)) {
    const prefix = lowerName.slice(0, lowerName.length - target.length);
    return /^\d+- $/.test(prefix);
  }
  return false;
}

export function portMatches(layout, portName) {
  const name = portName.toLowerCase();
  return name.includes(layout.match.port.toLowerCase())
    || (layout.match.portExact ?? []).some(p => matchesPortExact(name, p));
}

/** Notes of a control after the instance's shift: [{note, dir}] (dir is 'cw'/'ccw' for knobs). */
export function controlNotes(control, shift) {
  if (control.inactive) return [];
  if (control.kind === 'knob') {
    return [{ note: control.noteCw + shift, dir: 'cw' }, { note: control.noteCcw + shift, dir: 'ccw' }];
  }
  return [{ note: control.note + shift, dir: null }];
}

/** Builds a lookup: instanceId -> Map(note -> {control, dir}). */
export function buildIndex(instances, layouts) {
  const index = new Map();
  for (const inst of instances) {
    const layout = layouts[inst.layout];
    if (!layout) continue;
    const byNote = new Map();
    for (const control of layout.controls) {
      for (const { note, dir } of controlNotes(control, inst.shift)) byNote.set(note, { control, dir });
    }
    index.set(inst.id, byNote);
  }
  return index;
}

/**
 * Finds the instance and control for a note message. `unit`: the one the port belongs to, where
 * the system tells (macOS); models with `match.byUnit` are then told apart by it, whatever notes
 * they send (F-01, the same as `Index::find` in layouts.rs).
 * @returns one of
 *   {instance, control, dir}: a control of a registered device.
 *   {bind, control, dir}: from a unit no device is tied to, and `bind` is the device waiting for
 *     one: the backend ties them. `control` is null when the note is not on its figure.
 *   {stray}: from the unit of this device, but not a note of its figure (its notes were changed).
 *   {newUnit, unit}: another unit of a registered model, and no device waits for one.
 *   {newKind, unit}: a model with no device registered.
 *   {unmatchedLayout}: a registered model told apart by notes, and no device has this one.
 *   null: the port is not a known model.
 */
export function matchNote(instances, layouts, index, portName, channel, note, unit = null) {
  const layout = Object.values(layouts).find(l => portMatches(l, portName));
  if (!layout) return null;
  const ofModel = instances.filter(i => i.layout === layout.id);
  const controlOf = inst => {
    const wantChannel = inst.channel ?? layout.match.channel;
    if (wantChannel != null && wantChannel !== channel) return null;
    return index.get(inst.id)?.get(note) ?? null;
  };
  if (!ofModel.length) return { newKind: layout, unit: layout.match.byUnit ? unit : null };
  if (unit == null || !layout.match.byUnit) {
    for (const inst of ofModel) {
      const hit = controlOf(inst);
      if (hit) return { instance: inst, control: hit.control, dir: hit.dir };
    }
    return { unmatchedLayout: layout };
  }
  const known = ofModel.find(i => i.unit === unit);
  if (known) {
    const hit = controlOf(known);
    return hit ? { instance: known, control: hit.control, dir: hit.dir } : { stray: known };
  }
  const waiting = ofModel.find(i => !i.unit);
  if (!waiting) return { newUnit: layout, unit };
  const hit = controlOf(waiting);
  return { bind: waiting, control: hit?.control ?? null, dir: hit?.dir ?? null };
}

/** The first control of a layout that sends a note (Pad 1 for the SMC-PAD): used when learning a unit. */
export function firstNote(layout) {
  const c = layout.controls.find(c => !c.inactive && c.kind !== 'knob');
  return c ? c.note : null;
}

/** Whether a note is what another control than the first sends when nothing is shifted: likely the wrong one was pressed. */
export function isOtherControl(layout, note) {
  return note !== firstNote(layout) && layout.controls.some(c => controlNotes(c, 0).some(n => n.note === note));
}

/**
 * A new device of a model. `profiles`: controls assigned to a unit of this model that is not
 * registered (any more, or on this computer) become those of the new one.
 * `unit`: the one it is tied to from the start; without it, it waits for its first signal.
 */
export function newInstance(instances, layout, profiles = [], { unit = null, shift = 0, channel = null } = {}) {
  const taken = id => instances.some(i => i.id === id);
  const names = new Set(instances.map(i => i.name));
  // One only of a model told apart by nothing: its plain name. The others are numbered.
  let name = layout.name;
  for (let n = 1; layout.match.byUnit || names.has(name); n++) {
    name = `${layout.name} ${n}`;
    if (!names.has(name)) break;
  }
  const inst = {
    id: leftBehind(instances, layout, profiles) ?? (layout.match.byUnit || taken(layout.id) ? layout.id + '-' + Date.now().toString(36) : layout.id),
    layout: layout.id,
    name,
    shift,
    channel,
  };
  return unit ? { ...inst, unit } : inst;
}

/** Another unit of a model told apart by notes, learned from the note its first control sent. */
export function learnInstance(instances, layout, channel, note, profiles = []) {
  const base = firstNote(layout);
  if (base == null) throw new Error(layout.name + ' has no control to learn from');
  return newInstance(instances, layout, profiles, {
    shift: note - base,
    channel: channel === layout.match.channel ? null : channel,
  });
}

/** The device after its notes were changed on the unit: `note` is what its first control sends now. */
export function relearned(inst, layout, channel, note) {
  const base = firstNote(layout);
  if (base == null) throw new Error(layout.name + ' has no control to learn from');
  return { ...inst, shift: note - base, channel: channel === layout.match.channel ? null : channel };
}

/** The id of a unit of this model that has assignments but is not registered: the one with the most. */
function leftBehind(instances, layout, profiles) {
  const counts = new Map();
  for (const key of profiles.flatMap(p => Object.keys(p.bindings ?? {}))) {
    const [id] = ownerOfKey(key);
    if (isUnitOf(layout.id, id) && !instances.some(i => i.id === id)) counts.set(id, (counts.get(id) ?? 0) + 1);
  }
  return [...counts].sort((a, b) => b[1] - a[1])[0]?.[0] ?? null;
}

/** The first pads used ids such as 'smc-1'. */
const isUnitOf = (layoutId, id) => id === layoutId || id.startsWith(`${layoutId}-`) || (layoutId === 'smc-pad-pocket' && /^smc-\d+$/.test(id));

/**
 * Which devices are connected (the green mark). A device tied to a unit: when that very unit is
 * plugged in. The others take, in order, the units (or ports, where the system tells no unit)
 * that no device is tied to.
 */
export function connectedInstances(instances, layouts, ports) {
  const out = new Set();
  const free = {};
  for (const inst of instances) {
    const layout = layouts[inst.layout];
    if (!layout) continue;
    const ofModel = ports.filter(p => portMatches(layout, p.name));
    const units = layout.match.byUnit && ofModel.some(p => p.unit) ? new Set(ofModel.map(p => p.unit ?? p.id)) : null;
    if (units && inst.unit) {
      if (units.has(inst.unit)) out.add(inst.id);
      continue;
    }
    free[inst.layout] ??= units
      ? [...units].filter(u => !instances.some(i => i.layout === inst.layout && i.unit === u)).length
      : ofModel.length;
    if (free[inst.layout] > 0) {
      free[inst.layout] -= 1;
      out.add(inst.id);
    }
  }
  return out;
}

/**
 * What is plugged in and has no device (F-01), to ask about it without waiting for a signal:
 * [{newKind, unit}] for a model with no device, [{newUnit, unit}] for each unit of a model told
 * apart by units that no device is tied to. Nothing while a device of the model still waits for
 * its unit: the first signal says which one it is. Of a model with no device, a unit that is not
 * among `met` (`metKey`) goes first.
 */
export function unknownPlugged(instances, layouts, ports, met = []) {
  const out = [];
  for (const layout of Object.values(layouts)) {
    const ofModel = ports.filter(p => portMatches(layout, p.name));
    if (!ofModel.length) continue;
    const units = layout.match.byUnit ? [...new Set(ofModel.map(p => p.unit).filter(Boolean))] : [];
    const devices = instances.filter(i => i.layout === layout.id);
    if (!devices.length) {
      out.push({ newKind: layout, unit: units.find(u => !met.includes(metKey(layout, u))) ?? units[0] ?? null });
    } else if (devices.every(i => i.unit)) {
      out.push(...units.filter(u => !devices.some(i => i.unit === u)).map(unit => ({ newUnit: layout, unit })));
    }
  }
  return out;
}

/** What a question about adding a device is remembered by: its unit, or its model when that has no device. */
export const askKey = (layoutId, unit) => (unit ? `unit:${unit}` : `layout:${layoutId}`);

/** When each port that a question (`askKey`) is about was plugged in (`PortInfo::since`). */
export function pluggedSince(key, layouts, ports) {
  const about = p => (p.unit && askKey(null, p.unit) === key)
    || Object.values(layouts).some(l => askKey(l.id, null) === key && portMatches(l, p.name));
  return [...new Set(ports.filter(about).map(p => p.since))];
}

/**
 * The questions already asked, { key: [since] }, that still hold: something they were about has
 * been plugged in ever since. What was unplugged meanwhile is asked about again.
 */
export function stillAsked(asked, layouts, ports) {
  return Object.fromEntries(Object.entries(asked)
    .filter(([key, was]) => pluggedSince(key, layouts, ports).some(t => was.includes(t))));
}

/** What a device is known by once it was plugged in: its unit where that is told, else its model. */
export const metKey = (layout, unit) => askKey(layout.id, layout.match.byUnit ? unit : null);

/** The `metKey`s of what is plugged in now and has its device. */
export function connectedKeys(instances, layouts, ports) {
  const keys = new Set();
  for (const layout of Object.values(layouts)) {
    const devices = instances.filter(i => i.layout === layout.id);
    for (const p of ports.filter(p => portMatches(layout, p.name))) {
      const unit = layout.match.byUnit ? p.unit : null;
      if (unit ? devices.some(i => i.unit === unit) : devices.length) keys.add(metKey(layout, unit));
    }
  }
  return [...keys];
}

/**
 * Whether to ask about adding something plugged in (`unknownPlugged`, F-01). One never met: always,
 * once. The others: once each time they are plugged in, and only with `always`.
 * `asked`: { key: [since] }, see `stillAsked`. `met`: the `metKey`s of what had a device or was asked about.
 */
export function shouldAsk({ newUnit, newKind, unit }, { always, asked, met }, layouts, ports) {
  const layout = newUnit ?? newKind;
  const held = stillAsked(asked, layouts, ports);
  const own = metKey(layout, unit);
  // Asked about by its model, before its unit could be read: the same one, not a new one.
  const askedUnread = pluggedSince(own, layouts, ports).some(t => held[askKey(layout.id, null)]?.includes(t));
  if (!met.includes(own) && !askedUnread) return true;
  return always && !(askKey(layout.id, newUnit ? unit : null) in held);
}

/** Order in which devices are shown first: FM-1 before SMC-PAD. */
export const LAYOUT_PRIORITY = Object.freeze(['fm1', 'smc-pad-pocket']);

/**
 * The device to show when the user has not picked one: the first connected one by
 * LAYOUT_PRIORITY (then by list order); if none is connected, the first device in that order.
 */
export function pickDefaultInstance(instances, connectedIds) {
  const rank = inst => {
    const p = LAYOUT_PRIORITY.indexOf(inst.layout);
    return p < 0 ? LAYOUT_PRIORITY.length : p;
  };
  const ordered = instances
    .map((inst, i) => ({ inst, i }))
    .sort((a, b) => rank(a.inst) - rank(b.inst) || a.i - b.i)
    .map(x => x.inst);
  return ordered.find(i => connectedIds.has(i.id)) ?? ordered[0] ?? null;
}

/** Drawing order, except that piano keys go from left to right, sharps between the naturals. */
export function controlsForList(controls) {
  const keys = controls.filter(c => c.kind === 'key').sort((a, b) => a.note - b.note);
  return controls.map(c => (c.kind === 'key' ? keys.shift() : c));
}

/**
 * Whether the unit has an air vent between two controls of the same cluster, seen from left to right.
 * With no `next`, whether there is one anywhere to the right of `prev`.
 */
export function hasVentBetween(layout, prev, next) {
  if (prev.kind !== 'key' && prev.kind !== 'button') return false;
  const midX = c => c.x + (c.w ?? 0) / 2;
  const onPanel = (panel, v) => panel.x <= v.x && v.x < panel.x + panel.w && panel.y <= v.y && v.y < panel.y + panel.h;
  const panel = layout.shapes.find(s => s.style === 'group' && onPanel(s, prev));
  if (!panel) return false;
  return layout.shapes.some(v => v.style === 'vent' && onPanel(panel, v)
    && midX(v) > midX(prev) && (!next || midX(v) < midX(next)));
}

/** The control shown before anything is picked, so the assignment pane is never empty: FX on the FM-1, else the first key or pad. */
export function pickDefaultControl(layout) {
  const usable = (layout?.controls ?? []).filter(c => !c.inactive);
  return usable.find(c => c.id === 'btn.FX') ?? usable.find(c => c.kind !== 'knob') ?? usable[0] ?? null;
}

/**
 * Decides whether to re-open the accessibility permission modal when an action fires or is tried.
 * Returns { show: boolean, reminded: boolean } so it can be re-shown at most once per launch after
 * the user dismissed it with "あとで".
 */
export function shouldRemindPermission({ trusted, modalOpen, dismissed, reminded }) {
  if (trusted || modalOpen || !dismissed || reminded) {
    return { show: false, reminded: !!reminded };
  }
  return { show: true, reminded: true };
}

/**
 * Whether a device was ever plugged in here: now, before (`remembered`), or as a unit it was tied to.
 * Until then someone may only be trying the app, and a device "not connected" would look like a fault.
 */
export const everConnected = (instances, connectedIds, remembered) => remembered || connectedIds.size > 0 || instances.some(i => !!i.unit);
