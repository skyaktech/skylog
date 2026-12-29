#!/usr/bin/env bash
# Runs the gates here and tells GitHub what they gave, as the check gates/linux
# or gates/macos of the commit. Run it in a clone of the repository, at a commit
# that origin has as the newest of a branch, with nothing changed.
set -euo pipefail
unset CDPATH

fail() {
  echo "confirm-gates.sh: $1" >&2
  exit 1
}

[ $# -eq 0 ] || {
  echo "usage: scripts/confirm-gates.sh, without arguments" >&2
  exit 2
}
case "$(uname -s)" in
  Linux) context=gates/linux ;;
  Darwin) context=gates/macos ;;
  *) fail "this runs on Linux and macOS only." ;;
esac
# The repository it is run in, which need not be the one of this script.
root="$(git rev-parse --show-toplevel)"
cd "$root"
commit="$(git rev-parse HEAD)"

# Whatever the settings of git say, new files count.
changes() {
  git status --porcelain --untracked-files=normal
}

# All of this before the gates, which take minutes.
changed="$(changes)"
[ -z "$changed" ] || fail "something is changed or new, and the commit does not have it. Commit it first."
# Whatever the settings of git say, no branch goes that GitHub no longer has: it
# may be the last name of a commit.
git fetch -q --no-prune origin || fail "git fetch failed, so it is not known what GitHub has."
branches="$(git for-each-ref --points-at "$commit" refs/remotes/origin)"
[ -n "$branches" ] || fail "this commit is the newest of no branch on GitHub. Run git push first, or switch to the newest."
gh auth status >/dev/null || fail "this needs a login at GitHub. Install gh, and run: gh auth login"
[ -f .skymill/gates.sh ] && [ -x .skymill/gates.sh ] ||
  fail "there is no .skymill/gates.sh in $root that can be run."
if [ "$context" = gates/linux ]; then
  [ "$(id -u)" != 0 ] || fail "the tests fail as root, who may read and write every file. Run this as another user."
  tmp="${TMPDIR:-/tmp}"
  file="$(mktemp "$tmp/confirm-gates.XXXXXX")" || fail "no file can be made in $tmp. Set TMPDIR to another folder."
  holds=yes
  truncate -s 17T "$file" || holds=no
  rm -f "$file"
  [ "$holds" = yes ] ||
    fail "$tmp holds no file of 16 TiB, which the tests make. Set TMPDIR to a folder on a tmpfs."
fi

# Gates that a person stops have not failed.
trap 'exit 130' INT
SECONDS=0
if .skymill/gates.sh; then
  state=success result=passed
else
  state=failure result=failed
fi
description="$result on $(uname -m) in $((SECONDS / 60)) min"

changed="$(changes)"
[ -z "$changed" ] && [ "$(git rev-parse HEAD)" = "$commit" ] ||
  fail "something changed while the gates ran, so they may not tell of the commit. Nothing was posted. Start again."

# gh fills in {owner} and {repo}.
gh api --method POST "repos/{owner}/{repo}/statuses/$commit" \
  -f "state=$state" -f "context=$context" -f "description=$description" >/dev/null ||
  fail "the gates $result, but that was not posted to GitHub. What went wrong is above."

echo "$context: $state for ${commit:0:7}, $description"
[ "$state" = success ]
