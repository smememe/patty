#!/bin/bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
FIXTURE="$(mktemp -d)"
trap 'rm -rf "$FIXTURE"' EXIT
REPO="$FIXTURE/test repo"
BIN="$FIXTURE/bin"
mkdir -p "$REPO/src-tauri/scripts" "$BIN"
cp "$ROOT_DIR/src-tauri/scripts/build-mac.sh" "$REPO/src-tauri/scripts/"

cat >"$BIN/mock" <<'MOCK'
#!/bin/bash
set -euo pipefail
tool="${0##*/}"
case "$tool" in
  xcrun) step="$1 $2" ;;
  codesign) step="$tool $1" ;;
  *) step="$tool" ;;
esac
echo "$step" >>"$TRACE"
case "$step" in
  security)
    echo '  1) mock-hash "Developer ID Application: MOCK_SIGNER (MOCK_TEAM)"'
    ;;
  tauri)
    [ "$APPLE_SIGNING_IDENTITY" = mock-hash ]
    case "$SCENARIO" in
      no_flag|after_separator)
        [ "$APPLE_PASSWORD/$APPLE_API_KEY/$APPLE_CERTIFICATE" = mock/mock/mock ]
        ;;
      *)
        [ -z "${APPLE_PASSWORD+x}${APPLE_API_KEY+x}${APPLE_CERTIFICATE+x}" ]
        ;;
    esac
    printf '%s\n' "$@" >"$TAURI_ARGS"
    echo 'mock build output with MOCK_SIGNER'
    if [ "$SCENARIO" = build_failure ]; then
      echo 'MOCK_BUILD_ERROR' >&2
      exit 42
    fi
    mkdir -p "$APP/Contents/_CodeSignature"
    touch -t 203701010000 "$APP/Contents/_CodeSignature/CodeResources"
    case "$SCENARIO" in
      dmg|stale_dmg)
        mkdir -p "${APP%/macos/Patty.app}/dmg"
        mtime=203701010000
        if [ "$SCENARIO" = stale_dmg ]; then mtime=200001010000; fi
        touch -t "$mtime" "${APP%/macos/Patty.app}/dmg/Patty.dmg"
        ;;
    esac
    ;;
  "codesign --verify")
    [ "$*" = "--verify --deep --strict $APP" ]
    ;;
  "codesign -dvv")
    [ "$2" = "$APP" ]
    printf '%s\n' 'Authority=Developer ID Application: MOCK_SIGNER (MOCK_TEAM)' \
      'TeamIdentifier=MOCK_TEAM' 'Timestamp=mock' '(runtime)' >&2
    ;;
  "notarytool history")
    [ "$#" -eq 4 ]
    [ "$3" = --keychain-profile ]
    [ "$4" = "$EXPECTED_PROFILE" ]
    if [ "$SCENARIO" = no_auth ]; then echo 'MOCK_AUTH_DETAIL' >&2; exit 1; fi
    ;;
  ditto)
    [ "$#" -eq 5 ]
    [ "$1 $2 $3" = '-c -k --keepParent' ]
    [ "$4" = "$APP" ]
    touch "$5"
    ;;
  "notarytool submit")
    [ "$#" -eq 10 ]
    [ -f "$3" ]
    [ "$4" = --keychain-profile ]
    [ "$5" = "$EXPECTED_PROFILE" ]
    [ "${*:6}" = '--wait --timeout 30m --output-format json' ]
    case "$SCENARIO" in
      invalid|invalid_nonzero)
        printf '{"id":"%s","status":"Invalid"}\n' "$SUBMISSION_ID"
        if [ "$SCENARIO" = invalid_nonzero ]; then exit 1; fi
        exit 0
        ;;
      submit_failure) echo 'MOCK_SUBMIT_ERROR' >&2; exit 1 ;;
    esac
    printf '{"id":"%s","status":"Accepted"}\n' "$SUBMISSION_ID"
    ;;
  "notarytool log")
    [ "$#" -eq 5 ]
    [ "$3" = "$SUBMISSION_ID" ]
    [ "$4" = --keychain-profile ]
    [ "$5" = "$EXPECTED_PROFILE" ]
    echo '{"issues":[{"message":"Mock invalid signature: MOCK_SIGNER (MOCK_TEAM)"}]}'
    ;;
  "stapler staple")
    [ "$3" = "$APP" ]
    if [ "$SCENARIO" = staple_failure ]; then echo 'MOCK_STAPLE_ERROR' >&2; exit 1; fi
    ;;
  "stapler validate")
    [ "$3" = "$APP" ]
    ;;
  spctl)
    [ "$*" = "--assess --type execute $APP" ]
    ;;
  *) exit 99 ;;
esac
MOCK
chmod +x "$BIN/mock"
for tool in security tauri codesign xcrun ditto spctl; do
  ln -s mock "$BIN/$tool"
done

export PATH="$BIN:/usr/bin:/bin"
export TMPDIR="$FIXTURE/tmp"
export TRACE="$FIXTURE/trace" TAURI_ARGS="$FIXTURE/tauri_args"
export SUBMISSION_ID=00000000-0000-0000-0000-000000000001
export APPLE_PASSWORD=mock APPLE_API_KEY=mock APPLE_CERTIFICATE=mock
mkdir "$TMPDIR"
OUTPUT="$FIXTURE/output"
unset PATTY_NOTARY_PROFILE

run_case() {
  export SCENARIO="$1"
  local expected_exit="$2" expected_trace="$3" expected_message="$4" result=0
  shift 4
  : >"$TRACE"
  : >"$TAURI_ARGS"
  /bin/bash "$REPO/src-tauri/scripts/build-mac.sh" "$@" >"$OUTPUT" 2>&1 || result=$?
  if [ "$result" -ne "$expected_exit" ] ||
    ! diff -u <(printf '%s\n' "$expected_trace") "$TRACE" ||
    ! grep -qF -- "$expected_message" "$OUTPUT" ||
    [ -n "$(ls -A "$TMPDIR")" ]; then
    echo "FAIL: $SCENARIO (exit $result, expected $expected_exit)" >&2
    cat "$OUTPUT" >&2
    ls -A "$TMPDIR" >&2
    exit 1
  fi
  echo "PASS: $SCENARIO"
}

legacy_trace=$'security\ntauri\ncodesign --verify\ncodesign -dvv'
signed_trace=$'notarytool history\n'"$legacy_trace"
submitted_trace="$signed_trace"$'\nditto\nnotarytool submit'
staple_trace="$submitted_trace"$'\nstapler staple'
success_trace="$staple_trace"$'\nstapler validate\nspctl'
export APP="src-tauri/target/release/bundle/macos/Patty.app"
export EXPECTED_PROFILE=patty-notary
cd "$REPO"
APP="$REPO/$APP"

run_case success 0 "$success_trace" '公証済み' --notarize
diff -u <(printf '%s\n' build --bundles app) "$TAURI_ARGS"
run_case build_failure 42 $'notarytool history\nsecurity\ntauri' 'MOCK_BUILD_ERROR' --notarize
grep -qF 'mock build output with MOCK_SIGNER' "$OUTPUT"
run_case no_auth 1 'notarytool history' 'MOCK_AUTH_DETAIL' --notarize
grep -qF 'エラー: 公証プロファイル' "$OUTPUT"
run_case invalid 1 "$submitted_trace"$'\nnotarytool log' 'Mock invalid signature: MOCK_SIGNER (MOCK_TEAM)' --notarize
run_case invalid_nonzero 1 "$submitted_trace"$'\nnotarytool log' '状態: Invalid' --notarize
run_case submit_failure 1 "$submitted_trace" 'MOCK_SUBMIT_ERROR' --notarize
grep -qF '状態: 不明' "$OUTPUT"
run_case staple_failure 1 "$staple_trace" 'MOCK_STAPLE_ERROR' --notarize
grep -qF 'エラー: 公証チケットの添付' "$OUTPUT"
run_case no_flag 0 "$legacy_trace" '公証はまだ'
diff -u <(printf '%s\n' build --bundles app) "$TAURI_ARGS"
run_case after_separator 0 "$legacy_trace" '公証はまだ' -- --notarize --debug
diff -u <(printf '%s\n' build -- --notarize --debug) "$TAURI_ARGS"

export PATTY_NOTARY_PROFILE='another mock profile'
EXPECTED_PROFILE="$PATTY_NOTARY_PROFILE"
APP="$REPO/src-tauri/target/mock-target/debug/bundle/macos/Patty.app"
run_case stale_dmg 0 "$success_trace" '公証済み' --target=mock-target --notarize --debug -- --notarize
diff -u <(printf '%s\n' build --target=mock-target --debug -- --notarize) "$TAURI_ARGS"
run_case dmg 1 $'notarytool history\nsecurity\ntauri' 'エラー: 今回生成した DMG は未公証' \
  --notarize --target=mock-target --debug --bundles dmg
