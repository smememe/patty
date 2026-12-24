#!/bin/sh
# cargo runner (macOS, development only): signs the freshly built binary with the local
# "Apple Development" certificate before running it, so the Accessibility permission given to
# Patty survives rebuilds. Without such a certificate the binary runs unsigned as before.
bin="$1"
if command -v codesign >/dev/null 2>&1 && security find-identity -v -p codesigning 2>/dev/null | grep -q "Apple Development"; then
  codesign --force --sign "Apple Development" --identifier com.smememe.patty "$bin" >/dev/null 2>&1 \
    || echo "dev-run: codesign failed; running unsigned" >&2
fi
exec "$@"
