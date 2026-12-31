// The texts of the app: `node tools/i18n_texts.mjs` puts every Japanese text of the code into src/locales/en.json,
// keeps the translations that are there, and takes out the texts the code no longer has. Empty: not translated yet.
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { ICON_GROUPS } from '../src/js/icon-data.js';

const ROOT = new URL('../', import.meta.url);
const ENGLISH = new URL('src/locales/en.json', ROOT);
const JAPANESE = /[\u3040-\u30ff\u4e00-\u9fff]/;
const read = file => readFileSync(new URL(file, ROOT), 'utf8');
const filesIn = (dir, ending) => readdirSync(new URL(dir, ROOT), { recursive: true })
  .filter(name => name.endsWith(ending)).sort().map(name => dir + name.replaceAll('\\', '/'));

/** The end of the string or template that starts at `at`, and its key. */
function jsText(source, at) {
  const quote = source[at];
  let key = '', values = 0;
  for (let i = at + 1; i < source.length; i++) {
    if (source[i] === '\\') { key += source.slice(i, i + 2); i++; }
    else if (source[i] === quote) return { key: unescaped(key), end: i + 1 };
    else if (quote === '`' && source.startsWith('${', i)) {
      key += `{${values++}}`;
      i = valueEnd(source, i + 2);
    } else key += source[i];
  }
  throw new Error(`A text without an end: ${source.slice(at, at + 40)}`);
}

/** The closing brace of a `${` value, past the strings and the templates in it. */
function valueEnd(source, from) {
  for (let i = from, depth = 0; i < source.length; i++) {
    if (`'"\``.includes(source[i])) i = jsText(source, i).end - 1;
    else if (source[i] === '{') depth++;
    else if (source[i] === '}' && depth-- === 0) return i;
  }
  throw new Error('A value without an end');
}

const unescaped = text => text.replace(/\\(n|t|u\{([0-9a-f]+)\}|u([0-9a-f]{4})|[^])/gi, (_, c, braced, four) => (
  c === 'n' ? '\n' : c === 't' ? '\t' : braced || four ? String.fromCodePoint(parseInt(braced ?? four, 16)) : c));

const decoded = html => html.replace(/&(amp|lt|gt|quot|#39|nbsp);/g, (_, name) => ({ amp: '&', lt: '<', gt: '>', quot: '"', '#39': "'", nbsp: '\u00a0' })[name]);

export const jsTexts = source => [...source.matchAll(/(?<![\w$.])tr(?:\((?=['"])|(?=`))/g)]
  .map(m => jsText(source, m.index + m[0].length).key).filter(key => JAPANESE.test(key));

export function htmlTexts(source) {
  const page = source.replace(/<!--[^]*?-->/g, '').replace(/<(script|style)[^]*?<\/\1>/g, '');
  return [...page.matchAll(/>([^<]+)</g), ...page.matchAll(/ (?:title|aria-label|placeholder|alt|data-tip)="([^"]*)"/g)]
    .map(m => decoded(m[1]).trim()).filter(text => JAPANESE.test(text));
}

/** The app's own part of a Rust file: without its modules of tests. */
export const withoutTests = source => source.replace(/#\[cfg\(test\)\]\s*mod \w+ \{[^]*?\n\}/g, '');

export const rustTexts = source => [...withoutTests(source).matchAll(/(?:(?<![\w.])t\(|\btf!\(|const \w+: &str =)\s*"((?:\\.|[^"\\])*)"/g)]
  .map(m => unescaped(m[1].replace(/\\\n\s*/g, ''))).filter(key => JAPANESE.test(key));

export function everyText() {
  const pages = ['src/index.html', 'src/lcd.html', 'src/wip.html'], scripts = ['src/main.js', 'src/lcd-page.js', 'src/wip-page.js', ...filesIn('src/js/', '.js')];
  return [...new Set([
    ...pages.flatMap(file => htmlTexts(read(file))), ...scripts.flatMap(file => jsTexts(read(file))),
    ...ICON_GROUPS.flatMap(g => [g.label, ...g.items.map(it => it.ja)]),
    ...filesIn('src-tauri/src/', '.rs').flatMap(file => rustTexts(read(file))),
  ])];
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const had = JSON.parse(readFileSync(ENGLISH, 'utf8')), texts = everyText();
  writeFileSync(ENGLISH, `${JSON.stringify(Object.fromEntries(texts.map(key => [key, had[key] ?? ''])), null, 2)}\n`);
  const gone = Object.keys(had).filter(key => !texts.includes(key) && had[key]);
  console.log(`${texts.length} texts, ${texts.filter(key => !had[key]).length} to translate`);
  if (gone.length) console.log(`Taken out with their translations:\n${gone.join('\n')}`);
}
