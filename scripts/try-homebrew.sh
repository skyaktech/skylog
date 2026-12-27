#!/usr/bin/env bash
# Installs Skylog with Homebrew on a Mac that has never had it, as the README
# says, updates it and removes it. Only for CI: see clean-mac.sh.
#
# scripts/try-homebrew.sh FOLDER_FOR_SCREENSHOTS VERSION_OR_ZIP
#
# A version comes from the tap on GitHub. Nobody can download a draft, so its
# zip comes from a tap on this Mac.
set -euo pipefail
. "$(dirname "$0")/clean-mac.sh"
[ $# -eq 2 ] || fail "usage: scripts/try-homebrew.sh FOLDER_FOR_SCREENSHOTS VERSION_OR_ZIP"
scripts="$(cd "$(dirname "$0")" && pwd)"
screenshots="$1"
version="$2"
zip=
if [ -f "$version" ]; then
  zip="$(cd "$(dirname "$version")" && pwd)/$(basename "$version")"
  version="$(basename "$zip" .zip)"
  version="${version#Skylog-}"
fi
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "\"$2\" is neither a version nor the zip of one"
mkdir -p "$screenshots"

# Has the tap on this Mac say that the zip is this version.
offer() {
  "$scripts/make-cask.sh" "$1" "$zip" "file://$zip" >"$tap/Casks/skylog.rb"
  git -C "$tap" add Casks/skylog.rb
  git -C "$tap" -c user.name=CI -c user.email=ci@example.com commit -q -m "skylog $1"
}

# Waits until the window shows the log, and keeps a screenshot of it.
wait_for_log() {
  local shown=
  for _ in {1..30}; do
    shown="$(title 2>/dev/null)" || shown=
    [ "$shown" != hello.log ] || break
    sleep 1
  done
  screencapture -x "$screenshots/$1"
  running || fail "Skylog does not run"
  [ "$shown" = hello.log ] || fail "the title of the window is \"$shown\", not hello.log"
}

[ ! -e "$app" ] || fail "this Mac has a Skylog"
! command -v skylog || fail "this Mac has a skylog command"
echo "ok   - this Mac has never had Skylog"

brew update --quiet
brew --version
if [ -n "$zip" ]; then
  tap="$(mktemp -d)"
  mkdir "$tap/Casks"
  git -C "$tap" init -q -b main
  offer "$version"
  brew tap skyaktech/tap "$tap"
fi
install="$(grep -m 1 '^brew install ' "$scripts/../README.md")" || fail "README.md has no command for Homebrew"
echo "$install"
$install || fail "Homebrew does not install Skylog"
installed="$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")" || fail "there is no app"
[ "$installed" = "$version" ] || fail "this is version $installed, not $version"
codesign --verify --deep --strict "$app" || fail "macOS would say that the app is damaged"
hash -r # Bash remembers where a command is.
[ "$(command -v skylog)" = "$(brew --prefix)/bin/skylog" ] || fail "skylog is not the command of Homebrew"
echo "ok   - Homebrew installs the app and the command"

echo "hello from a log" >"$HOME/hello.log"
skylog "$HOME/hello.log" & # It runs until Skylog quits.
sleep 10
screencapture -x "$screenshots/1-started.png"
# The command starts the program itself, and macOS then has no question, as CI
# has shown. If it has one after all, a person clicks Open.
if question >/dev/null 2>&1; then
  answer_question
  echo "ok   - macOS asks the usual question"
else
  echo "ok   - macOS has no question for the command"
fi
wait_for_log 2-log.png
echo "ok   - the command shows a log"

if [ -n "$zip" ]; then
  old="$(pgrep -f "$program")"
  offer 1000.0.0
  brew update --quiet
  # Homebrew opens the new Skylog as Finder would, and waits for it. macOS then
  # asks its question, which the command did not need, and a person clicks Open.
  brew upgrade skyaktech/tap/skylog &
  upgrade=$!
  for _ in {1..120}; do
    ! question >/dev/null 2>&1 || break
    kill -0 "$upgrade" 2>/dev/null || break
    sleep 1
  done
  sleep 2
  screencapture -x "$screenshots/3-question.png"
  if question >/dev/null 2>&1; then
    answer_question
    echo "ok   - macOS asks the usual question after the update"
  elif kill -0 "$upgrade" 2>/dev/null; then
    fail "Homebrew does not finish the update, and macOS asks nothing"
  fi
  wait "$upgrade" || fail "Homebrew does not update Skylog"
  brew list --cask --versions skylog | grep -Fx "skylog 1000.0.0" || fail "Homebrew has not updated Skylog"
  wait_for_log 4-updated.png
  ! pgrep -f "$program" | grep -Fx "$old" || fail "the Skylog of before the update still runs"
  echo "ok   - an update restarts Skylog with its tabs"
fi

brew uninstall --cask skyaktech/tap/skylog || fail "Homebrew does not remove Skylog"
hash -r
[ ! -e "$app" ] || fail "Homebrew leaves the app behind"
! command -v skylog || fail "Homebrew leaves the command behind"
! running || fail "Skylog still runs"
echo "ok   - Homebrew removes Skylog again"
