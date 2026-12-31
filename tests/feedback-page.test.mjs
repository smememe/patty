import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";

const page = await readFile(new URL("../docs/feedback.html", import.meta.url), "utf8");
const script = page.match(/<script>([\s\S]*?)<\/script>/)[1];
const href = page.match(/id="form" href="([^"]+)"/)[1];

function open(search) {
  const link = { href };
  let went;
  const location = { search, replace: (url) => { went = url; } };
  new Function("document", "location", script)({ getElementById: () => link }, location);
  assert.equal(link.href, went);
  return new URL(went);
}

test("the versions reach their questions on the form", () => {
  const url = open("?v=0.1.0&os=Windows+11+%2826100%29");
  assert.equal(url.host, "docs.google.com");
  assert.equal(url.searchParams.get("entry.127206038"), "Windows 11 (26100)");
  assert.equal(url.searchParams.get("entry.1806188643"), "0.1.0");
});

test("without versions the plain form opens, and nothing else is passed on", () => {
  assert.equal(open("").href, href);
  assert.equal(open("?url=https://evil.example&entry.760629538=x").href, href);
});

test("the language picks the form: English for all but Japanese, Japanese when none is told", () => {
  const hrefs = Object.fromEntries([...page.matchAll(/id="(form(?:-en)?)"[^>]* href="([^"]+)"/g)].map(([, id, to]) => [id, to]));
  const opened = (search) => {
    let went;
    const location = { search, replace: (url) => { went = url; } };
    new Function("document", "location", script)({ getElementById: (id) => ({ href: hrefs[id] }) }, location);
    return new URL(went);
  };
  const ja = new URL(hrefs.form).pathname;
  const en = new URL(hrefs["form-en"]).pathname;
  assert.notEqual(ja, en);
  for (const [search, path] of [["", ja], ["?v=1.3.0", ja], ["?lang=ja", ja], ["?lang=en", en], ["?lang=ko", en]]) {
    assert.equal(opened(search).pathname, path, search);
  }
  const url = opened("?v=1.3.1&os=macOS+26.6.2&lang=en");
  assert.equal(url.searchParams.get("hl"), "en");
  assert.equal(url.searchParams.get("entry.1806188643"), "1.3.1");
});
