#!/usr/bin/env bash
# skymill gates: the single answer to "does this change pass?"
#
# Usage: .skymill/gates.sh [all|build|lint|types|test|e2e]
#        .skymill/gates.sh focus <test file>...
#        .skymill/gates.sh retry <stage>
#        .skymill/gates.sh unread
# Exit 0 = pass. Anything else = fail. No model overrides this result.
#
# Put your commands into the stage functions and leave the rest of this file
# as it is: with code of your own outside them, a run repeats every stage in
# its full gates, because it can no longer tell what "all" does.
#
# Fill in each stage with the command your project already uses (ideally the
# same ones CI runs). Leave a stage as ":" to skip it. Order is cheapest first;
# "all" stops at the first failing stage. Keep "all" to these five stages in
# this order: a skymill run relies on it.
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

# The spec's own tests, given as file paths, run alone. A run uses it twice:
# for the red check before any code exists, and in the fast gates, which so
# cover the spec's end-to-end tests without the whole e2e stage. Run every
# kind of test file the runners take by path, ignore files of any other kind,
# and pass when none is left, for example:
#   npx playwright test --pass-with-no-tests "$@"
# Left as ":", the red check runs the whole test stage instead.
stage_focus() {
  # A test file under crates/<crate>/tests/ is either a test binary of its own
  # or a module of the "suite" binary. Anything else (the module list, support
  # files in a subdirectory, files outside a crate) is not run.
  local file crate rest name
  for file in "$@"; do
    case "$file" in
      crates/*/tests/*) ;;
      *) continue ;;
    esac
    crate="${file#crates/}"
    crate="${crate%%/*}"
    rest="${file#crates/"$crate"/tests/}"
    name="$(basename "$rest" .rs)"
    case "$rest" in
      */*/* | suite/main.rs) ;;
      suite/*.rs) cargo test -p "$crate" --locked --test suite -- "${name}::" ;;
      */*) ;;
      *.rs) cargo test -p "$crate" --locked --test "$name" ;;
    esac
  done
}

# A second chance for a test stage that just failed ("$1": test or e2e).
# Running the whole stage again is always right. When that takes long, run only
# the tests that failed, plus everything the failure kept from running.
stage_retry() { "stage_$1"; }

# Files that no stage above reads, as git pathspecs, one per line. A new run
# skips the gates on its base when only these files, specs and skymill's own
# role agents changed since all gates last passed. List a file only when no
# build, linter or test looks at it, for example: printf '%s\n' AGENTS.md docs
unread_files() { :; }

# Keep the calls to run_stage plain statements. Called from "if", "&&" or
# "||", bash would ignore "set -e" inside the stage, and a failing command in
# the middle of a stage would pass.
run_stage() {
  local name="$1" rc
  shift
  echo "=== skymill gate: ${name} ==="
  ( set -e; "stage_${name}" "$@" )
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
  focus)
    shift
    run_stage focus "$@"
    exit $?
    ;;
  retry)
    case "${2:-}" in
      test|e2e) ;;
      *) echo "usage: $0 retry test|e2e" >&2; exit 64 ;;
    esac
    run_stage retry "$2"
    exit $?
    ;;
  unread)
    unread_files
    ;;
  *)
    echo "usage: $0 [all|build|lint|types|test|e2e] | focus <test file>... | retry test|e2e | unread" >&2
    exit 64
    ;;
esac
