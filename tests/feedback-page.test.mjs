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
