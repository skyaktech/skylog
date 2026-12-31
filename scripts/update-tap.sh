#!/usr/bin/env bash
# Puts a published version, such as 1.2.3, into the tap of Skyak Tech, where
# Homebrew finds it, and has CI install it. Only a person runs this.
set -euo pipefail
unset CDPATH

fail() {
  echo "update-tap.sh: $1" >&2
  exit 1
}

# Whether the version $1 is lower than $2.
is_older() {
  local IFS=. i
  local -a one=($1) other=($2)
  for i in 0 1 2; do
    # In base 10, also with a zero in front.
    if ((10#${one[i]} != 10#${other[i]})); then
      ((10#${one[i]} < 10#${other[i]}))
      return
    fi
  done
  return 1
}

back=
if [ "${1:-}" = --back ]; then
  back=yes
  shift
fi
version="${1:-}"
[ $# -eq 1 ] && [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || {
  cat >&2 <<'USAGE'
usage: scripts/update-tap.sh [--back] VERSION

  --back    also puts an older version in place of a newer one, to take back a
            bad release
  VERSION   three numbers, such as 1.2.3
USAGE
  exit 2
}
[ "$version" != 0.0.0 ] || fail "0.0.0 is only a trial, and is never published. Take the version of a release."
address="https://github.com/skyaktech/skylog/releases/download/v$version/Skylog-$version.zip"
runs="https://github.com/skyaktech/skylog/actions/workflows/try-homebrew.yml"
cd "$(dirname "$0")/.."

# All of this before the tap is changed.
gh auth status >/dev/null || fail "this needs a login at GitHub. Install gh, and run: gh auth login"
work="$(mktemp -d)"
trap 'rm -rf "${work:?}"' EXIT
# Without a login, as Homebrew does it. So this fails for a draft.
curl -fsSL -o "$work/Skylog.zip" "$address" ||
  fail "nobody can download $address. Check that the version is published and the repository is public."
tap="$work/tap"
gh repo clone skyaktech/homebrew-tap "$tap" ||
  fail "the tap skyaktech/homebrew-tap could not be cloned. CONTRIBUTING.md says what this Mac needs for it."

# To Homebrew any other version is an update, also an older one.
cask="$tap/Casks/skylog.rb"
if [ -z "$back" ] && [ -e "$cask" ]; then
  there="$(sed -n 's/^  version "\([0-9]*\.[0-9]*\.[0-9]*\)"$/\1/p' "$cask")"
  [ -n "$there" ] || fail "Casks/skylog.rb in the tap has no version that this can read. Look at it first."
  ! is_older "$version" "$there" ||
    fail "the tap has $there, which is newer, and brew upgrade would put everybody back to $version. To take $there back, run: scripts/update-tap.sh --back $version"
fi

mkdir -p "$tap/Casks"
scripts/make-cask.sh "$version" "$work/Skylog.zip" >"$cask"
git -C "$tap" add Casks/skylog.rb
if git -C "$tap" diff --cached --quiet; then
  echo "The tap has $version already."
else
  git -C "$tap" commit -q -m "skylog $version" ||
    fail "git could not commit, and says why above. The tap on GitHub is as it was."
  git -C "$tap" push -q origin HEAD:main ||
    fail "git push failed, so the tap on GitHub is as it was. CONTRIBUTING.md says what this Mac needs for it."
fi

gh workflow run try-homebrew.yml --ref main --repo skyaktech/skylog -f "version=$version" ||
  fail "the tap has $version, but CI did not start to try it. Start it by hand: $runs"
echo "CI now installs Skylog with Homebrew on a Mac that has never had it. Watch it here:"
echo "$runs"
