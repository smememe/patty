// The words of the screen. The Japanese text in the code is the key, and `src/locales/<language>.json` has the
// translations; a text without one stays Japanese. The app hands the language and its texts to every page before its
// scripts run (`i18n.rs`). In a browser, `?lang=en` picks one, and `?lang=qps` marks every text that goes through here.

export const PSEUDO = 'qps';

async function textsInBrowser() {
  const lang = globalThis.document && !globalThis.__TAURI__ ? new URLSearchParams(globalThis.location?.search ?? '').get('lang') : null;
  if (!lang || lang === 'ja' || !/^[a-z]{2,3}$/.test(lang)) return null;
  if (lang === PSEUDO) return { lang, texts: {} };
  const response = await fetch(new URL(`../locales/${lang}.json`, import.meta.url));
  if (!response.ok) throw new Error(`No texts for ${lang} (${response.status})`);
  return { lang, texts: await response.json() };
}

const { lang, texts } = globalThis.__PATTY_I18N__ ?? await textsInBrowser() ?? { lang: 'ja', texts: {} };

export { lang };

/** `{0}`, `{1}`… in `text` become `values`: a translation can put them in another order. */
export const fill = (text, values) => text.replace(/\{(\d+)\}/g, (whole, i) => (i in values ? String(values[i]) : whole));

/** How `key` reads in the language of `pack`. */
export const lookUp = (key, pack) => (pack.lang === PSEUDO ? `⟦${key}⟧` : pack.texts[key] || key);

/** The key of a template: its values are `{0}`, `{1}`… */
export const templateKey = strings => strings.reduce((key, part, i) => `${key}{${i - 1}}${part}`);

/** The text in the language of the app: `tr('保存')`, or tr`${n}枚` with values. */
export function tr(text, ...values) {
  if (typeof text === 'string') return lang === 'ja' ? text : lookUp(text, { lang, texts });
  if (lang === 'ja') return String.raw({ raw: text }, ...values);
  return fill(lookUp(templateKey(text), { lang, texts }), values);
}

const HAS_JAPANESE = /[\u3040-\u30ff\u4e00-\u9fff]/;
const SPOKEN = ['title', 'aria-label', 'placeholder', 'alt', 'data-tip'];

/** Translates the texts written in the HTML itself. */
export function translatePage(root) {
  const walker = root.createTreeWalker(root.documentElement, 4 /* NodeFilter.SHOW_TEXT */);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const text = node.data.trim();
    if (HAS_JAPANESE.test(text)) node.data = node.data.replace(text, () => tr(text));
  }
  for (const el of root.querySelectorAll(SPOKEN.map(name => `[${name}]`).join())) {
    for (const name of SPOKEN) {
      const text = el.getAttribute(name);
      if (text && HAS_JAPANESE.test(text)) el.setAttribute(name, tr(text));
    }
  }
  root.documentElement.lang = lang === PSEUDO ? 'en' : lang;
}

// A page is parsed before its module scripts run, and this one runs before the page's own.
if (lang !== 'ja' && globalThis.document) translatePage(document);
