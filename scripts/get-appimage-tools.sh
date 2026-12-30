#!/usr/bin/env bash
# Gets what scripts/make-linux.sh makes an AppImage with, for the architecture
# it runs on: FOLDER/appimagetool and FOLDER/runtime.
set -euo pipefail
unset CDPATH

usage() {
  echo "usage: scripts/get-appimage-tools.sh FOLDER" >&2
  exit 2
}
[ $# -eq 1 ] || usage
case "$1" in
  '' | -*) usage ;;
esac

fail() {
  echo "get-appimage-tools.sh: $1" >&2
  exit 1
}

# With a new version come new sums: those that GitHub tells for the files of
# the release.
releases=https://github.com/AppImage
arch="$(uname -m)"
case "$arch" in
  x86_64)
    tool_sum=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
    runtime_sum=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
    ;;
  aarch64)
    tool_sum=f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158
    runtime_sum=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444
    ;;
  *) fail "there are downloads for x86_64 and aarch64 only, not for $arch" ;;
esac

mkdir -p -- "$1"
folder="$(cd -- "$1" && pwd)"
rm -f "$folder/appimagetool" "$folder/runtime"
work="$(mktemp -d "$folder/.get-appimage-tools.XXXXXX")"
trap 'rm -rf "${work:?}"' EXIT

# get NAME URL SUM
get() {
  curl -fsSL --retry 3 -o "$work/$1" "$2" || fail "could not get $2"
  local sum
  sum="$(sha256sum <"$work/$1")"
  [ "${sum%% *}" = "$3" ] ||
    fail "$2 has another SHA-256 than the one in this script: ${sum%% *}, not $3. Do not use it."
}
get appimagetool "$releases/appimagetool/releases/download/1.9.1/appimagetool-$arch.AppImage" "$tool_sum"
get runtime "$releases/type2-runtime/releases/download/20251108/runtime-$arch" "$runtime_sum"

# Only once both are right.
chmod 755 "$work/appimagetool"
mv "$work/appimagetool" "$work/runtime" "$folder/"
