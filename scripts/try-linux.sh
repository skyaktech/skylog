#!/usr/bin/env bash
# Tries downloads of Skylog for Linux on a system that has never had it, as a
# person does. What runs in the container is scripts/try/run.sh.
set -euo pipefail
unset CDPATH

usage() {
  cat >&2 <<'USAGE'
scripts/try-linux.sh IMAGE FOLDER_FOR_SCREENSHOTS FILE...

  IMAGE   a Linux of Docker, such as ubuntu:24.04, for the architecture of FILE
  FILE    a .tar.gz or an .AppImage of scripts/make-linux.sh

Each file gets a new container, and a screenshot in the folder. Needs Docker.
USAGE
  exit 2
}
fail() {
  echo "try-linux.sh: $1" >&2
  exit 1
}

[ $# -ge 3 ] || usage
image="$1" screenshots="$2"
shift 2
for file in "$@"; do
  case "$file" in
    *.tar.gz | *.AppImage) ;;
    *)
      echo "try-linux.sh: neither a .tar.gz nor an .AppImage: $file" >&2
      usage
      ;;
  esac
done
for file in "$@"; do
  [ -f "$file" ] || fail "no such file: $file"
done
command -v docker >/dev/null || fail "this needs docker, and there is none in PATH."

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
mkdir -p -- "$screenshots"
screenshots="$(cd -- "$screenshots" && pwd)"
container=''
clean_up() {
  [ -z "$container" ] || docker rm -f "$container" >/dev/null 2>&1 || true
}
trap clean_up EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

failed=''
for file in "$@"; do
  name="$(basename -- "$file")"
  file="$(cd -- "$(dirname -- "$file")" && pwd)/$name"
  picture="$screenshots/${image//[^a-zA-Z0-9.]/-}-$name.png"
  rm -f "$picture"
  echo "=== $name on $image ==="
  container="$(docker create --init "$image" bash /try/run.sh "/try/$name")" ||
    fail "docker made no container of $image"
  # Copied and not mounted, so that nothing of the host is in the container.
  docker cp -q "$root/scripts/try" "$container:/try"
  docker cp -q "$file" "$container:/try/$name"
  docker start -a "$container" || failed=yes
  # Also after a failure, if there is one: it may show why.
  docker cp -q "$container:/try/picture.png" "$picture" || failed=yes
  docker rm -f "$container" >/dev/null
  container=''
done
[ -z "$failed" ] || fail "Skylog does not work as it should on $image. See what is above, and the screenshots in $screenshots."
