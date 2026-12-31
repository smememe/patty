import test from 'node:test';
import assert from 'node:assert/strict';
import { expandTextTemplate, hasDateTimeToken } from '../src/js/text-template.js';

test('expandTextTemplate expands datetime tokens and keeps unknown braces', () => {
  const fixed = new Date(2026, 11, 4, 19, 5, 9); // 2026-12-04 (Fri)
  assert.equal(expandTextTemplate('{datetime}.psd', fixed), '2026-12-04_19-05-09.psd');
  assert.equal(expandTextTemplate('{date} / {time}', fixed), '2026-12-04 / 19-05-09');
  assert.equal(
    expandTextTemplate('{yy}{MM}{dd}_{yyyy}年{MM}月{dd}日({weekday}) {HH}:{mm}', fixed),
    '261204_2026年12月04日(金) 19:05',
  );
  assert.equal(
    expandTextTemplate('sketch_{yyyy}{MM}{dd}_{HH}{mm}{ss}', fixed),
    'sketch_20261204_190509',
  );
  assert.equal(
    expandTextTemplate('plain {unknown} {unclosed', fixed),
    'plain {unknown} {unclosed',
  );
  assert.equal(expandTextTemplate('{{{date}}}', fixed), '{{2026-12-04}}');
});

test('hasDateTimeToken detects known placeholders only', () => {
  assert.equal(hasDateTimeToken('{datetime}.psd'), true);
  assert.equal(hasDateTimeToken('{yy}{MM}{dd}'), true);
  assert.equal(hasDateTimeToken('({weekday})'), true);
  assert.equal(hasDateTimeToken('plain text'), false);
  assert.equal(hasDateTimeToken('{unknown}'), false);
});

test('in English the dates are the ones of the US and the UK, and Japanese keeps its own', async () => {
  const { execFileSync } = await import('node:child_process');
  const presets = lang => JSON.parse(execFileSync(process.execPath, ['--input-type=module', '-e', `
    globalThis.__PATTY_I18N__ = { lang: '${lang}', texts: {} };
    const { TEXT_TOKEN_PRESETS, expandTextTemplate } = await import('./src/js/text-template.js');
    const now = new Date(2026, 11, 4, 19, 5, 9);
    console.log(JSON.stringify([...TEXT_TOKEN_PRESETS.map(p => p.token), '{weekday}'].map(t => expandTextTemplate(t, now))));`],
  { cwd: new URL('..', import.meta.url), encoding: 'utf8' }));
  assert.deepEqual(presets('ja'), ['2026-12-04_19-05-09', '2026-12-04', '261204', '20261204', '2026年12月04日(金)', '19-05-09', '19:05', '金']);
  assert.deepEqual(presets('en'), ['2026-12-04_19-05-09', '2026-12-04', '261204', '20261204', 'Dec 4, 2026', '4 Dec 2026', '12/04/2026', '04/12/2026', '19-05-09', '19:05', 'Fri']);
});
