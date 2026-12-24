"""Moves the pieces of the tutorial by hand: python3 tools/tutorial-adjust/serve.py, then http://127.0.0.1:8795/

Shows the app's own screen (src) with adjust.js added, and writes what was moved to src/js/tutorial-layout.js.
None of this folder is in the app.
"""
import json
import os
import re
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer

HERE = os.path.dirname(os.path.abspath(__file__))
SRC = os.path.join(HERE, '..', '..', 'src')
LAYOUT = os.path.join(SRC, 'js', 'tutorial-layout.js')
PORT = 8795
HOSTS = {f'127.0.0.1:{PORT}', f'localhost:{PORT}'}
HEAD = """// Written by tools/tutorial-adjust: how far each piece of the tutorial is moved from its automatic place, [right, down] in px, turned, in degrees, and its size, in percent.
export const OFFSETS = {
"""


def layout(data):
    rows = []
    for piece, at in sorted(data.items()):
        if not re.fullmatch(r'[a-z]+(\.\d\.(art|bubble))?', piece):
            raise ValueError(f'unknown piece: {piece!r}')
        if not (isinstance(at, list) and 2 <= len(at) <= 4 and all(type(v) is int and abs(v) <= 2000 for v in at) and (len(at) < 4 or 20 <= at[3] <= 400)):
            raise ValueError(f'bad place for {piece}: {at!r}')
        while len(at) > 2 and at[-1] == (0, 0, 0, 100)[len(at) - 1]:
            at = at[:-1]
        if any(at):
            rows.append(f"  '{piece}': [{', '.join(map(str, at))}],\n")
    return HEAD + ''.join(rows) + '};\n'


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
        if path == '/' and 'tutorial' not in query:
            self.send_response(302)
            self.send_header('Location', '/?untrusted&tutorial')
            self.end_headers()
        elif path == '/':
            with open(os.path.join(SRC, 'index.html'), encoding='utf-8') as f:
                page = f.read()
            # Before the page's own script, so that the first splash already waits.
            self.reply(200, 'text/html; charset=utf-8', page.replace('<head>', '<head>\n<script type="module" src="/__adjust.js"></script>', 1).encode())
        elif path == '/__adjust.js':
            with open(os.path.join(HERE, 'adjust.js'), 'rb') as f:
                self.reply(200, 'text/javascript; charset=utf-8', f.read())
        else:
            super().do_GET()

    def do_POST(self):
        # Another site open in the browser must not write here.
        if self.path != '/__layout' or self.headers.get('Host') not in HOSTS or self.headers.get('Content-Type') != 'application/json':
            self.reply(403, 'text/plain', b'refused')
            return
        try:
            text = layout(json.loads(self.rfile.read(int(self.headers.get('Content-Length', 0)))))
        except (ValueError, AttributeError) as e:
            self.reply(400, 'text/plain; charset=utf-8', str(e).encode())
            return
        with open(LAYOUT + '.tmp', 'w', encoding='utf-8') as f:
            f.write(text)
        os.replace(LAYOUT + '.tmp', LAYOUT)
        self.reply(200, 'text/plain', b'saved')

    def log_message(self, *args):
        pass


if __name__ == '__main__':
    print(f'http://127.0.0.1:{PORT}/', flush=True)
    ThreadingHTTPServer(('127.0.0.1', PORT), Handler).serve_forever()
