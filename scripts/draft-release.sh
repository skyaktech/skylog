#!/usr/bin/env bash
# Builds and signs a version, such as 1.2.3, has CI build and try the files for
# Linux, uploads all of them to GitHub as a draft, which only maintainers see,
# and has CI try the download for the Mac. A person publishes it.
# The version 0.0.0 is a trial, from any commit that is pushed. Never publish it.
set -euo pipefail
unset CDPATH

fail() {
  echo "draft-release.sh: $1" >&2
  exit 1
}

version="${1:-}"
[ $# -eq 1 ] && [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || {
  echo "usage: scripts/draft-release.sh VERSION, which is three numbers, such as 1.2.3" >&2
  exit 2
}
tag="v$version"
profile="${NOTARY_PROFILE:-skyed}"
runs="https://github.com/skyaktech/skylog/actions/workflows/try-download.yml"
cd "$(dirname "$0")/.."

# Whatever the settings of git say, new files count: cargo may build them.
changes() {
  git status --porcelain --untracked-files=normal
}

# All of this before the build, which takes minutes.
changed="$(changes)"
[ -z "$changed" ] || fail "something is not committed, and the release would not have it. Commit it first."
# Without the branches that are gone from GitHub.
git fetch -q --prune origin || fail "git fetch failed, so it is not known what GitHub has."
commit="$(git rev-parse HEAD)"
if [ "$version" = 0.0.0 ]; then
  branches="$(git for-each-ref --contains "$commit" refs/remotes/origin)"
  [ -n "$branches" ] || fail "GitHub does not have this commit. Run git push first."
else
  [ "$commit" = "$(git rev-parse origin/main)" ] ||
    fail "a release is made from the newest main, and this is another commit. Switch to main and run git pull."
  own="$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' Cargo.toml)"
  [ "$version" = "$own" ] ||
    fail "the version in Cargo.toml is \"$own\", not $version. Change it there first, by a pull request."
fi
gh auth status >/dev/null || fail "this needs a login at GitHub. Install gh, and run: gh auth login"
tags="$(git ls-remote origin "refs/tags/$tag")" || fail "git ls-remote failed, so it is not known what GitHub has."
if [ -n "$tags" ] || answer="$(gh release view "$tag" 2>&1)"; then
  fail "$tag is on GitHub already. If it is a draft, delete it first. If not, take the next version."
fi
# Any other error, such as no network, does not tell that there is none.
[[ "$answer" == *"release not found"* ]] ||
  fail "gh release view failed, so it is not known what GitHub has: $answer"
xcrun notarytool history --keychain-profile "$profile" >/dev/null ||
  fail "Apple does not answer with the keychain profile \"$profile\". CONTRIBUTING.md says how to make it."

# A release has only what is built here.
unset SKYLOG_BINARY
SIGN_AS="Developer ID Application" scripts/make-download.sh "$version" ||
  fail "the download could not be made. What went wrong is above. Nothing was uploaded."
changed="$(changes)"
[ -z "$changed" ] && [ "$(git rev-parse HEAD)" = "$commit" ] ||
  fail "something changed during the build, so the download may not be what the commit has. Start again."

scripts/get-linux-downloads.sh "$version" "$commit" target/download ||
  fail "the files for Linux could not be got. What went wrong is above. Nothing was uploaded."
# That took long, and somebody may have gone on working here. All else of the
# draft was made before.
notes=.github/release-notes.md
git diff --quiet "$commit" -- "$notes" ||
  fail "$notes is no longer that of the commit, and the draft would have the wrong notes. Nothing was uploaded. Bring it back, and start again."

# GitHub makes the tag when the draft is published.
files=("target/download/Skylog-$version.zip")
for arch in x86_64 aarch64; do
  files+=("target/download/Skylog-$version-linux-$arch".{tar.gz,AppImage})
done
gh release create "$tag" "${files[@]}" --draft --target "$commit" \
  --title "Skylog $version" --notes-file "$notes" --generate-notes ||
  fail "the upload failed. If GitHub shows a draft $tag, delete it, and start again."
gh workflow run try-download.yml --ref main -f "tag=$tag" ||
  fail "the draft $tag is on GitHub, but CI did not start to try it. Start it by hand: $runs"

echo "CI now opens the draft on a Mac that has never had Skylog. Watch it here:"
echo "$runs"
if [ "$version" = 0.0.0 ]; then
  echo "This is a trial: delete the draft after that, and never publish it."
else
  echo "Publish the draft only after that has passed. CONTRIBUTING.md says what else to check."
fi
