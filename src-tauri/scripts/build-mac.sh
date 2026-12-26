#!/usr/bin/env bash
# Build Patty for macOS, signed with the "Developer ID Application" certificate in the keychain.
# Extra arguments go to `tauri build` (default: --bundles app).
# Use --notarize to notarize the app with a keychain profile.
#
# The certificate is looked up here instead of being named in tauri.conf.json, so no personal
# name ends up in the repository. An "Apple Development" certificate is never used: it must not
# be on anything that is handed out.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/../.." && pwd)"

fail() {
  echo "エラー: $*" >&2
  exit 1
}

notarize=false
parse_options=true
build_args=()
for arg in "$@"; do
  if "$parse_options"; then
    case "$arg" in
      --notarize) notarize=true; continue ;;
      --) parse_options=false ;;
    esac
  fi
  build_args+=("$arg")
done
set -- ${build_args[@]+"${build_args[@]}"}

if "$notarize"; then
  NOTARY_PROFILE="${PATTY_NOTARY_PROFILE:-patty-notary}"
  if ! history_output="$(xcrun notarytool history --keychain-profile "$NOTARY_PROFILE" </dev/null 2>&1)"; then
    printf '%s\n' "$history_output" >&2
    fail '公証プロファイルを確認できません。notarytool store-credentials でキーチェーンに登録し、PATTY_NOTARY_PROFILE（既定: patty-notary）、キーチェーンのロック、ネット接続を確認してください。'
  fi
fi

IDENTITY="$(security find-identity -v -p codesigning | awk '/"Developer ID Application: /{print $2; exit}')"
if [ -z "$IDENTITY" ]; then
  echo "エラー: 配布用の証明書 (Developer ID Application) がキーチェーンにありません。" >&2
  exit 1
fi

if [ "$#" -eq 0 ]; then
  set -- --bundles app
fi

# The app lands in a folder named after --target and --debug. Look only there, so an app left by
# an earlier build is never the one that gets checked.
TARGET=""
PROFILE="release"
prev=""
for arg in "$@"; do
  case "$prev" in
    --target|-t) TARGET="$arg" ;;
  esac
  case "$arg" in
    --target=*) TARGET="${arg#--target=}" ;;
    --debug|-d) PROFILE="debug" ;;
    --) break ;;
  esac
  prev="$arg"
done
BUNDLE_PATH="src-tauri/target/${TARGET:+$TARGET/}$PROFILE/bundle"
APP_PATH="$ROOT_DIR/$BUNDLE_PATH/macos/Patty.app"
STARTED="$(mktemp)"
trap 'rm -f "$STARTED"' EXIT
if "$notarize"; then
  WORK_DIR=""
  trap 'rm -f "$STARTED"; if [ -n "$WORK_DIR" ]; then rm -rf "$WORK_DIR"; fi' EXIT
  trap 'exit 129' HUP
  trap 'exit 130' INT
  trap 'exit 143' TERM
fi

cd "$ROOT_DIR"
# Messages of a panic name the source files: leave the name of the user who builds out of the program.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=home"
export PATH="$ROOT_DIR/node_modules/.bin:$PATH"
if ! command -v tauri >/dev/null 2>&1; then
  echo "エラー: tauri が見つかりません。npm install を実行してください。" >&2
  exit 1
fi
if "$notarize"; then
  echo "署名付きのアプリをビルドしています。"
  (
    # Prevent Tauri from using its own signing and notarization credentials.
    unset APPLE_ID APPLE_PASSWORD APPLE_TEAM_ID APPLE_API_KEY APPLE_API_ISSUER APPLE_API_KEY_PATH
    unset APPLE_CERTIFICATE APPLE_CERTIFICATE_PASSWORD
    APPLE_SIGNING_IDENTITY="$IDENTITY" tauri build "$@"
  )
  for dmg in "$BUNDLE_PATH"/dmg/*.dmg; do
    if [ -f "$dmg" ] && [ "$dmg" -nt "$STARTED" ]; then
      fail "今回生成した DMG は未公証です。--notarize はアプリのみ対応しています。--bundles app で再実行してください。"
    fi
  done
else
  APPLE_SIGNING_IDENTITY="$IDENTITY" tauri build "$@"
fi

if [ ! -d "$APP_PATH" ]; then
  echo "エラー: ビルドしたアプリが見つかりません: $APP_PATH" >&2
  exit 1
fi

if [ ! "$APP_PATH/Contents/_CodeSignature/CodeResources" -nt "$STARTED" ]; then
  echo "エラー: アプリが今回作られた物ではありません: $APP_PATH" >&2
  exit 1
fi

codesign --verify --deep --strict "$APP_PATH"
INFO="$(codesign -dvv "$APP_PATH" 2>&1)" || {
  result=$?
  if "$notarize"; then printf '%s\n' "$INFO" >&2; fi
  exit "$result"
}
for want in 'Authority=Developer ID Application: ' 'Timestamp=' '(runtime)'; do
  if ! grep -qF "$want" <<<"$INFO"; then
    echo "エラー: 署名が配布用になっていません ($want がありません)。" >&2
    exit 1
  fi
done

if "$notarize"; then
  WORK_DIR="$(mktemp -d)"
  ZIP_PATH="$WORK_DIR/Patty.zip"
  SUBMISSION="$WORK_DIR/submission.json"
  ditto -c -k --keepParent "$APP_PATH" "$ZIP_PATH" || fail "公証用 ZIP の作成に失敗しました。"

  echo "公証に送信しています（審査の待機は最長30分）。"
  submitted=true
  xcrun notarytool submit "$ZIP_PATH" --keychain-profile "$NOTARY_PROFILE" \
    --wait --timeout 30m --output-format json >"$SUBMISSION" || submitted=false
  status="$(plutil -extract status raw -o - "$SUBMISSION" 2>/dev/null)" || status=""
  if ! "$submitted" || [ "$status" != Accepted ]; then
    cat "$SUBMISSION" >&2
    id="$(plutil -extract id raw -o - "$SUBMISSION" 2>/dev/null)" || id=""
    case "$status" in
      Accepted|Invalid|Rejected|"In Progress") ;;
      *) status="不明" ;;
    esac
    echo "エラー: 公証が完了しませんでした（状態: ${status}）。" >&2
    if [[ "$id" =~ ^[[:xdigit:]]{8}-[[:xdigit:]]{4}-[[:xdigit:]]{4}-[[:xdigit:]]{4}-[[:xdigit:]]{12}$ ]]; then
      echo "公証の提出 ID: $id" >&2
      if ! xcrun notarytool log "$id" --keychain-profile "$NOTARY_PROFILE" >&2; then
        echo "エラー: 公証ログを取得できませんでした。" >&2
      fi
    fi
    exit 1
  fi

  xcrun stapler staple "$APP_PATH" || fail "公証チケットの添付に失敗しました。"
  xcrun stapler validate "$APP_PATH" || fail "公証チケットの検証に失敗しました。"
  spctl --assess --type execute "$APP_PATH" || fail "Gatekeeper の検査に失敗しました。"
  echo "公証済みのアプリができました。"
  echo "$APP_PATH"
  exit 0
fi

echo ""
echo "署名済みのアプリができました (公証はまだ):"
echo "$APP_PATH"
