import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { makeLayouts, layoutText } from '../tools/make_layouts.mjs';

test('the layout files are what tools/make_layouts.mjs writes', () => {
  for (const layout of makeLayouts()) {
    const file = readFileSync(new URL(`../src/layouts/${layout.id}.json`, import.meta.url), 'utf8');
    assert.equal(file, layoutText(layout), layout.id);
  }
});
