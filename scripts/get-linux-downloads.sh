#!/usr/bin/env bash
# Has CI build the downloads for Linux of a version from a commit, and try
# them. Once that has passed, it gets the four files of that run into FOLDER.
#
# usage: scripts/get-linux-downloads.sh VERSION COMMIT FOLDER
#
#   POLL_SECONDS   between two looks for the run that it started (default: 5)
set -euo pipefail
unset CDPATH

usage() {
  cat >&2 <<'END'
usage: scripts/get-linux-downloads.sh VERSION COMMIT FOLDER
  VERSION is three numbers, such as 1.2.3
  COMMIT is the full hash of a commit that GitHub has, 40 hex digits
END
  exit 2
}
[ $# -eq 3 ] || usage
version="$1" commit="$2"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || usage
[[ "$commit" =~ ^[0-9a-fA-F]{40}$ ]] || usage
case "$3" in
  '' | -*) usage ;;
esac

fail() {
  echo "get-linux-downloads.sh: $1" >&2
  exit 1
}

workflow=linux-downloads.yml
runs=https://github.com/skyaktech/skylog/actions
gh auth status >/dev/null || fail "this needs a login at GitHub. Install gh, and run: gh auth login"

# The numbers of the runs for this version and commit, the newest first. A pull
# request may name its run as it likes, so only those started by hand count. In
# JSON a quote within a title has a backslash before it, so none looks like this.
list_runs() {
  local list
  list="$(gh run list --workflow "$workflow" --event workflow_dispatch --json databaseId,displayTitle)" || return 1
  { grep -oE "\"databaseId\":[0-9]+,\"displayTitle\":\"Linux downloads ${version//./[.]} $commit\"" <<<"$list" || true; } |
    sed 's/^"databaseId":\([0-9]*\),.*/\1/'
}

before="$(list_runs)" || fail "gh run list failed, so nothing was started. Try again."
# Before CI works for half an hour.
mkdir -p -- "$3"
folder="$(cd -- "$3" && pwd)"
gh workflow run "$workflow" --ref main -f "version=$version" -f "commit=$commit" >&2 ||
  fail "CI did not start to build the files for Linux. What gh says is above."

echo "CI builds the files for Linux and tries them, which takes a while." >&2
run=''
for _ in {1..60}; do
  sleep "${POLL_SECONDS:-5}"
  # One look that fails is no reason to give up.
  now="$(list_runs)" || continue
  for id in $now; do
    grep -qxF -- "$id" <<<"$before" || { run="$id"; break 2; }
  done
done
[ -n "$run" ] ||
  fail "CI did not start to build the files for Linux, or does not show the run. Look at $runs/workflows/$workflow, and start again."

gh run watch "$run" --exit-status >&2 ||
  fail "the run for Linux failed, or could not be watched to its end. See what went wrong, and start again: $runs/runs/$run"

work="$(mktemp -d "$folder/.get-linux-downloads.XXXXXX")"
trap 'rm -rf "${work:?}"' EXIT
gh run download "$run" --name linux-x86_64 --name linux-aarch64 --dir "$work" >&2 ||
  fail "the artifacts of the run could not be downloaded. Start again, or get them by hand: $runs/runs/$run"

files=()
for arch in x86_64 aarch64; do
  for kind in tar.gz AppImage; do
    file="Skylog-$version-linux-$arch.$kind"
    [ -f "$work/linux-$arch/$file" ] || fail "the artifacts do not have $file. See what the run made: $runs/runs/$run"
    files+=("$work/linux-$arch/$file")
  done
done
# Only once all four are there.
mv -f "${files[@]}" "$folder/"
for file in "${files[@]}"; do
  echo "$folder/${file##*/}"
done
