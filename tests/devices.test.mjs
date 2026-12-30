// node --test tests/
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  DEFAULT_INSTANCES, buildIndex, matchNote, portMatches, learnInstance, newInstance, relearned, unknownPlugged, askKey, metKey, connectedKeys, shouldAsk, pluggedSince, stillAsked, isOtherControl, connectedInstances, everConnected, pickDefaultInstance, pickDefaultControl, controlsForList, hasVentBetween, shouldRemindPermission,
} from '../src/js/devices.js';

const load = id => JSON.parse(readFileSync(new URL(`../src/layouts/${id}.json`, import.meta.url)));
const layouts = { fm1: load('fm1'), 'smc-pad-pocket': load('smc-pad-pocket') };

test('FM-1 has all 55 inputs once', () => {
  const notes = [];
  for (const c of layouts.fm1.controls) {
    if (c.inactive) continue;
    if (c.kind === 'knob') notes.push(c.noteCw, c.noteCcw); else notes.push(c.note);
  }
  assert.equal(notes.length, 55);
  assert.equal(new Set(notes).size, 55);
});

test('FM-1 button, key and knob are found', () => {
  const inst = [...DEFAULT_INSTANCES];
  const idx = buildIndex(inst, layouts);
  assert.equal(matchNote(inst, layouts, idx, 'FM-1', 1, 41).control.label, 'FX');
  assert.equal(matchNote(inst, layouts, idx, 'FM-1', 1, 60).control.label, '5');
  const knob = matchNote(inst, layouts, idx, 'FM-1', 1, 97);
  assert.equal(knob.control.label, 'KNOB1');
  assert.equal(knob.dir, 'ccw');
});

test('a second SMC-PAD with other notes is unmatched, then learned', () => {
  let inst = [...DEFAULT_INSTANCES];
  let idx = buildIndex(inst, layouts);
  const port = 'SINCO SMC-PAD Pocket-Master';
  assert.equal(matchNote(inst, layouts, idx, port, 10, 36).instance.id, 'smc-1');
  const miss = matchNote(inst, layouts, idx, port, 10, 52);
  assert.equal(miss.unmatchedLayout.id, 'smc-pad-pocket');
  inst = [...inst, learnInstance(inst, layouts['smc-pad-pocket'], 10, 52)];
  idx = buildIndex(inst, layouts);
  const hit = matchNote(inst, layouts, idx, port, 10, 55);
  assert.equal(hit.instance.name, 'SMC-PAD Pocket 2');
  assert.equal(hit.control.label, 'Pad 4');
});

test('unknown ports are ignored and the Private port is not the Master', () => {
  const inst = [...DEFAULT_INSTANCES];
  const idx = buildIndex(inst, layouts);
  assert.equal(matchNote(inst, layouts, idx, 'T16+3', 1, 36), null);
  assert.equal(matchNote(inst, layouts, idx, 'SINCO SMC-PAD Pocket-Private', 10, 36), null);
});

test('connected: two SMC ports light two instances', () => {
  const inst = [...DEFAULT_INSTANCES, { id: 'smc-2', layout: 'smc-pad-pocket', name: 'x', shift: 16, channel: null }];
  const ports = [{ name: 'FM-1' }, { name: 'SINCO SMC-PAD Pocket-Master' }, { name: 'SINCO SMC-PAD Pocket-Master' }];
  assert.deepEqual([...connectedInstances(inst, layouts, ports)].sort(), ['fm1', 'smc-1', 'smc-2']);
  assert.deepEqual([...connectedInstances(inst, layouts, ports.slice(0, 2))].sort(), ['fm1', 'smc-1']);
});

test('default device: FM-1 first, else SMC-PAD, else the first one', () => {
  const inst = [...DEFAULT_INSTANCES, { id: 'smc-2', layout: 'smc-pad-pocket', name: 'x', shift: 16, channel: null }];
  assert.equal(pickDefaultInstance(inst, new Set(['fm1', 'smc-1'])).id, 'fm1');
  assert.equal(pickDefaultInstance(inst, new Set(['smc-2'])).id, 'smc-2');
  assert.equal(pickDefaultInstance(inst, new Set(['smc-1', 'smc-2'])).id, 'smc-1');
  assert.equal(pickDefaultInstance(inst, new Set()).id, 'fm1');
  const smcFirst = [inst[1], inst[0]];
  assert.equal(pickDefaultInstance(smcFirst, new Set(['smc-1', 'fm1'])).id, 'fm1');
});

test('permission reminder: re-opens at most once per launch after dismissal', () => {
  // Already trusted: never remind.
  assert.deepEqual(
    shouldRemindPermission({ trusted: true, modalOpen: false, dismissed: true, reminded: false }),
    { show: false, reminded: false },
  );
  // Modal is still open (not dismissed yet): do not remind.
  assert.deepEqual(
    shouldRemindPermission({ trusted: false, modalOpen: true, dismissed: false, reminded: false }),
    { show: false, reminded: false },
  );
  // After "あとで" (dismissed: true), the first action or "試す" re-opens the modal once.
  const first = shouldRemindPermission({ trusted: false, modalOpen: false, dismissed: true, reminded: false });
  assert.deepEqual(first, { show: true, reminded: true });
  // Any subsequent action in the same launch does not re-open it again.
  const second = shouldRemindPermission({ trusted: false, modalOpen: false, dismissed: true, reminded: first.reminded });
  assert.deepEqual(second, { show: false, reminded: true });
});

test('SMC-PAD port names on macOS and Windows', () => {
  const smc = layouts['smc-pad-pocket'];
  assert.equal(portMatches(smc, 'SINCO SMC-PAD Pocket-Master'), true);
  assert.equal(portMatches(smc, 'SINCO SMC-PAD Pocket-Private'), false);
  assert.equal(portMatches(smc, 'SMC-PAD Pocket'), true);
  assert.equal(portMatches(smc, '2- SMC-PAD Pocket'), true);
  assert.equal(portMatches(smc, '10- SMC-PAD Pocket'), true);
  assert.equal(portMatches(smc, 'MIDIIN2 (SMC-PAD Pocket)'), false);
  assert.equal(portMatches(smc, 'MIDIIN3 (SMC-PAD Pocket)'), false);
  assert.equal(portMatches(layouts.fm1, 'FM-1 Midi'), true);
});

test('the control shown first: FX on the FM-1, else the first key or pad, never an inactive one', () => {
  const c = (id, kind, inactive) => ({ id, kind, inactive });
  assert.equal(pickDefaultControl({ controls: [c('knob.A', 'knob'), c('btn.OCT−', 'button'), c('btn.FX', 'button')] }).id, 'btn.FX');
  assert.equal(pickDefaultControl({ controls: [c('knob.A', 'knob'), c('pad.0', 'pad', true), c('pad.1', 'pad')] }).id, 'pad.1');
  assert.equal(pickDefaultControl({ controls: [c('knob.M', 'knob', true), c('knob.A', 'knob')] }).id, 'knob.A');
  assert.equal(pickDefaultControl({ controls: [] }), null);
  assert.equal(pickDefaultControl(undefined), null);
});

test('the list puts piano keys left to right and leaves the rest in drawing order', () => {
  const k = (id, note) => ({ id, kind: 'key', note });
  const b = id => ({ id, kind: 'button', note: 1 });
  const controls = [b('FX'), k('F3', 53), k('G3', 55), k('F#3', 54), k('G#3', 56), b('END')];
  assert.deepEqual(controlsForList(controls).map(c => c.id), ['FX', 'F3', 'F#3', 'G3', 'G#3', 'END']);
  assert.equal(controls[2].id, 'G3'); // the layout itself is not reordered
});

test('the list marks the gaps where the FM-1 has air vents', () => {
  const layout = layouts.fm1;
  const dots = kind => {
    const list = controlsForList(layout.controls).filter(c => c.kind === kind);
    return list.filter((c, i) => list[i + 1]?.y !== undefined
      && (kind === 'key' || list[i + 1].y === c.y) && hasVentBetween(layout, c, list[i + 1])).map(c => c.label);
  };
  assert.deepEqual(dots('key'), ['4', '7', '11', '14']);
  assert.deepEqual(dots('button'), ['ENV', 'ARP']);
  const by = label => layout.controls.find(c => c.label === label && c.kind === 'key');
  assert.equal(hasVentBetween(layout, by('3'), by('5')), true, 'key 4 has no binding');
  assert.equal(hasVentBetween(layout, by('3'), null), true, 'nothing bound after 3');
  assert.equal(hasVentBetween(layout, by('17'), null), false);
  const pads = layouts['smc-pad-pocket'].controls.filter(c => c.kind === 'pad');
  assert.equal(hasVentBetween(layouts['smc-pad-pocket'], pads[0], pads[1]), false);
});

test('a note of another control of the model is told apart from Pad 1 and from a shifted unit', () => {
  const smc = layouts['smc-pad-pocket'];
  assert.equal(isOtherControl(smc, 36), false);
  assert.equal(isOtherControl(smc, 37), true);
  assert.equal(isOtherControl(smc, 100), false);
});

test('a unit that is registered again, or after its assignments came from elsewhere, gets them', () => {
  const smc = layouts['smc-pad-pocket'], fm1 = DEFAULT_INSTANCES[0];
  const profiles = [{ id: 'common', bindings: { 'fm1/op1': {}, 'smc-1/pad.1': {}, 'smc-pad-pocket-old/pad.1': {}, 'smc-pad-pocket-old/pad.2': {} } }];
  const first = learnInstance([fm1], smc, 10, 36, profiles);
  assert.equal(first.id, 'smc-pad-pocket-old');
  const second = learnInstance([fm1, first], smc, 10, 52, profiles);
  assert.equal(second.id, 'smc-1');
  assert.match(learnInstance([fm1, first, second], smc, 10, 68, profiles).id, /^smc-pad-pocket-(?!old)/);
});

// ---------- F-01: units told apart by the unit of the port ----------

const SMC_PORT = 'SINCO SMC-PAD Pocket-Master';
const smcOf = (id, unit, more = {}) => ({ id, layout: 'smc-pad-pocket', name: id, shift: 0, channel: null, ...(unit ? { unit } : {}), ...more });

test('units: the same notes from two units are two devices', () => {
  const inst = [DEFAULT_INSTANCES[0], smcOf('smc-1', 'AAA'), smcOf('smc-2', 'BBB')];
  const idx = buildIndex(inst, layouts);
  assert.equal(matchNote(inst, layouts, idx, SMC_PORT, 10, 36, 'AAA').instance.id, 'smc-1');
  assert.equal(matchNote(inst, layouts, idx, SMC_PORT, 10, 36, 'BBB').instance.id, 'smc-2');
  // The FM-1 is one only: whatever unit it is.
  assert.equal(matchNote(inst, layouts, idx, 'FM-1', 1, 41, 'ZZZ').instance.id, 'fm1');
});

test('units: the first signal of an unknown unit goes to the first device waiting for one', () => {
  const inst = [DEFAULT_INSTANCES[0], smcOf('smc-1', 'AAA'), smcOf('smc-2'), smcOf('smc-3')];
  const idx = buildIndex(inst, layouts);
  const hit = matchNote(inst, layouts, idx, SMC_PORT, 10, 37, 'BBB');
  assert.equal(hit.bind.id, 'smc-2');
  assert.equal(hit.control.label, 'Pad 2');
  // Not a note of the figure: tied all the same, nothing to light.
  const off = matchNote(inst, layouts, idx, SMC_PORT, 10, 99, 'BBB');
  assert.deepEqual([off.bind.id, off.control], ['smc-2', null]);
});

test('units: an unknown unit with no device waiting is asked about, by unit or by model', () => {
  const two = [DEFAULT_INSTANCES[0], smcOf('smc-1', 'AAA')];
  const second = matchNote(two, layouts, buildIndex(two, layouts), SMC_PORT, 10, 36, 'BBB');
  assert.deepEqual([second.newUnit.id, second.unit], ['smc-pad-pocket', 'BBB']);
  const fmOnly = [DEFAULT_INSTANCES[0]];
  const kind = matchNote(fmOnly, layouts, buildIndex(fmOnly, layouts), SMC_PORT, 10, 36, 'BBB');
  assert.deepEqual([kind.newKind.id, kind.unit], ['smc-pad-pocket', 'BBB']);
  const smcOnly = [smcOf('smc-1', 'AAA')];
  const fm = matchNote(smcOnly, layouts, buildIndex(smcOnly, layouts), 'FM-1', 1, 41, 'ZZZ');
  assert.deepEqual([fm.newKind.id, fm.unit], ['fm1', null]);
});

test('units: other notes from the unit of a device are its own (changed on the unit), then learned again', () => {
  let inst = [smcOf('smc-1', 'AAA'), smcOf('smc-2', 'BBB')];
  const smc = layouts['smc-pad-pocket'];
  assert.equal(matchNote(inst, layouts, buildIndex(inst, layouts), SMC_PORT, 10, 52, 'BBB').stray.id, 'smc-2');
  assert.equal(matchNote(inst, layouts, buildIndex(inst, layouts), SMC_PORT, 9, 36, 'BBB').stray.id, 'smc-2');
  inst = [inst[0], relearned(inst[1], smc, 9, 52)];
  assert.deepEqual([inst[1].shift, inst[1].channel, inst[1].unit], [16, 9, 'BBB']);
  const hit = matchNote(inst, layouts, buildIndex(inst, layouts), SMC_PORT, 9, 55, 'BBB');
  assert.deepEqual([hit.instance.id, hit.control.label], ['smc-2', 'Pad 4']);
  assert.equal(relearned(inst[1], smc, 10, 36).channel, null);
});

test('units: without a unit on the port, devices are told apart by notes as before', () => {
  const inst = [smcOf('smc-1'), smcOf('smc-2', null, { shift: 16 })];
  const idx = buildIndex(inst, layouts);
  assert.equal(matchNote(inst, layouts, idx, 'SMC-PAD Pocket', 10, 52).instance.id, 'smc-2');
  assert.equal(matchNote(inst, layouts, idx, 'SMC-PAD Pocket', 10, 99).unmatchedLayout.id, 'smc-pad-pocket');
});

test('units: the green mark is for the very unit; devices waiting take the unknown units from the left', () => {
  const port = unit => ({ id: unit, name: SMC_PORT, unit });
  const priv = unit => ({ id: unit + 'p', name: 'SINCO SMC-PAD Pocket-Private', unit });
  const on = (inst, ports) => [...connectedInstances(inst, layouts, ports)].sort();
  const fm = DEFAULT_INSTANCES[0];
  // Its unit is away and another is plugged in: not lit.
  assert.deepEqual(on([fm, smcOf('a', 'AAA')], [port('BBB'), priv('BBB')]), []);
  assert.deepEqual(on([fm, smcOf('a', 'AAA')], [port('AAA'), { id: 'f', name: 'FM-1', unit: 'F' }]), ['a', 'fm1']);
  // One waiting: lit as soon as an unknown unit is plugged in.
  assert.deepEqual(on([smcOf('a', 'AAA'), smcOf('w')], [port('BBB')]), ['w']);
  assert.deepEqual(on([smcOf('a', 'AAA'), smcOf('w')], [port('AAA')]), ['a']);
  // Two waiting and one unknown unit: the left one.
  assert.deepEqual(on([smcOf('w1'), smcOf('w2')], [port('BBB')]), ['w1']);
  assert.deepEqual(on([smcOf('w1'), smcOf('w2')], [port('BBB'), port('CCC')]), ['w1', 'w2']);
  assert.deepEqual(on([smcOf('w1')], []), []);
});

test('new devices: the FM-1 by its plain name and id, pads numbered, tied to a unit when one is given', () => {
  const fm1 = layouts.fm1, smc = layouts['smc-pad-pocket'];
  assert.deepEqual(newInstance([], fm1), { id: 'fm1', layout: 'fm1', name: 'FM-1', shift: 0, channel: null });
  const first = newInstance([], smc);
  assert.equal(first.name, 'SMC-PAD Pocket 1');
  assert.equal('unit' in first, false);
  const second = newInstance([DEFAULT_INSTANCES[1]], smc, [], { unit: 'BBB' });
  assert.deepEqual([second.name, second.unit], ['SMC-PAD Pocket 2', 'BBB']);
  // A number that is free again is taken.
  assert.equal(newInstance([{ ...DEFAULT_INSTANCES[1], name: 'SMC-PAD Pocket 2' }], smc).name, 'SMC-PAD Pocket 1');
  // What was assigned to a deleted one comes back.
  const profiles = [{ bindings: { 'smc-1/pad.1': {}, 'fm1/btn.FX': {} } }];
  assert.equal(newInstance([], smc, profiles).id, 'smc-1');
  assert.equal(newInstance([], fm1, profiles).id, 'fm1');
});

test('plugged in with no device: asked about by model, then by unit; not while a device waits for its unit', () => {
  const port = unit => ({ id: unit, name: SMC_PORT, unit });
  const fmPort = { id: 'f', name: 'FM-1', unit: 'F' };
  const fm = DEFAULT_INSTANCES[0];
  const told = (inst, ports) => unknownPlugged(inst, layouts, ports).map(u => [u.newKind?.id ?? null, u.newUnit?.id ?? null, u.unit]);
  assert.deepEqual(told([fm], []), []);
  // No pad registered: the model, once, whatever is plugged in of it.
  assert.deepEqual(told([fm], [fmPort, port('AAA'), port('BBB'), { id: 'p', name: 'SINCO SMC-PAD Pocket-Private', unit: 'AAA' }]), [['smc-pad-pocket', null, 'AAA']]);
  // The FM-1 has no device: asked about, with no unit (it is one only).
  assert.deepEqual(told([smcOf('a', 'AAA')], [fmPort, port('AAA')]), [['fm1', null, null]]);
  // Every pad is tied to its unit: each other unit is asked about.
  assert.deepEqual(told([fm, smcOf('a', 'AAA')], [fmPort, port('AAA'), port('BBB'), port('CCC')]), [[null, 'smc-pad-pocket', 'BBB'], [null, 'smc-pad-pocket', 'CCC']]);
  // One still waits: the first signal ties it, nothing is asked.
  assert.deepEqual(told([fm, smcOf('a', 'AAA'), smcOf('w')], [port('AAA'), port('BBB'), port('CCC')]), []);
  // No unit on the ports (Windows): a second pad is not told from the first by plugging it in.
  assert.deepEqual(told([fm, smcOf('a')], [{ id: '1', name: 'SMC-PAD Pocket' }, { id: '2', name: '2- SMC-PAD Pocket' }]), []);
});

test('a device that was turned down is asked about again after it was unplugged, not before', () => {
  const pad = (unit, since) => ({ id: unit, name: SMC_PORT, unit, since });
  const fmPort = since => ({ id: 'f', name: 'FM-1', since });
  const fm = askKey('fm1', null), aaa = askKey('smc-pad-pocket', 'AAA'), smc = askKey('smc-pad-pocket', null);
  const before = [fmPort(10), pad('AAA', 20)];
  const asked = Object.fromEntries([fm, aaa].map(key => [key, pluggedSince(key, layouts, before)]));
  const left = ports => Object.keys(stillAsked(asked, layouts, ports));
  // Another device comes or goes: what stays plugged in is not asked about again.
  assert.deepEqual(left([...before, pad('BBB', 30)]), [fm, aaa]);
  assert.deepEqual(left([fmPort(10), pad('BBB', 30)]), [fm]);
  assert.deepEqual(left([]), []);
  // Unplugged and plugged in again, also while nobody looked (the window was closed), or Patty was started again.
  assert.deepEqual(left([fmPort(40), pad('AAA', 20)]), [aaa]);
  // No unit on the ports (Windows without a serial number): by model.
  const named = since => [{ id: '1', name: '2- SMC-PAD Pocket', since }];
  const byModel = { [smc]: pluggedSince(smc, layouts, named(5)) };
  assert.deepEqual(Object.keys(stillAsked(byModel, layouts, named(5))), [smc]);
  assert.deepEqual(Object.keys(stillAsked(byModel, layouts, named(6))), []);
});

test('a device never plugged in before is asked about once, also with the question turned off', () => {
  const pad = (unit, since) => ({ id: unit ?? 'x', name: SMC_PORT, unit, since });
  const smc = layouts['smc-pad-pocket'], { fm1 } = layouts;
  const A = metKey(smc, 'AAA');
  const ask = (found, ports, o) => shouldAsk(found, { always: false, asked: {}, met: [], ...o }, layouts, ports);
  const second = { newUnit: smc, unit: 'AAA' }, kind = unit => ({ newKind: smc, unit });
  assert.equal(ask(second, [pad('AAA', 1)]), true);
  assert.equal(ask(second, [pad('AAA', 2)], { met: [A] }), false);
  // On: again each time it is plugged in.
  assert.equal(ask(second, [pad('AAA', 2)], { met: [A], asked: { [A]: [1] }, always: true }), true);
  assert.equal(ask(second, [pad('AAA', 1)], { met: [A], asked: { [A]: [1] }, always: true }), false);
  // Another unit of a model that was turned down is a new one, while the first stays plugged in too.
  const asked = { [askKey(smc.id, null)]: [1] }, both = [pad('AAA', 1), pad('BBB', 2)];
  for (const always of [true, false]) {
    assert.equal(ask(kind('BBB'), both, { met: [A], asked, always }), true);
    assert.equal(ask(kind('AAA'), both, { met: [A], asked, always }), false);
  }
  assert.equal(unknownPlugged([], layouts, both, [A])[0].unit, 'BBB');
  // Its unit could not be read when it was asked about.
  assert.equal(ask(kind('AAA'), [pad('AAA', 1)], { met: [askKey(smc.id, null)], asked }), false);
  // By model where no unit is told, and for the FM-1.
  assert.equal(ask(kind(null), [pad(undefined, 5)], { met: [askKey(smc.id, null)] }), false);
  assert.equal(ask({ newKind: fm1, unit: null }, [{ id: 'f', name: 'FM-1', unit: 'F', since: 1 }], { met: [askKey('fm1', null)] }), false);
});

test('a device counts as plugged in before only when it was, not for being in the list', () => {
  const smcOf = unit => ({ id: 's', layout: 'smc-pad-pocket', name: 'S', shift: 0, channel: null, unit });
  const pad = unit => ({ id: 'p', name: SMC_PORT, unit });
  assert.deepEqual(connectedKeys(DEFAULT_INSTANCES, layouts, []), []);
  assert.deepEqual(connectedKeys(DEFAULT_INSTANCES, layouts, [{ id: 'f', name: 'FM-1', unit: 'F' }]), ['layout:fm1']);
  assert.deepEqual(connectedKeys([smcOf('AAA')], layouts, [pad('AAA'), pad('BBB')]), ['unit:AAA']);
  assert.deepEqual(connectedKeys([smcOf()], layouts, [pad()]), ['layout:smc-pad-pocket']);
});

test('nothing is called missing until a device was plugged in once', () => {
  const both = DEFAULT_INSTANCES;
  assert.equal(everConnected(both, new Set(), false), false);
  assert.equal(everConnected(both, new Set(['fm1']), false), true);
  assert.equal(everConnected(both, new Set(), true), true);
  assert.equal(everConnected([{ id: 'smc-1', layout: 'smc-pad-pocket', unit: '123' }], new Set(), false), true);
});
