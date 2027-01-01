#!/usr/bin/env bash
# Confirms the gates on Linux from any machine with Docker, as a Mac: runs
# scripts/confirm-gates.sh in a container of Ubuntu 24.04, for the newest commit
# that GitHub has of a branch, and so tells GitHub the result as the check
# gates/linux. What runs in the container is scripts/confirm/run.sh.
#
# usage: scripts/confirm-gates-in-docker.sh [BRANCH]
#
#   BRANCH             a branch on GitHub (default: the one that is checked out here)
#   CARGO_BUILD_JOBS   how many compilers run at once, if Docker has too little
#                      memory for one per CPU
#
# The container gets the login of gh on this machine, as GH_TOKEN, and nothing
# of this folder: it has a clone of its own, in the volume skylog-confirm-gates,
# which stays with what was built there. docker volume rm takes it away.
set -euo pipefail
unset CDPATH

fail() {
  echo "confirm-gates-in-docker.sh: $1" >&2
  exit 1
}

[ $# -le 1 ] || {
  echo "usage: scripts/confirm-gates-in-docker.sh [BRANCH]" >&2
  exit 2
}
command -v docker >/dev/null || fail "this needs docker, and there is none in PATH."
docker info >/dev/null 2>&1 || fail "docker does not answer. Start it first."
command -v gh >/dev/null || fail "this needs a login at GitHub. Install gh, and run: gh auth login"

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
branch="${1:-$(git -C "$root" symbolic-ref -q --short HEAD || true)}"
[ -n "$branch" ] || fail "no branch is checked out here. Name one."
# OWNER/REPOSITORY, from either form of the address.
origin="$(git -C "$root" remote get-url origin)" || fail "this clone has no origin."
repository="$(sed -n -E 's#^(git@github\.com:|ssh://git@github\.com/|https://github\.com/)([^/]+/[^/]+)$#\2#p' <<<"${origin%.git}")"
[ -n "$repository" ] || fail "origin is $origin, which is not a repository on GitHub."
GH_TOKEN="$(gh auth token)" || fail "this needs a login at GitHub. Run: gh auth login"
export GH_TOKEN

# A new Dockerfile makes a new image.
image="skylog-confirm:$(cksum <"$root/scripts/confirm/Dockerfile" | tr ' ' -)"
docker image inspect "$image" >/dev/null 2>&1 ||
  docker build -t "$image" "$root/scripts/confirm" >&2 ||
  fail "docker build failed."

# TMPDIR is a tmpfs, which holds the file of 16 TiB that the tests make, and
# runs the programs they write there.
exec docker run --rm --init \
  -e GH_TOKEN -e CARGO_BUILD_JOBS -e TMPDIR=/confirm-tmp \
  --tmpfs /confirm-tmp:rw,exec,mode=1777 \
  -v skylog-confirm-gates:/home/gates \
  -v "$root/scripts/confirm/run.sh:/run.sh:ro" \
  "$image" /run.sh "$repository" "$branch"
