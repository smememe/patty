import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createHistory } from '../src/js/wip-history.js';

test('each settled change is a step, and steps go back and forward', () => {
  const h = createHistory();
  h.rebase({ parts: 0, view: 0 });
  h.settle({ parts: 1, view: 0 });
  h.settle({ parts: 1, view: 0 });
  h.settle({ parts: 1, view: 5 });
  assert.deepEqual(h.undo(), { view: 0 });
  assert.deepEqual(h.undo(), { parts: 0 });
  assert.equal(h.undo(), null);
  assert.deepEqual(h.redo(), { parts: 1 });
  assert.deepEqual(h.redo(), { view: 5 });
  assert.equal(h.redo(), null);
});

test('a new change ends what could be put forward, and one passed over makes no step', () => {
  const h = createHistory();
  h.rebase({ parts: 0 });
  h.settle({ parts: 1 });
  h.undo();
  h.rebase({ parts: 0 });
  h.settle({ parts: 2 });
  assert.equal(h.redo(), null);
  h.rebase({ parts: 9 });
  h.settle({ parts: 9 });
  assert.deepEqual(h.undo(), { parts: 0 });
  assert.equal(h.undo(), null);
});

test('the steps of a group can be forgotten, and only the latest are kept', () => {
  const h = createHistory(2);
  h.rebase({ parts: 0, view: 0 });
  h.settle({ parts: 1, view: 0 });
  h.settle({ parts: 2, view: 0 });
  h.settle({ parts: 3, view: 7 });
  h.forget('view');
  assert.deepEqual(h.undo(), { parts: 2 });
  assert.deepEqual(h.undo(), { parts: 1 });
  assert.equal(h.undo(), null);
});
