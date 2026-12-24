import test from 'node:test';
import assert from 'node:assert/strict';
import { firmwareNotice, staysClosed } from '../src/js/firmware-notice.js';

test('only an FM-1 whose firmware needs something gets a notice', () => {
  for (const kind of ['old', 'stock', 'unsupported']) {
    const fm1 = { kind, name: 'FM-1_051', layoutId: 'fm1' };
    assert.ok(firmwareNotice(fm1).text);
    assert.equal(firmwareNotice({ ...fm1, layoutId: 'smc-pad-pocket' }), null);
    assert.equal(firmwareNotice({ ...fm1, closed: 'FM-1_051' }), null);
    assert.equal(firmwareNotice({ ...fm1, skipped: 'FM-1_051' }), null);
  }
  for (const kind of [null, undefined, 'toString']) assert.equal(firmwareNotice({ kind, name: 'FM-1_006', layoutId: 'fm1' }), null);
  // Closing it for one firmware says nothing about the next that gets old.
  assert.ok(firmwareNotice({ kind: 'old', name: 'FM-1_006', layoutId: 'fm1', closed: 'FM-1_051', skipped: 'FM-1_051' }));
});

test('the page that explains how to write is never offered for V16', () => {
  assert.equal(firmwareNotice({ kind: 'unsupported', name: 'FM-1_016', layoutId: 'fm1' }).page, false);
  assert.equal(firmwareNotice({ kind: 'stock', name: 'FM-1_015', layoutId: 'fm1' }).page, true);
});

test('only the notice of an FM-1 that works stays closed', () => {
  assert.deepEqual(['old', 'stock', 'unsupported'].map(staysClosed), [true, false, false]);
});
