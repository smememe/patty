import { test } from 'node:test';
import assert from 'node:assert/strict';
import { WIP_WORK_SIDE, workSize } from '../src/js/wip-limits.js';

test('small pictures stay as they are', () => {
  assert.deepEqual(workSize(1900, 1400), { w: 1900, h: 1400 });
  assert.deepEqual(workSize(2000, 2000), { w: 2000, h: 2000 });
});
test('large pictures shrink to 2000 on the long side', () => {
  assert.equal(WIP_WORK_SIDE, 2000);
  assert.deepEqual(workSize(4441, 6213), { w: 1430, h: 2000 });
  assert.deepEqual(workSize(8000, 100), { w: 2000, h: 25 });
  assert.deepEqual(workSize(2001, 1000), { w: 2000, h: 1000 });
});
