import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { inOrder } from '../src/js/language.js';

const ids = system => inOrder(system).map(l => l.id);

test('the language of the computer comes first', () => {
  assert.deepEqual(ids('ja'), ['ja', 'en']);
  assert.deepEqual(ids('en'), ['en', 'ja']);
});

test('the page and the app know the same languages', () => {
  const rust = readFileSync(new URL('../src-tauri/src/i18n.rs', import.meta.url), 'utf8');
  const known = rust.match(/const LANGUAGES: \[&str; \d+\] = \[([^\]]*)\]/)[1].match(/\w+/g);
  assert.deepEqual(ids(null).sort(), known.sort());
});
