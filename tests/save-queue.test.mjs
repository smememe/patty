import test from 'node:test';
import assert from 'node:assert/strict';
import { createBindingSaveQueue } from '../src/js/actions-ui.js';

const tick = () => new Promise(r => setTimeout(r, 2));

test('a task that writes whole lists runs after what is waiting and before what comes later', async () => {
  const enqueue = createBindingSaveQueue();
  const order = [];
  const task = name => async () => { order.push(`${name}+`); await tick(); order.push(`${name}-`); };
  enqueue('a', task('a1'));
  enqueue.alone(task('list'));
  enqueue('a', task('a2'));
  enqueue('b', task('b1'));
  enqueue.alone(task('list2'));
  await enqueue.flushAll();
  assert.deepEqual(order.slice(0, 4), ['a1+', 'a1-', 'list+', 'list-']);
  assert.deepEqual(order.slice(4, 8).sort(), ['a2+', 'a2-', 'b1+', 'b1-']);
  assert.deepEqual(order.slice(8), ['list2+', 'list2-'], 'flushAll waits for it too');
  assert.equal(enqueue.hasPending(), false);
});

test('one that fails says so, and holds nothing up', async () => {
  const enqueue = createBindingSaveQueue();
  await assert.rejects(enqueue.alone(async () => { throw new Error('disk full'); }), /disk full/);
  assert.equal(await enqueue('a', async () => 'saved'), 'saved');
  assert.equal(enqueue.hasPending(), false);
});
