#!/usr/bin/env bash
# Puts the notarized Patty.app into a disk image, then signs and notarizes the image too:
#   npm run build:mac -- --notarize && npm run build:dmg
# --not-notarized makes one for testing from an app that is only signed. It gets another name.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/../.." && pwd)"
LAYOUT="$ROOT_DIR/src-tauri/dmg"
BUNDLE="$ROOT_DIR/src-tauri/target/release/bundle"
APP_PATH="${PATTY_DMG_APP:-$BUNDLE/macos/Patty.app}"
OUT_DIR="${PATTY_DMG_OUT:-$BUNDLE/dmg}"

fail() {
  echo "エラー: $*" >&2
  exit 1
}

testing=false
for arg in "$@"; do
  case "$arg" in
    --not-notarized) testing=true ;;
    *) fail "知らない指定です: $arg (使えるもの: --not-notarized)" ;;
  esac
done

[ -d "$APP_PATH" ] || fail "アプリがありません: $APP_PATH"
codesign --verify --deep --strict "$APP_PATH" || fail "アプリの署名を確認できません。"
if ! "$testing"; then
  xcrun stapler validate "$APP_PATH" >/dev/null ||
    fail "アプリがまだ公証されていません。npm run build:mac -- --notarize を先に実行してください。"
  NOTARY_PROFILE="${PATTY_NOTARY_PROFILE:-patty-notary}"
fi

# By its fingerprint: the name of the certificate is not printed or written anywhere (see build-mac.sh).
IDENTITY="$(security find-identity -v -p codesigning | awk '/"Developer ID Application: /{print $2; exit}')"
[ -n "$IDENTITY" ] || fail "配布用の証明書 (Developer ID Application) がキーチェーンにありません。"

VERSION="$(plutil -extract CFBundleShortVersionString raw -o - "$APP_PATH/Contents/Info.plist")"
case "$(lipo -archs "$APP_PATH/Contents/MacOS/patty")" in
  arm64) ARCH=aarch64 ;;
  x86_64) ARCH=x64 ;;
  *) ARCH=universal ;;
esac
NAME="Patty_${VERSION}_${ARCH}.dmg"
if "$testing"; then NAME="test-$NAME"; fi

WORK_DIR="$(mktemp -d)"
MOUNT="$WORK_DIR/mount"
cleanup() {
  if [ -d "$MOUNT" ]; then hdiutil detach "$MOUNT" -quiet >/dev/null 2>&1 || true; fi
  # Never through an image that is still there.
  if ! mount | grep -qF " on $MOUNT " && ! mount | grep -qF " on /private$MOUNT "; then rm -rf "$WORK_DIR"; fi
}
trap cleanup EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

mkdir "$WORK_DIR/files" "$MOUNT"
ditto "$APP_PATH" "$WORK_DIR/files/Patty.app"
ln -s /Applications "$WORK_DIR/files/Applications"
# The picture behind the icons, and their places (src-tauri/dmg/make-layout.py).
mkdir "$WORK_DIR/files/.background"
install -m 644 "$LAYOUT/background.png" "$WORK_DIR/files/.background/background.png"
install -m 644 "$LAYOUT/DS_Store" "$WORK_DIR/files/.DS_Store"
DMG="$WORK_DIR/$NAME"
hdiutil create -quiet -volname Patty -srcfolder "$WORK_DIR/files" -fs HFS+ -format UDZO "$DMG" ||
  fail ".dmg を作れませんでした。"
codesign --sign "$IDENTITY" --timestamp "$DMG" 2>/dev/null || fail ".dmg に署名できませんでした。"

if ! "$testing"; then
  echo ".dmg を公証に送信しています (審査の待機は最長30分)。"
  RESULT="$WORK_DIR/submission.json"
  xcrun notarytool submit "$DMG" --keychain-profile "$NOTARY_PROFILE" \
    --wait --timeout 30m --output-format json >"$RESULT" || true
  status="$(plutil -extract status raw -o - "$RESULT" 2>/dev/null)" || status="不明"
  if [ "$status" != Accepted ]; then
    cat "$RESULT" >&2
    fail ".dmg の公証が完了しませんでした (状態: $status)。"
  fi
  xcrun stapler staple "$DMG" >/dev/null || fail ".dmg に公証チケットを付けられませんでした。"
  spctl --assess --type open --context context:primary-signature "$DMG" ||
    fail ".dmg が Gatekeeper の検査に通りませんでした。"
fi

# What people get is what is inside.
codesign --verify --strict "$DMG" || fail ".dmg の署名を確認できません。"
hdiutil attach "$DMG" -quiet -readonly -nobrowse -noautoopen -mountpoint "$MOUNT" || fail ".dmg を開けません。"
codesign --verify --deep --strict "$MOUNT/Patty.app" || fail ".dmg の中のアプリの署名が壊れています。"
diff -r "$APP_PATH" "$MOUNT/Patty.app" >/dev/null || fail ".dmg の中のアプリが元と違います。"
[ "$(readlink "$MOUNT/Applications")" = /Applications ] || fail ".dmg に「アプリケーション」へのリンクがありません。"
cmp -s "$LAYOUT/background.png" "$MOUNT/.background/background.png" && cmp -s "$LAYOUT/DS_Store" "$MOUNT/.DS_Store" ||
  fail ".dmg に背景がありません。"
if ! "$testing"; then
  xcrun stapler validate "$MOUNT/Patty.app" >/dev/null || fail ".dmg の中のアプリに公証チケットがありません。"
fi
hdiutil detach "$MOUNT" -quiet || fail ".dmg を閉じられませんでした。"

mkdir -p "$OUT_DIR"
mv -f "$DMG" "$OUT_DIR/$NAME"
if "$testing"; then echo "試験用の .dmg ができました (公証なし):"; else echo "公証済みの .dmg ができました:"; fi
echo "$OUT_DIR/$NAME"
