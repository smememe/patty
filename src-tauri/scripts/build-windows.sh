#!/usr/bin/env bash
# Cross-build Windows x64 NSIS installer and portable ZIP from macOS.
# Requires:
#   - xwin CRT/SDK under ~/.local/share/xwin (override with XWIN_DIR)
#   - LLVM (lld-link, llvm-rc) via Homebrew (/opt/homebrew/opt/llvm/bin)
#   - NSIS (makensis) via Homebrew (`brew install nsis`)
set -euo pipefail

# makensis 3.13 (Homebrew) aborts with std::bad_alloc when no UTF-8 locale is set.
case "${LC_ALL:-${LANG:-}}" in
  *UTF-8*|*utf8*) ;;
  *) export LC_ALL="en_US.UTF-8" ;;
esac

ROOT_DIR="$(cd "$(dirname "$0")/../.." && pwd)"
XWIN_DIR="${XWIN_DIR:-$HOME/.local/share/xwin}"
TARGET="x86_64-pc-windows-msvc"

if [ ! -d "$XWIN_DIR/crt/lib/x86_64" ] || [ ! -d "$XWIN_DIR/sdk/lib/um/x86_64" ] || [ ! -d "$XWIN_DIR/sdk/lib/ucrt/x86_64" ]; then
  echo "エラー: xwin のライブラリが見つかりません: $XWIN_DIR" >&2
  echo "~/.local/share/xwin に xwin を配置するか、XWIN_DIR を指定してください。" >&2
  exit 1
fi

if [ -d "/opt/homebrew/opt/llvm/bin" ]; then
  export PATH="/opt/homebrew/opt/llvm/bin:$PATH"
fi

for cmd in lld-link llvm-rc makensis zip; do
  if ! command -v "$cmd" >/dev/null 2>&1; then
    echo "エラー: $cmd が見つかりません。" >&2
    exit 1
  fi
done

VERSION="$(node -e 'const fs = require("fs"); const c = JSON.parse(fs.readFileSync(process.argv[1], "utf8")); console.log(c.version);' "$ROOT_DIR/src-tauri/tauri.conf.json")"

export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER="lld-link"
export RUSTFLAGS="-L native=$XWIN_DIR/crt/lib/x86_64 -L native=$XWIN_DIR/sdk/lib/um/x86_64 -L native=$XWIN_DIR/sdk/lib/ucrt/x86_64"
# Messages of a panic name the source files: leave the name of the user who builds out of the program.
export RUSTFLAGS="$RUSTFLAGS --remap-path-prefix=$HOME=home"

cd "$ROOT_DIR"
npx tauri build --target "$TARGET" --bundles nsis

RELEASE_DIR="$ROOT_DIR/src-tauri/target/$TARGET/release"
EXE_PATH="$RELEASE_DIR/patty.exe"
NSIS_DIR="$RELEASE_DIR/bundle/nsis"
PORTABLE_DIR="$RELEASE_DIR/bundle/portable"
PORTABLE_ZIP="$PORTABLE_DIR/Patty_${VERSION}_x64-portable.zip"

if [ ! -f "$EXE_PATH" ]; then
  echo "エラー: ビルド済みの patty.exe が見つかりません: $EXE_PATH" >&2
  exit 1
fi

mkdir -p "$PORTABLE_DIR"
STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT

mkdir -p "$STAGE_DIR/Patty"
cp "$EXE_PATH" "$STAGE_DIR/Patty/patty.exe"
cp "$ROOT_DIR/LICENSE" "$STAGE_DIR/Patty/LICENSE"
cp "$ROOT_DIR/THIRD_PARTY_LICENSES.md" "$STAGE_DIR/Patty/THIRD_PARTY_LICENSES.md"

rm -f "$PORTABLE_ZIP"
(cd "$STAGE_DIR" && zip -rq "$PORTABLE_ZIP" Patty)

echo ""
echo "Windows 配布物のビルドが完了しました (v$VERSION):"
ls -lh "$NSIS_DIR"/*.exe "$PORTABLE_ZIP"
