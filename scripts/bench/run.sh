#!/usr/bin/env bash
# Runs in the container of scripts/bench-linux.sh: tells the GPU, then runs
# the benches.
#
# usage: run.sh [ARGUMENTS OF CARGO BENCH]
set -euo pipefail

# The types and the names that Vulkan gives, the fastest type first.
devices="$(vulkaninfo --summary 2>/dev/null | awk -F ' *= *' '
  $1 ~ /deviceType$/ { type = $2 }
  $1 ~ /deviceName$/ { print type, $2 }
')" || true
gpu=''
for type in DISCRETE_GPU INTEGRATED_GPU VIRTUAL_GPU; do
  gpu="$(sed -n "s/^PHYSICAL_DEVICE_TYPE_$type //p" <<<"$devices" | head -n 1)"
  [ -z "$gpu" ] || break
done
[ -n "$gpu" ] || {
  echo "bench-linux.sh: Vulkan finds no GPU here, and would draw in software: ${devices:-no device at all}." >&2
  echo "The image has the drivers of Mesa, for Intel and AMD. scripts/bench/Dockerfile lists them." >&2
  exit 1
}
echo "GPU: $gpu"
exec cargo bench "$@"
