import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { DEFAULT_INSTANCES } from '../src/js/devices.js';
import { foundDevices, withColors } from '../src/js/first-device.js';

const layouts = Object.fromEntries(['fm1', 'smc-pad-pocket'].map(id => [id, JSON.parse(readFileSync(new URL(`../src/layouts/${id}.json`, import.meta.url), 'utf8'))]));
const found = (...names) => foundDevices(DEFAULT_INSTANCES, layouts, names.map(name => ({ name }))).map(d => d.id);

test('what is plugged in is found, and nothing else', () => {
  assert.deepEqual(found(), []);
  assert.deepEqual(found('IAC Driver Bus 1'), []);
  assert.deepEqual(found('FM-1'), ['fm1']);
  assert.deepEqual(found('SMC-PAD Pocket', 'FM-1').sort(), ['fm1', 'smc-1']);
});

test('two units of a model are found once', () => {
  assert.deepEqual(found('FM-1', 'FM-1'), ['fm1']);
});

test('only the device whose color was chosen changes', () => {
  const [fm1, smc] = withColors(DEFAULT_INSTANCES, { fm1: 'x' });
  assert.equal(fm1.color, 'x');
  assert.equal(smc, DEFAULT_INSTANCES[1]);
});
