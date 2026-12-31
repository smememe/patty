import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { fill, lookUp, templateKey, tr } from '../src/js/i18n.js';
import { everyText, htmlTexts, jsTexts, rustTexts, withoutTests } from '../tools/i18n_texts.mjs';

const read = file => readFileSync(new URL(`../${file}`, import.meta.url), 'utf8');
const JAPANESE = /[\u3040-\u30ff\u4e00-\u9fff]/;
const english = JSON.parse(read('src/locales/en.json'));

test('Japanese reads as it is written', () => {
  const n = 3, name = '$&';
  assert.equal(tr('保存'), '保存');
  assert.equal(tr`${n}枚の「${name}」\n終わり`, '3枚の「$&」\n終わり');
});

test('a translation puts the values where it wants them, and one that is missing stays Japanese', () => {
  const key = templateKey`${1}の${2}`;
  assert.equal(key, '{0}の{1}');
  const pack = { lang: 'en', texts: { [key]: '{1} of {0}', 隠す: '' } };
  assert.equal(fill(lookUp(key, pack), ['{1}', '$&']), '$& of {1}');
  assert.equal(lookUp('隠す', pack), '隠す');
  assert.equal(lookUp('開く', pack), '開く');
});

test('the texts are found in the three kinds of file', () => {
  assert.deepEqual(jsTexts("tr('あ\\'い') + tr`${tr('中')}と${a ? `x${b}` : '}'}` + str('ん') + tr(name)"), ["あ'い", '{0}と{1}', '中']);
  assert.deepEqual(htmlTexts('<!-- 注 --><p title="題">\n 本文 &amp; </p>'), ['本文 &', '題']);
  assert.deepEqual(rustTexts('const A: &str = "定数"; t("一\\n二"); tf!(\n "{}個: {e}", n; e = e); eprintln!("記録");'), ['定数', '一\n二', '{}個: {e}']);
});

test('en.json has every text of the code (node tools/i18n_texts.mjs)', () => {
  assert.deepEqual(Object.keys(english).sort(), everyText().sort());
});

test('a translation has the same values as its text', () => {
  const values = text => [...text.matchAll(/\{\w*\}/g)].map(m => m[0]).sort();
  for (const [key, text] of Object.entries(english)) {
    if (text) assert.deepEqual(values(text), values(key), key);
  }
});

// What stays Japanese: the stand-in for the backend in a browser, the screen of the FM-1 (it has a setting of its own
// for English), what the text action types, the line breaking, and names that are only compared.
const STAYS = {
  'src/main.js': /^\s*(\{ (id|title|kind|pid): |getConfig: |tryAction: |\? \{ id: '0|: \{ id: '0)|件の画像をダウンロードしました`/,
  'src/js/lcd-draw.js': /WEEK|english/, 'src/js/lcd-state.js': /_TEXT = /, 'src/js/render.js': /new Set\(/,
  'src/js/shrink-worker.js': /知らない仕事/, 'src/js/text-template.js': /WEEKDAYS_JA|token: /,
  'src/js/icon-data.js': /./, 'src/js/language.js': /name: /, 'src/js/icon-search.js': /./,
  'src-tauri/src/actions.rs': /WEEKDAYS_JA/, 'src-tauri/src/config.rs': /共通プロファイル/, 'src-tauri/src/lcd/draw.rs': /./,
  'src-tauri/src/menus.rs': /"システム"/, 'src-tauri/src/sender.rs': /"システム"/, 'src-tauri/src/i18n.rs': /./,
};

test('no text of the screen goes past the translations', () => {
  const scripts = ['main.js', 'lcd-page.js', 'wip-page.js', ...readdirSync(new URL('../src/js', import.meta.url)).map(f => `js/${f}`)]
    .filter(f => f.endsWith('.js')).map(f => `src/${f}`);
  const rust = readdirSync(new URL('../src-tauri/src', import.meta.url), { recursive: true }).filter(f => f.endsWith('.rs')).map(f => `src-tauri/src/${f.replaceAll('\\', '/')}`);
  const missed = [];
  for (const file of [...scripts, ...rust]) {
    let source = read(file);
    if (file.endsWith('.rs')) {
      source = withoutTests(source)
        .replace(/((?<![\w.])t\(|\btf!\(|const \w+: &str =|eprintln!\()\s*"(?:\\.|[^"\\])*"/g, '').replace(/\/\/[^\n]*/g, '');
    } else {
      source = source.replace(/\/\*[^]*?\*\//g, '').replace(/(^|\s)\/\/[^\n]*/g, '$1').replace(/console\.\w+\([^\n]*/g, '')
        .replace(/\btr(\('(?:\\.|[^'\\])*'\)|`(?:\\.|[^`\\])*`)/g, '');
    }
    missed.push(...source.split('\n').filter(line => JAPANESE.test(line) && !STAYS[file]?.test(line)).map(line => `${file}: ${line.trim()}`));
  }
  assert.deepEqual(missed, []);
});
