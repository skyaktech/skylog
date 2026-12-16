#!/usr/bin/env bash
# skymill gates: the single answer to "does this change pass?"
#
# Usage: .skymill/gates.sh [all|build|lint|types|test|e2e]
# Exit 0 = pass. Anything else = fail. No model overrides this result.
#
# Fill in each stage with the command your project already uses (ideally the
# same ones CI runs). Leave a stage as ":" to skip it. Order is cheapest first;
# "all" stops at the first failing stage.
#
# Each stage runs in its own subshell from the repository root, so a "cd" in
# one stage does not leak into the next. A stage stops at its first failing
# command ("set -e"), so several commands on separate lines are safe. Bash
# does not apply that inside a function you call from "if", "&&" or "||".
#
# Gates only check: they must not rewrite or create files outside git-ignored
# paths. A skymill run stops when a gates run changes "git status".

set -uo pipefail
root="$(git rev-parse --show-toplevel)" || exit 2
cd "$root" || exit 2

stage_build() { cargo build --workspace --locked; }
stage_lint()  { cargo fmt --all --check; }
stage_types() { cargo clippy --workspace --locked -- -D warnings; }
stage_test()  { cargo test --workspace --locked; }
stage_e2e()   { :; }

# Keep the calls to run_stage plain statements. Called from "if", "&&" or
# "||", bash would ignore "set -e" inside the stage, and a failing command in
# the middle of a stage would pass.
run_stage() {
  local name="$1" rc
  echo "=== skymill gate: ${name} ==="
  ( set -e; "stage_${name}" )
  rc=$?
  echo "=== ${name} exit=${rc} ==="
  return "$rc"
}

case "${1:-all}" in
  all)
    for stage in build lint types test e2e; do
      run_stage "$stage"
      rc=$?
      [ "$rc" -eq 0 ] || exit "$rc"
    done
    ;;
  build|lint|types|test|e2e)
    run_stage "$1"
    exit $?
    ;;
  *)
    echo "usage: $0 [all|build|lint|types|test|e2e]" >&2
    exit 64
    ;;
esac
