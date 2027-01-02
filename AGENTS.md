# Working on skylog

[PLAN.md](PLAN.md) holds the decisions and milestones.

## Layout

- `crates/skylog-core`: everything that needs no window. Never depends on gpui.
- `crates/skylog`: the app. `src/main.rs` only parses arguments.
- `LogView` (`crates/skylog/src/log_view.rs`) uses plain gpui, no gpui-kit components.

## README

- README.md is for users, and has `cargo` only in `Build it`. What a developer needs goes to CONTRIBUTING.md or to this file.
- A spec that changes what a user sees updates README.md, with `skylog` as the command and `Skylog` as the name.

## Checks

| Stage | Command |
|---|---|
| build | `cargo build --workspace --locked` |
| lint | `cargo fmt --all --check` |
| types | `cargo clippy --workspace --locked -- -D warnings` |
| test | `cargo test --workspace --locked` |

`.skymill/gates.sh` runs these four. No workflow does. `scripts/confirm-gates.sh` runs it for a commit that is pushed and tells GitHub the result, as the check `gates/linux` or `gates/macos`. An agent may run it, on the machine it is on. `scripts/confirm-gates-in-docker.sh [BRANCH]` does it for Linux on any machine with Docker, as a Mac: in a container of Ubuntu 24.04, for the newest commit that GitHub has of the branch, with the login of `gh` on that machine. An agent may run it. What the tests need on Linux is in [CONTRIBUTING.md](CONTRIBUTING.md#build-and-check).

`types` leaves out tests on purpose: tests written before their feature do not compile yet, and must not fail that stage. Run `cargo clippy --workspace --all-targets -- -D warnings` by hand before a commit.

## Tests

- Tests live in `crates/*/tests/`, never inside `src/`.
- App tests are modules of the one binary `crates/skylog/tests/suite`. A new file in `tests/` would link all of gpui again.
- Import gpui names one by one. `use gpui_kit::*` also brings in a `test` macro that breaks `#[test]`.
- `MainView` tells of the tab in front, and so do the helpers that read a window. Those that open a file over a log press Cmd-Shift-O, which opens it in the tab in front. Cmd-O opens a new tab.
- UI tests run without a window, through `#[gpui_kit::test]` and `gpui_kit::test`. `LogView::frame` tells what the last frame showed.
- A test presses `secondary-` for the key of the system, which is Cmd on macOS and Ctrl on Linux, and never `cmd-`. The app binds such a key with `system_key` of `keys.rs`.
- A test that runs a script or a tool for macOS has `#[cfg(target_os = "macos")]`, and so has what only such tests use.
- A failure found by proptest becomes a plain test. Its regression files are git-ignored.
- Files are watched only after `app::watch_files`. A test that does not call it has a file as it was when it was opened. One that does allows a wake from another thread first, as `init` in `follow_ui.rs`.
- Tests have highlighter rules only through `app::set_rules`, or by typing in the dialog, and a file for them only after `app::keep_highlighters`. Without it nothing is read or written.
- A test has a session only after `app::keep_session`. Without it nothing is read or written. A second start is a new app from `new_app`, once the window of the first is closed.
- A test gives the change count of the clipboard with `app::watch_clipboard`. Without it nothing is asked.
- A test that needs a process without a pasteboard runs itself again under `sandbox-exec`, as `copy_no_pasteboard.rs`. In a process that is in a sandbox itself it cannot, and says so.
- An app listens to other skylogs only after `app::take_requests`. Tests give it requests with `app::take`.
- A test gives URLs of macOS with `app::take_urls`, and through a queue with `UrlQueue::put` after `app::take_urls_from`.
- A test drops files with `Outside::drop_files` or `drop_at` of `outside_ui.rs`: `FileDropEvent::Entered`, `Pending` and `Submit` through `window.dispatch_event`.
- A test sets who draws the title bar of a window on Linux with `simulate_window_decorations_change`: `Decorations::Client` is Skylog, `Decorations::Server` the desktop, as at the start of a test.
- No test presses a mouse button in the free part of the title bar: a window of a test panics on a move and on the window menu.
- No timing limits in tests. Speed is measured by benches.
- `scripts/coverage.sh` prints line coverage and every line no test reaches. It needs `rustup component add llvm-tools`. What is left uncovered should need a real window: starting and quitting the app.

## Speed

- `cargo bench -p skylog`: cost of one scrolled frame, on the real GPU without a window. 8.3 ms is the limit for 120 fps. The font is `Menlo`, and on Linux `DejaVu Sans Mono`, which has to be there: without it gpui takes a font without a fixed width, and a frame takes far longer. Group `scroll`: a billion lines, down by 3.5 px and by a page, in two window sizes. Group `sideways`: at 2560x1440 by 3.5 px sideways, along generated lines of 2,000 bytes and along a line of 100 MB in a `FileLog`. Group `colored`: at 2560x1440 with eight highlights that match in every line, the log of `scroll` down by 3.5 px and by a page, the same down a `FileLog` of 100,000 lines of 2,000 bytes (written to `target/tmp/` on the first run), and the line of 100 MB sideways by 3.5 px from column 1,000,000. Group `rules`: at 2560x1440, the log of `scroll` with 16 rules of the highlighters that match in every line, 8 of them with `Whole line`, down by 3.5 px and by a page. Group `minimap`: at 2560x1440, the log of `scroll` with a mark on every 1,000th line and a strip for every 100th, which are ticks on the scrollbar, down by 3.5 px and by a page. Then the same with the lines of the strips given anew before each frame, as while a scan runs. Compare with `--bench scroll -- --save-baseline NAME`: the library has a bench harness of its own that does not know the option.
- `cargo run --release -- --bench 10`: frame rate on screen. The window must stay visible.
- `cargo bench -p skylog-core`: `FileLog` on an 8 GB file of 64M lines, cached: opening it with `open`, and with `open_in_background` then `wait` (0.5 s is the limit for both), `open_in_background` until the first 100 lines are read from a snapshot (part of the 100 ms for the first screen), `snapshot()` of the complete index, 100 lines from a random place, the same 100 lines again. `follow` of the same file until it has caught up (0.5 s) and until the first 100 lines are read (not over 20 % more than `open_in_background`; both drift, so run it more than once). Then `part` of a line of 100 MB, 400 columns wide: the first in a newly opened log, which reads the whole line (50 ms is the limit), and one from a random place after that (1 ms is the limit). Then a file of 1M lines that is followed: 100 lines appended and `check()` until they are indexed (5 ms), and with events only one line appended until a snapshot taken in the callback has it (100 ms). That file is written for each run and removed after it. The first run writes the files, and they stay in `target/tmp/`: 8 GB of 64M lines, and one line of 100 MB, which the `sideways` benches of `skylog` read too. Compare with `-- --save-baseline NAME` and `-- --baseline NAME`, or `-- --baseline-lenient NAME` if a bench is newer than the baseline.
- `cargo bench -p skylog-core --bench filter`: filtering the same 8 GB file, cached. New scans to their end (1 s is the limit for each): a text that one line has, `INFO` with 24M matching lines, `info` in any case, the regex `worker-0\d.*user=7`. A new scan to its end of a generated log of 16M lines, for `request`, which every line has. A new scan of `INFO` until a snapshot has 100 matches, then those lines through `Filtered` (100 ms). `Scan::file_after` of `INFO` from the complete result cut to all but the last 1,000 lines (10 ms). `combine` of complete results, `INFO` and the regex as includes with `took 4\d{3}ms` as exclude, and `INFO` as the only exclude (50 ms each). The same two `combine` on snapshots of running scans, each taken once it has looked at half the lines, and `combine_after` for the same three patterns, from the result for those snapshots to 1M lines more (50 ms for `combine_after`; `combine` on snapshots has no limit, the app runs it in the background). A snapshot of a complete scan, and 100 lines of `Filtered` from a random place, then the same again. The bench `file` runs as `--bench file`.
- `cargo bench -p skylog-core --bench search`: searching the same 8 GB file, cached. The next `INFO` from a random place, forward and back (8 ms is the limit for each). Then searches from the middle for what no line has, which go through the whole log (1 s each): a text, forward and back, the regex `worker-0\d.*user=x`, and the text among the 24M lines of `INFO` and among one line in the middle.
- `scripts/bench-linux.sh [ARGUMENT...]` is `cargo bench` for a machine with Linux: it runs it with these arguments in a container that has the GPU, so the machine needs Docker, but no screen and no driver of Vulkan. It prints the name of the GPU first, and refuses to draw in software. It builds in `target/bench`, and has the files of the benches in `target/tmp/` too. An agent may run it.
- `generate-log` writes large logs, for development only. `cargo run --release -p skylog-core -- FILE` writes the 8 GB file of the benches, `-- --lines 1 --line-bytes 100000000 FILE` one line of 100 MB. Both are needed for M2. `--help` tells the rest.

## Look at the running app

The `driver` feature takes commands on stdin, works behind a locked screen and can save screenshots:

```sh
printf 'key end\nscreenshot /tmp/end.png\nquit\n' |
  GPUI_KIT_DRIVER=stdin cargo run --features driver
```

- The window is hidden then, and a hidden window draws only when a command comes. What the app draws by itself, as lines that come to a followed file, looks late or missing. `GPUI_KIT_DRIVER_FOREGROUND=1` shows the window, and it then draws as for a user.
- A release build ignores the driver. Add `--config 'profile.release.debug-assertions=true'` to the build.

On Linux, `scripts/look-linux.sh` does it in a container. It needs Docker and no screen:

```sh
printf 'wait 500\nclick label:Go\nscreenshot target/tmp/go.png\nquit\n' |
  scripts/look-linux.sh README.md
```

- The `screenshot` of the driver works in a window on Linux only through this script, which takes the picture of the whole display itself. All other commands go to the driver as they are.
- `--display wayland`, as without it, is a compositor that draws no title bar, so Skylog draws its own. With `--display x11` the window has the menu bar alone.
- `--no-fonts` hides the fonts of the system: Skylog then shows its own.
- `--home DIR` keeps the session and the highlighters in `DIR` on the host, for the next run with it. Without it a run starts with none. It never touches your own.
- A file to open has to be under the repository. Files open in the background, so `wait 500` before the first command that needs one.
- The first run makes the image from `scripts/look/Dockerfile` and builds skylog into `target/look`, which takes some minutes.

## The app

- `scripts/make-app.sh [FOLDER]` makes `Skylog.app`, in `target/app` without a folder, and signs it ad hoc. It builds a release, or takes the binary that `SKYLOG_BINARY` names.
- The icon is `assets/Skylog.icon`, which `actool` compiles. `assets/Info.plist` has the rest of what macOS is told, with the file types. The script fills in the version from `Cargo.toml`.
- `THIRD-PARTY-LICENSES.txt` is written by `scripts/licenses.sh`, never by hand. Run it when the test of AC-14 in `bundle_licenses.rs` fails, which it does after a dependency has changed. Its settings are `scripts/about.toml`, its template `scripts/about.hbs`. The script itself adds the licenses of the Lucide icons, from the crate `gpui-kit-assets`, that of the colors of shadcn/ui, which is `scripts/shadcn-ui-LICENSE.txt`, and the file of KDE that the build for Linux has code from, with `scripts/LGPL-2.1.txt`.
- macOS remembers a bundle it has opened. Take one out with `lsregister -u`, so that it is not mixed up with the app in `/Applications`.

## The downloads for Linux

- `scripts/get-appimage-tools.sh FOLDER` gets `appimagetool` and the runtime of an AppImage, at fixed versions with their SHA-256. `scripts/make-linux.sh VERSION [FOLDER]` makes the `.tar.gz` and the AppImage for the architecture it runs on, in `target/linux` without a folder: `appimagetool` has to be in `PATH`, and `APPIMAGE_RUNTIME` names the runtime. `scripts/try-linux.sh IMAGE FOLDER_FOR_SCREENSHOTS FILE...` tries them in new containers, with `scripts/try/run.sh`. An agent may run all three.
- `make-linux.sh` builds skylog only on Ubuntu 24.04, or in a container of it: a build needs the glibc of its system, and the licenses of the libraries come from `dpkg-query`. With `SKYLOG_BINARY` it takes a built one.
- It has the list of the libraries that come along. A new one is a decision.
- `try-linux.sh` needs a machine with Docker. What Skylog itself needs of each system is `skylog_needs` in `scripts/try/run.sh`.
- `scripts/get-linux-downloads.sh VERSION COMMIT FOLDER` starts `linux-downloads.yml` on GitHub for a commit, waits for it, and gets the four files. `scripts/draft-release.sh` calls it.
- Only a run of `linux-downloads.yml` in `.github/workflows` shows the trial for `aarch64`.

## Releases

- [CONTRIBUTING.md](CONTRIBUTING.md) says how a release is made, and what a Mac needs for it.
- No agent runs `scripts/draft-release.sh`, or `scripts/make-download.sh` with `SIGN_AS`: they sign in the name of the user, and send the app to Apple and GitHub.
- No agent runs `scripts/update-tap.sh`, which pushes to the tap in the name of the user, or `brew install` of Skylog.
- `scripts/try-download.sh` and `scripts/try-homebrew.sh` run only on the Mac of CI. Only a run of `try-download.yml` and `try-homebrew.yml` in `.github/workflows` shows that they work.

## Rules

- klogg and glogg are GPL. Never copy their code.
- gpui, gpui_platform and gpui-kit are pinned to exact versions. Upgrade them together, in a change of its own. At each upgrade, check `BORDER_REACH` in `main_view.rs` against `HANDLE_PADDING` in `resizable/resize_handle.rs` of gpui-base, which gpui-kit brings: it is a copy of that private constant.

## skymill

This repo uses [skymill](https://github.com/skyaktech/skymill) to build tasks through a fixed loop.

- Specs live in `specs/`. A task starts only from a spec with `status: approved`.
- `.skymill/gates.sh` is the pass/fail authority. Run it before calling work done; inside a skymill run, run only the stages your role names. Do not edit it, CI config or lint rules to make a change pass.
- Acceptance tests written for a spec, the spec itself, `.skymill/gates.sh`, `.skymill/config.json` and skymill's role agent files (`skymill-*` in `.opencode/agents/` or `.codex/agents/`) are locked while that spec is being implemented. If one looks wrong, say so instead of changing it.
- `.skymill/runs/` holds per-run state and logs. It is git-ignored.

For specs in this repo:

- Keep `ui: false`, also for UI work. QA needs a browser and skylog is a native app, so UI criteria are proven by headless tests in the `test` gate.
- Name every new dependency a spec allows, test ones included. The coder adds them. The test writer does not edit any `Cargo.toml`: it would then be locked for the coder.
- Speed targets are not acceptance criteria for tests. Name the bench to run by hand instead.
