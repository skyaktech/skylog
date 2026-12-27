#!/usr/bin/env bash
# Opens a downloaded Skylog on a Mac that has never had it, as a person does.
# Only for CI: see clean-mac.sh.
#
# scripts/try-download.sh ZIP FOLDER_FOR_SCREENSHOTS
set -euo pipefail
. "$(dirname "$0")/clean-mac.sh"
[ $# -eq 2 ] || fail "usage: scripts/try-download.sh ZIP FOLDER_FOR_SCREENSHOTS"
screenshots="$2"
mkdir -p "$screenshots"

[ ! -e "$app" ] || fail "this Mac has a Skylog"
echo "ok   - this Mac has never had Skylog"

# Browsers mark each download, and macOS checks an app with that mark. Archive
# Utility, which unpacks a zip after a double click, hands the mark on.
downloads="$HOME/Downloads"
zip="$downloads/$(basename "$1")"
mkdir -p "$downloads"
cp "$1" "$zip"
xattr -w com.apple.quarantine "0083;$(printf %x "$(date +%s)");Safari;$(uuidgen)" "$zip"
open -a "Archive Utility" "$zip"
for _ in {1..60}; do
  [ ! -e "$downloads/Skylog.app" ] || break
  sleep 0.5
done
[ -e "$downloads/Skylog.app" ] || fail "the zip was not unpacked"
sleep 2 # It may still be writing.
mv "$downloads/Skylog.app" "$app"
xattr -p com.apple.quarantine "$app" || fail "the app is not marked as downloaded"
codesign --verify --deep --strict "$app" || fail "macOS would say that the app is damaged"
echo "ok   - it unpacks to an app that is whole"

[[ "$(spctl --status 2>&1)" == *"assessments enabled"* ]] || fail "this Mac does not check downloads"
assessment="$(spctl --assess --type execute -vv "$app" 2>&1)" || fail "macOS refuses the app: $assessment"
echo "$assessment"
[[ "$assessment" == *"source=Notarized Developer ID"* ]] || fail "Apple has not checked the app"
xcrun stapler validate "$app" || fail "the app opens only with a network"
echo "ok   - Apple has checked the app"

open "$app" & # It waits until the question is answered.
opening=$!
sleep 10
screencapture -x "$screenshots/1-question.png"
answer_question
wait "$opening" || fail "macOS does not open the app"
sleep 5
running || fail "Skylog does not run"
echo "ok   - macOS asks only once whether to open it"
pkill -f "$program"
sleep 2
! running || fail "Skylog does not quit"

echo "hello from a log" >"$HOME/hello.log"
open -a Skylog "$HOME/hello.log" || fail "macOS does not open a log with Skylog"
shown=
for _ in {1..30}; do
  shown="$(title 2>/dev/null)" || shown=
  [ "$shown" != hello.log ] || break
  sleep 1
done
screencapture -x "$screenshots/2-log.png"
running || fail "Skylog does not run"
[ "$shown" = hello.log ] || fail "the title of the window is \"$shown\", not hello.log"
echo "ok   - Skylog shows a log"
