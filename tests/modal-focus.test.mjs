// node --test tests/modal-focus.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { topModal } from '../src/js/modal-focus.js';

const modals = (...open) => ['perm-modal', 'wip-cover', 'settings-modal', 'rename-modal', 'confirm-modal', 'print-modal']
  .map(id => ({ id, hidden: !open.includes(id) }));

test('the dialog that is stacked highest is the one in use', () => {
  assert.equal(topModal(modals()), null);
  assert.equal(topModal(modals('perm-modal', 'settings-modal')).id, 'settings-modal');
  assert.equal(topModal(modals('settings-modal', 'confirm-modal', 'print-modal')).id, 'confirm-modal');
  assert.equal(topModal(modals('settings-modal', 'confirm-modal', 'wip-cover')).id, 'wip-cover');
});
