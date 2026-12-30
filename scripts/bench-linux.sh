#!/usr/bin/env bash
# Runs cargo bench with these arguments in a container that has the GPU of this
# machine, which needs Docker and no driver of Vulkan. What runs in the
# container is scripts/bench/run.sh.
#
# usage: scripts/bench-linux.sh [ARGUMENT...]
#
#   DRI_FOLDER   where the GPU is looked for, for tests (default: /dev/dri)
set -euo pipefail
unset CDPATH

fail() {
  echo "bench-linux.sh: $1" >&2
  exit 1
}

command -v docker >/dev/null || fail "this needs docker, and there is none in PATH."
dri="${DRI_FOLDER:-/dev/dri}"
# The group that may use the GPU has another number on each system.
groups=()
for device in "$dri"/renderD*; do
  [ -e "$device" ] || fail "this machine has no GPU that a container could use: there is no $dri/renderD*."
  groups+=(--group-add "$(stat -c %g "$device")")
done

root="$(cd "$(dirname "$0")/.." && pwd)"
# A new Dockerfile or a new Rust makes a new image.
rust="$(sed -n 's/^channel = "\(.*\)"$/\1/p' "$root/rust-toolchain.toml")"
image="skylog-bench:$rust-$(cksum <"$root/scripts/bench/Dockerfile" | tr ' ' -)"
docker image inspect "$image" >/dev/null 2>&1 ||
  docker build --build-arg "RUST=$rust" -t "$image" "$root/scripts/bench" >&2 ||
  fail "docker build failed."

# What is built here does not mix with what the host has built. The files of
# the benches, 8 GB, are the same for both. RUSTUP_TOOLCHAIN is the Rust of the
# image, without the tools that rust-toolchain.toml adds.
target="$root/target/bench"
mkdir -p "$root/target/tmp" "$target/tmp"
exec docker run --rm --init --user "$(id -u):$(id -g)" "${groups[@]}" --device "$dri" \
  -v "$root:$root:ro" -v "$target:$target" -v "$root/target/tmp:$target/tmp" \
  -e HOME=/tmp -e "RUSTUP_TOOLCHAIN=$rust" \
  -e "CARGO_HOME=$target/cargo" -e "CARGO_TARGET_DIR=$target" \
  -w "$root" "$image" "$root/scripts/bench/run.sh" "$@"
