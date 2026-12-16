# Working on skylog

[PLAN.md](PLAN.md) holds the decisions and milestones.

## Layout

- `crates/skylog-core`: everything that needs no window. Never depends on gpui.
- `crates/skylog`: the app. `src/main.rs` only parses arguments.
- `LogView` (`crates/skylog/src/log_view.rs`) uses plain gpui, no gpui-kit components.

## Checks

| Stage | Command |
|---|---|
| build | `cargo build --workspace --locked` |
| lint | `cargo fmt --all --check` |
| types | `cargo clippy --workspace --locked -- -D warnings` |
| test | `cargo test --workspace --locked` |

`types` leaves out tests on purpose: tests written before their feature do not compile yet, and must not fail that stage. Run `cargo clippy --workspace --all-targets -- -D warnings` by hand before a commit.

## Tests

- Tests live in `crates/*/tests/`, never inside `src/`.
- App tests are modules of the one binary `crates/skylog/tests/suite`. A new file in `tests/` would link all of gpui again.
- Import gpui names one by one. `use gpui_kit::*` also brings in a `test` macro that breaks `#[test]`.
- UI tests run without a window, through `#[gpui_kit::test]` and `gpui_kit::test`. `LogView::frame` tells what the last frame showed.
- A failure found by proptest becomes a plain test. Its regression files are git-ignored.
- No timing limits in tests. Speed is measured by benches.
- `scripts/coverage.sh` prints line coverage and every line no test reaches. It needs `rustup component add llvm-tools`. What is left uncovered should need a real window: starting and quitting the app.

## Speed

- `cargo bench -p skylog`: cost of one scrolled frame, on the real GPU without a window. 8.3 ms is the limit for 120 fps.
- `cargo run --release -- --bench 10`: frame rate on screen. The window must stay visible.

## Look at the running app

The `driver` feature takes commands on stdin, works behind a locked screen and can save screenshots:

```sh
printf 'key end\nscreenshot /tmp/end.png\nquit\n' |
  GPUI_KIT_DRIVER=stdin cargo run --features driver
```

## Rules

- klogg and glogg are GPL. Never copy their code.
- gpui, gpui_platform and gpui-kit are pinned to exact versions. Upgrade them together, in a change of its own.
