"""Saves what the drawing of the app (src/js/lcd-draw.js) makes of every sample, as out/<engine>/<name>.png.

The engine is the one of Patty on macOS (WKWebView, through wkwebview.swift) by default, or Chromium (through Playwright):
  python3 tools/lcd-compare/shots.py              -> out/js (WKWebView)
  python3 tools/lcd-compare/shots.py chromium   -> out/chromium
Then draw the same in Rust and count the pixels that differ:
  cd src-tauri && cargo test --lib lcd::draw::tests::compare_with_the_page -- --ignored --nocapture
"""
import base64, functools, http.server, json, pathlib, subprocess, sys, threading

here = pathlib.Path(__file__).resolve().parent
root = here.parent.parent
engine = sys.argv[1] if len(sys.argv) > 1 else "webkit"
out = here / "out" / ("chromium" if engine == "chromium" else "js")
out.mkdir(parents=True, exist_ok=True)


class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Quiet, directory=str(root)))
threading.Thread(target=server.serve_forever, daemon=True).start()
url = f"http://127.0.0.1:{server.server_address[1]}/tools/lcd-compare/page.html"
try:
    if engine == "chromium":
        from playwright.sync_api import sync_playwright

        with sync_playwright() as p:
            browser = p.chromium.launch()
            page = browser.new_page()
            page.set_default_timeout(30_000)
            page.on("pageerror", lambda e: print("page error:", e))
            page.goto(url)
            page.wait_for_function("window.ready === true")
            got = page.evaluate("window.shoot()")
            browser.close()
    else:
        result = here / "out" / "webkit.json"
        result.parent.mkdir(parents=True, exist_ok=True)
        subprocess.run(["swift", str(here / "wkwebview.swift"), url, str(result)], check=True, timeout=300)
        got = json.loads(result.read_text())
finally:
    server.shutdown()

for name, url in got["shots"].items():
    (out / f"{name}.png").write_bytes(base64.b64decode(url.split(",", 1)[1]))
(out / "measures.json").write_text(json.dumps({"agent": got["agent"], "measures": got["measures"]}, ensure_ascii=False, indent=1))
print(f"{len(got['shots'])} shots in {out}\n{got['agent']}")
