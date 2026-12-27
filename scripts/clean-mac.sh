# What a script needs that tries Skylog on a clean Mac, to be sourced. Only for
# CI: such a script installs Skylog, on a Mac that is thrown away afterwards.
fail() {
  echo "FAIL - $1" >&2
  exit 1
}
[ "${GITHUB_ACTIONS:-}" = true ] || fail "this runs only on GitHub Actions"

app=/Applications/Skylog.app
# In any folder: macOS runs a new app from a hidden one, unless a person has
# moved it in Finder.
program=/Skylog.app/Contents/MacOS/skylog
running() { pgrep -f "$program" >/dev/null; }

# All text in the front window of macOS's own questions about apps.
question() {
  osascript <<'END'
set found to ""
tell application "System Events" to tell window 1 of process "CoreServicesUIAgent"
  repeat with element in (entire contents as list)
    try
      if value of element is not missing value then set found to found & value of element & linefeed
    end try
  end repeat
end tell
return found
END
}

# macOS asks once whether to open an app from the Internet.
answer_question() {
  question | grep "downloaded from the Internet" || fail "macOS does not ask the usual question"
  osascript -e 'tell application "System Events" to click button "Open" of window 1 of process "CoreServicesUIAgent"'
}

# The title of the front window of Skylog.
title() {
  osascript -e 'tell application "System Events" to get name of window 1 of (first process whose bundle identifier is "tech.skyak.skylog")'
}
