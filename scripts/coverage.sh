#!/usr/bin/env bash
# Line coverage of the workspace, and every line that no test reaches.
# Needs: rustup component add llvm-tools
set -euo pipefail
cd "$(dirname "$0")/.."

host="$(rustc -vV | sed -n 's/^host: //p')"
llvm="$(rustc --print sysroot)/lib/rustlib/$host/bin"
[ -x "$llvm/llvm-cov" ] || {
  echo "llvm-cov is missing. Run: rustup component add llvm-tools" >&2
  exit 1
}

# A target directory of its own: instrumented code must not mix with normal builds.
out=target/coverage
rm -rf "$out/profiles"
export RUSTFLAGS="-C instrument-coverage"
export LLVM_PROFILE_FILE="$PWD/$out/profiles/%p-%m.profraw"
cargo test --workspace --locked --target-dir "$out"

# The test programs of this run, and the app itself, which a test starts. Cargo
# tells where they are: a target in its settings gets a folder of its own.
objects=()
while IFS= read -r program; do
  objects+=(-object "$program")
done < <(cargo test --workspace --locked --target-dir "$out" --no-run --message-format=json 2>/dev/null |
  sed -n 's/.*"executable":"\([^"]*\)".*/\1/p')

"$llvm/llvm-profdata" merge -sparse "$out"/profiles/*.profraw -o "$out/all.profdata"
common=("${objects[@]}" "-instr-profile=$out/all.profdata" -sources crates/*/src)
"$llvm/llvm-cov" report --show-region-summary=false --show-branch-summary=false "${common[@]}"
echo
echo "Lines no test reaches:"
"$llvm/llvm-cov" show --show-instantiations=false "${common[@]}" | grep -E '^/|^ +[0-9]+\| +0\|' || true
