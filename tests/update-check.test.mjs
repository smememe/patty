import test from 'node:test';
import assert from 'node:assert/strict';
import { startUpdateChecks } from '../src/js/update-check.js';

const HOUR = 60 * 60 * 1000;
const settle = () => new Promise(r => setImmediate(r));

test('checks at start, retries a failure an hour later, then once a day', async () => {
  let time = 0;
  let tick;
  let fail = true;
  let checks = 0;
  const seen = [];
  const warn = console.warn;
  console.warn = () => {};
  try {
    const stop = startUpdateChecks({
      check: async () => { checks++; if (fail) throw new Error('offline'); return { hasUpdate: true }; },
      onInfo: info => seen.push(info),
      now: () => time,
      setTimer: fn => { tick = fn; return 7; },
      clearTimer: id => { assert.equal(id, 7); tick = null; },
    });
    await settle();
    assert.equal(checks, 1);
    assert.equal(seen.length, 0);
    fail = false;
    for (time = HOUR; time <= 24 * HOUR; time += HOUR) { tick(); await settle(); }
    assert.equal(checks, 2);
    assert.equal(seen.length, 1);
    time = 25 * HOUR;
    tick(); await settle();
    assert.equal(checks, 3);
    stop();
    assert.equal(tick, null);
  } finally {
    console.warn = warn;
  }
});
