"""Lays out the start of a WIP image by hand: python3 tools/wip-arrange/serve.py, then http://127.0.0.1:8796/

Shows the app's own page (src/wip.html) with arrange.js added, and writes what lies there to src/js/wip-layouts.js.
None of this folder is in the app.
"""
import json
import os
import re
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer

HERE = os.path.dirname(os.path.abspath(__file__))
SRC = os.path.join(HERE, '..', '..', 'src')
LAYOUTS = os.path.join(SRC, 'js', 'wip-layouts.js')
PORT = 8796
HOSTS = {f'127.0.0.1:{PORT}', f'localhost:{PORT}'}
HEAD = """// Written by tools/wip-arrange: what lies on a WIP image before anything is changed, for each taste.
// `at` is the corner or side it belongs to (-1, 0 or 1 across and down), and `inset` how far it is from there, in units of the
// short side: the middle of a stamp, the outer end of a text. `tall` and `wide` are the places in those shapes, where they differ.
// `what` is 'account' or 'day'; the color 'ink' is that of the tone, and 'light' the one for a text on something dark.
export const WIP_LAYOUTS = """


def number(v, low, high):
    return type(v) in (int, float) and low <= v <= high


def checked(rows):
    if not isinstance(rows, list) or len(rows) > 100:
        raise ValueError('not a list')
    for r in rows:
        if not isinstance(r, dict) or set(r) - {'stamp', 'what', 'text', 'font', 'color', 'at', 'inset', 'size', 'angle', 'tall', 'wide'}:
            raise ValueError(f'unknown part: {r!r}')
        if 'stamp' in r and not re.fullmatch(r'[a-z-]+', r['stamp']):
            raise ValueError(f"bad stamp: {r['stamp']!r}")
        for p in (r, r.get('tall', r), r.get('wide', r)):
            if not (len(p['at']) == 2 and all(v in (-1, 0, 1) for v in p['at']) and len(p['inset']) == 2 and all(number(v, -2, 2) for v in p['inset'])
                    and number(p['size'], 0.01, 1) and number(p.get('angle', 0), -360, 360)):
                raise ValueError(f'bad place: {p!r}')
    for what in ('account', 'day'):
        if sum(r.get('what') == what for r in rows) != 1:
            raise ValueError('アカウント名と日付は1つずつ残してください')
    return rows


def write(taste, rows):
    with open(LAYOUTS, encoding='utf-8') as f:
        layouts = json.loads(f.read().split('export const WIP_LAYOUTS = ', 1)[1].rstrip().rstrip(';'))
    if taste not in layouts:
        raise ValueError(f'unknown taste: {taste!r}')
    layouts[taste] = checked(rows)
    body = ',\n'.join(f'  {json.dumps(t)}: [\n' + ',\n'.join('    ' + json.dumps(r, ensure_ascii=False) for r in rs) + '\n  ]' for t, rs in layouts.items())
    with open(LAYOUTS + '.tmp', 'w', encoding='utf-8') as f:
        f.write(HEAD + '{\n' + body + '\n};\n')
    os.replace(LAYOUTS + '.tmp', LAYOUTS)


class Handler(SimpleHTTPRequestHandler):
    def __init__(self, *args):
        super().__init__(*args, directory=SRC)

    def end_headers(self):
        self.send_header('Cache-Control', 'no-store')
        super().end_headers()

    def reply(self, status, kind, body):
        self.send_response(status)
        self.send_header('Content-Type', kind)
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        path, _, query = self.path.partition('?')
        if path == '/' and 'arrange' not in query:
            self.send_response(302)
            self.send_header('Location', '/?arrange')
            self.end_headers()
        elif path == '/':
            with open(os.path.join(SRC, 'wip.html'), encoding='utf-8') as f:
                page = f.read()
            self.reply(200, 'text/html; charset=utf-8', page.replace('</body>', '<script type="module" src="/__arrange.js"></script>\n</body>', 1).encode())
        elif path == '/__arrange.js':
            with open(os.path.join(HERE, 'arrange.js'), 'rb') as f:
                self.reply(200, 'text/javascript; charset=utf-8', f.read())
        else:
            super().do_GET()

    def do_POST(self):
        # Another site open in the browser must not write here.
        if self.path != '/__layout' or self.headers.get('Host') not in HOSTS or self.headers.get('Content-Type') != 'application/json':
            self.reply(403, 'text/plain', b'refused')
            return
        try:
            data = json.loads(self.rfile.read(int(self.headers.get('Content-Length', 0))))
            write(data['taste'], data['rows'])
        except (ValueError, KeyError, TypeError) as e:
            self.reply(400, 'text/plain; charset=utf-8', str(e).encode())
            return
        self.reply(200, 'text/plain', b'saved')

    def log_message(self, *args):
        pass


if __name__ == '__main__':
    print(f'http://127.0.0.1:{PORT}/', flush=True)
    ThreadingHTTPServer(('127.0.0.1', PORT), Handler).serve_forever()
