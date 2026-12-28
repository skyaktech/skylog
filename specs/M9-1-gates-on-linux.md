---
id: M9-1
title: The gates pass on Linux, and CI runs them on Linux and macOS
status: implemented     # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: PLAN.md, milestone M9
---

## Problem

Skylog builds on Linux, but its gates do not pass there. Of the 1,431 tests of the app, 149 fail on Arch Linux: 113 UI tests, because the app has its keys on Cmd while the text fields of gpui-kit have theirs on Ctrl on Linux, and 36 that run scripts and tools of macOS. One more test does not end on a machine with 20 threads. The app keeps its files under `~/Library`, which Linux does not have. No workflow runs the gates, on any system.

## Goal

`.skymill/gates.sh` passes on Linux as it does on macOS, and CI runs it on both for every pull request. On Linux the app has Ctrl where the Mac has Cmd, and keeps its files in the XDG folders.

This is the first of four specs for milestone M9.

## Non-goals

- The window on Linux: a menu bar, a title bar, the dialog to open files, drops, fonts. That is spec M9-2. The app still does not start on a Linux without fonts.
- Keys that a Linux desktop takes for itself, such as Ctrl-Alt-Down. They are looked at with the window, in spec M9-2.
- Downloads for Linux, a `.desktop` file, icons, and the licenses of the crates that only Linux has: spec M9-3. `THIRD-PARTY-LICENSES.txt` stays as it is.
- README.md. It tells of Linux with spec M9-4, when a person on Linux can have Skylog. Its keys and paths stay those of macOS.
- Any change to a key or a path on macOS.
- Making the scripts for macOS run on Linux.
- Moving files from `~/Library` on Linux: Skylog was never released there.
- CI on Linux for arm64: spec M9-3. Benches on Linux: spec M9-4.
- Any change to `.skymill/gates.sh`, and CI on a push to `main`.
- Windows.

## Acceptance criteria

The **key of the system** is Cmd on macOS and Ctrl on Linux. gpui writes it `secondary-` where it knows the system. **Here** is the system a test runs on. A **variable** is one of the environment. It is **set** if it is there and not empty.

Keys:

- **AC-1**: On Linux, each of these keys does with Ctrl what it does on macOS with Cmd, in the same places: `o`, `shift-o`, `w`, `shift-]`, `shift-[`, `}`, `{`, `1` to `9`, `q`, `l`, `alt-f`, `alt-s`, `.`, `f`, `g`, `shift-g`, `shift-f`, `shift-h`, and in a pane `alt-up`, `alt-down`, `d`, `]`, `[`, `up`, `down`, `left`, `right`, `a`, `c`. On macOS each one is on Cmd, as before.
- **AC-2**: Every key without Cmd is as it was, on both systems. Ctrl-Tab and Ctrl-Shift-Tab are among them.
- **AC-3**: Only the key of the system has these. In a log on Linux, `cmd-l` shows no Go to Line, `cmd-f` shows no find bar, and `cmd-shift-f` leaves Follow off. On macOS the same holds for `ctrl-l`, `ctrl-f` and `ctrl-shift-f`.

The files of the app, as `app::highlighters_path`, `app::session_path` and `app::instance_folder` give them for a system and the variables (see Constraints and notes):

- **AC-4**: For macOS, the highlighters are in `$HOME/Library/Application Support/skylog/highlighters.json` and the session in `$HOME/Library/Application Support/skylog/session.json`, as before. `XDG_CONFIG_HOME` and `XDG_STATE_HOME` change nothing there. Without `HOME` set, there is no path for either.
- **AC-5**: For Linux, the highlighters are in `$XDG_CONFIG_HOME/skylog/highlighters.json` if that variable is set to an absolute path, and in `$HOME/.config/skylog/highlighters.json` otherwise.
- **AC-6**: For Linux, the session is in `$XDG_STATE_HOME/skylog/session.json` if that variable is set to an absolute path, and in `$HOME/.local/state/skylog/session.json` otherwise.
- **AC-7**: For Linux, an XDG variable that is not set, or whose value is not an absolute path, as `state`, `./state` or `~/state`, counts as not there. If then `HOME` is not set either, there is no path for that file. An XDG variable with an absolute path gives its path also without `HOME`. Each file goes by its own variable.
- **AC-8**: For both systems, `session_path` gives no path with `--no-session`, for a generated log and with `--bench`, as before. `instance_folder` gives the folder of the session's path whenever there is one, and none otherwise.
- **AC-9**: The real `skylog` uses these places for the system here. Started with a `HOME` of its own and without the two XDG variables, it hands its files to a skylog that has the folder `app::instance_folder` gives for that `HOME`. On Linux, started with `XDG_STATE_HOME` as an absolute path, it hands them to one that has `skylog` in that folder.

The tests on both systems:

- **AC-10**: On Linux, no test runs a script made for macOS or a tool that only macOS has, and all others run. The scripts are `clean-mac.sh`, `draft-release.sh`, `licenses.sh`, `make-app.sh`, `make-cask.sh`, `make-download.sh`, `try-download.sh`, `try-homebrew.sh` and `update-tap.sh` of `scripts/`. The tools are `sips`, `codesign`, `plutil`, `ruby`, `shasum` and `cp -X`. The same holds for the two tests of `bundle_licenses.rs` that ask cargo for the crates of `aarch64-apple-darwin` with `--offline`: a Linux machine has not downloaded them. Tests that only read a file of the repository as text, and the tests of the menus in `bundle_menu.rs`, run on both. On macOS every test runs that ran before, with what it asserted.
- **AC-11**: `follow_end::ac21_a_generated_log_with_a_chip_that_scans` ends on a machine with 20 threads. Today it takes longer the more threads scan, and did not end within 20 minutes there, with 17 GB held.
- **AC-12**: `.skymill/gates.sh` passes on Ubuntu 24.04 with 4 threads, by a user that is not root, with `TMPDIR` on a tmpfs. It still passes on macOS.

CI, in `.github/workflows/gates.yml`:

- **AC-13**: The workflow has the name `Gates`. It starts on `pull_request`, with no filter by path or branch, and on nothing else.
- **AC-14**: It has two jobs: `linux` on `ubuntu-24.04` and `macos` on `xcode-27`. Each checks the repository out with `persist-credentials: false` and then runs `.skymill/gates.sh`, without an argument. Each has `timeout-minutes: 60`. No job and no step has `continue-on-error` or an `if:`.
- **AC-15**: Before the gates, the job `linux` installs `pkg-config`, `libfontconfig-dev`, `libxcb1-dev`, `libxkbcommon-dev` and `libxkbcommon-x11-dev`, and mounts a tmpfs with `mount -t tmpfs`. The gates run with `TMPDIR` as that folder.
- **AC-16**: Both jobs keep `~/.cargo/registry`, `~/.cargo/git` and `target` between runs, with `actions/cache`. The key has `runner.os` and the hash of `Cargo.lock` and `rust-toolchain.toml`.
- **AC-17**: A newer commit of a pull request cancels the run of an older one: the workflow has a `concurrency` group with the number of the pull request, and `cancel-in-progress: true`.
- **AC-18**: The workflow has `permissions` with `contents: read` and nothing else, for all jobs, and no job has permissions of its own. AC-15 of spec M8-3 holds for it: no `secrets.`, and every `uses:` names a commit of 40 hex digits.

The words:

- **AC-19**: `Tests` of AGENTS.md says that a test presses `secondary-` for the key of the system and never `cmd-`, and that a test which runs a script or a tool for macOS has `#[cfg(target_os = "macos")]`. CONTRIBUTING.md names the five packages of AC-15 as what Ubuntu needs to build, and says that the tests on Linux need `TMPDIR` on a file system that holds a file of 16 TiB, as tmpfs does and ext4 does not, and a user that is not root.

## Test plan

New tests are in new modules of the one binary `crates/skylog/tests/suite`, with names that start with `linux_`. Their tests have `m9_1_ac` and the number in the name.

The run of skymill is on Linux, on the machine with 20 threads, where the code can be tried. The user decided so, against the rule of the run: the gates fail on `main` there, and a run stops on a base that fails. Here the failures of the base are what this spec is about. So:

- **The baseline is not run.** It is red by the 149 tests of Problem, at commit 9d9de2b. It would also never end: the test of AC-11 takes memory without limit until its chip is changed. For the same reason nobody runs the whole `test` stage on that machine before the commit of the tests, but with `RAYON_NUM_THREADS=4` in the environment.
- **The red check proves little.** The suite is red before the tests are written. The test writer shows for each new test that it fails without the code.
- **Red on Linux** before the code: AC-1 (once the tests press `secondary-`, every key of the app fails, as Ctrl has none yet), AC-3 (`cmd-l` still shows Go to Line), AC-4 to AC-9, AC-13 to AC-19.
- **Green before and after**: AC-2.
- **Not seen on Linux**: what is only for macOS. The tests of AC-10 are not compiled there, nor is the half of AC-3 for macOS. The job `macos` of the pull request proves that they compile and pass, and with them the last sentence of AC-12. Nobody can try that job before.
- **Proven by the run itself**: AC-11, and AC-12 for Arch, by the gates at its end. The job `linux` of the pull request proves AC-12 for Ubuntu.

Changes to tests that are there, made with the tests, before any code. Change these things and nothing else in them:

- **Keys**: every key a test presses with `cmd-` is pressed with `secondary-`, which is `cmd-` on the Mac, so nothing changes there. 56 files have such keys, three of them in a `format!`. Four places parse a key themselves, with `Keystroke::parse`, which knows no `secondary-`: `outside_ui.rs`, `tabs_ui.rs`, `scan_ui.rs` and `follow_chips.rs`. They parse with the system of the app under test, as `simulate_keystrokes` does. Texts of messages and comments that say Cmd may stay.
- **Paths**: the tests that call `highlighters_path`, `session_path` or `instance_folder` call them as Constraints and notes has them: in `rules_save.rs`, `outside_session.rs`, `session_start.rs`, `args.rs` and `cli.rs`. Where they expected a path under `Library`, they ask for `Os::MacOs` and expect the same path. `cli.rs` asks for `Os::HERE`.
- **The real `skylog`**: every test that starts it gives it a `HOME` of its own and takes `XDG_CONFIG_HOME` and `XDG_STATE_HOME` out of its environment, so that it never reads the files of the person who runs the tests.
- **macOS only**: `#[cfg(target_os = "macos")]` on each test of AC-10, and on what only such tests use, so that Linux has no warning for it. 36 tests fail on Arch today, and more only pass by luck: on Ubuntu two of `brew_tap.rs` fail that pass on Arch. So the rule is what a test runs, not whether it fails. By module, failing on Arch today: `bundle_app` 8, `bundle_licenses` 2, `bundle_parts` 3, `bundle_plist` 2, `release_download` 7, `release_signed` 5, `brew_cask` 1, `brew_tap` 5, `readme_command` 1, `readme_pictures` 2. `release_draft`, `release_files`, `brew_ci` and the rest of `brew_tap` and `brew_cask` have tests that run a script and pass on Arch: they are macOS only as well.
- **AC-11**: the test scans for `request 00`, which one generated line in 256 has, in place of `INFO`, which three in eight have. With that it took 23 s with 20 threads, measured for this spec. It needs a helper of its own or an argument for `endless` of `scan_ui.rs`. Every other test keeps `INFO`.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | integration | The tests that are there, with `secondary-`. A new test for each key of the list that no test presses |
| AC-2 | integration | The tests that are there, unchanged |
| AC-3 | integration | New. One test for the system here, with the three keys of the other modifier: no dialog, no bar, Follow off. Then the three with `secondary-`, so that the test shows the keys work |
| AC-4 | unit | `Os::MacOs`: both paths. With both XDG variables as absolute paths: the same. `HOME` not there, and empty: none |
| AC-5 | unit | `Os::Linux`: with `XDG_CONFIG_HOME=/x/config`, and without it |
| AC-6 | unit | `Os::Linux`: with `XDG_STATE_HOME=/x/state`, and without it |
| AC-7 | unit | Each variable as an empty text, `state`, `./state` and `~/state`: the path under `HOME`. The same without `HOME`: none. An absolute path without `HOME`: that path. `XDG_CONFIG_HOME` alone moves only the highlighters, `XDG_STATE_HOME` alone only the session |
| AC-8 | unit | For both systems: the lines of arguments that the tests of `args.rs` and `session_start.rs` have today |
| AC-9 | e2e | In `cli.rs`. The tests of AC-23 of spec M7-4, with the folder for `Os::HERE`. One more with `#[cfg(target_os = "linux")]` for `XDG_STATE_HOME`, in a short folder under `/tmp`, as the others |
| AC-10 | review | No test of its own. Linux: the gates of the run. macOS: the job `macos`, and the reviewer checks that no test is gone and none lost an assertion |
| AC-11 | the run | The `test` stage of the gates ends on the machine of the run. The reviewer checks that only the text of the chip changed |
| AC-12 | the run, CI | The gates at the end of the run, for Arch. The two jobs of the pull request, for Ubuntu and macOS |
| AC-13 | unit | The name. `on:` has `pull_request` and no other key, and `pull_request` has nothing below it |
| AC-14 | unit | The two jobs by name and `runs-on`. In each: the checkout, a step that runs `.skymill/gates.sh` and nothing after it on that line, the timeout. No `continue-on-error`, no `if:` in the file |
| AC-15 | unit | In `linux`: each of the five names, `mount -t tmpfs`, and `TMPDIR` in the `env` of the step that runs the gates. Not in `macos` |
| AC-16 | unit | In each job: a step with `actions/cache`, the three paths, and a `key` with `runner.os`, `Cargo.lock` and `rust-toolchain.toml` |
| AC-17 | unit | `concurrency` with `github.event.pull_request.number` in its `group`, and `cancel-in-progress: true` |
| AC-18 | unit | `permissions` at the top with the one line. No `permissions` below `jobs`. The tests of AC-15 of spec M8-3 read every workflow already |
| AC-19 | unit | AGENTS.md, in `Tests`: `secondary-`, `cmd-`, `target_os = "macos"`. CONTRIBUTING.md: the five names, `TMPDIR`, `16 TiB`, `tmpfs`, `ext4`, `root` |

No test has a timing limit. No new test writes more than 1 MB.

## Constraints and notes

Interface, so that tests and code agree. The three functions are in `skylog::app` as today, with these arguments:

```rust
/// A system the app keeps its files on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    MacOs,
    Linux,
}

impl Os {
    /// The one this was built for.
    pub const HERE: Os;
}

/// `var` gives the value of a variable of the environment, or `None`.
pub fn highlighters_path(os: Os, var: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf>;
pub fn session_path(
    options: &Options,
    os: Os,
    var: &dyn Fn(&str) -> Option<OsString>,
) -> Option<PathBuf>;
pub fn instance_folder(
    options: &Options,
    os: Os,
    var: &dyn Fn(&str) -> Option<OsString>,
) -> Option<PathBuf>;
```

The app calls them with `Os::HERE` and `std::env::var_os`. A test gives a function over the variables it wants, and never changes the environment of the test binary.

What was found for this spec, on Arch Linux and in a container of Ubuntu 24.04, at commit 9d9de2b:

- `KeyBinding::new` panics on `secondary-`: it parses without a system. `KeyBinding::load` takes the system from `cx`. With the keys of the app bound to Ctrl, all 113 UI tests that fail on Linux pass, once they press `secondary-`.
- The text fields of gpui-kit have select all, copy, cut and paste on the key of the system already. On Linux they bind none of the other keys of AC-1 but `ctrl-]` and `ctrl-[`, which the app has only in a pane, as on macOS.
- Ubuntu 24.04 builds and links with the five packages of AC-15, next to a C compiler and `git`.
- 24 test files of the app, and tests of `skylog-core`, make a file with a gap of 16 TiB. ext4 holds no file that long: the `seek` fails with `Invalid argument`. The runners of GitHub have `/tmp` on ext4, so the job mounts a tmpfs. `/dev/shm` will not do everywhere: a container has it without the right to run programs, and tests write stand-ins they run.
- As root, the tests of files that cannot be read or written fail: root may read and write them. The runners are not root.
- AC-11: in a test, gpui runs what the app gives to the background on the one thread of the test. So that thread combines, in a debug build, what all threads of the scan find. With `INFO` and more than about four threads it falls behind, each frame takes longer than the one before, and the test does not end. With 4 threads the test took 12 s, with 8 over 200 s. The app is not slow for it: there `combine` has a thread of its own, and the benches measure it.
- `session_busy::ac24_another_tab_works_while_one_is_indexed_and_filtered` failed once in the container, on 4 threads under load, and passes on Arch. If the job `linux` shows it again, that is a finding for the user, not a test to leave out.

CI:

- Only the two jobs of the pull request show that the gates pass on the runners. Nobody can try them before. If a test fails only there, say so in the pull request. Do not leave a test out, and do not change `.skymill/gates.sh`.
- The cache of a pull request is found again only by later runs of the same pull request: nothing runs on `main` that could fill one for all. The first run of each pull request builds everything.
- `actions/cache` v6.1.0 is commit `55cc8345863c7cc4c66a329aec7e433d2d1c52a9`. `actions/checkout` is pinned as in the other two workflows.
- The runners install the toolchain of `rust-toolchain.toml` by themselves at the first `cargo`.

No new dependency, in any `Cargo.toml`.

When the code is finished, the coder updates the docs:

- AGENTS.md and CONTRIBUTING.md: as AC-19 tells. `Checks` of AGENTS.md says that CI runs the gates on Linux and macOS for every pull request.
- PLAN.md: the row of M9: that the gates on Linux and CI are done with this spec. Under `Linux before M9`: that the one test did not end with 20 threads, and why. The decisions: config and state folders of XDG, the socket with the session, and tests of the scripts for macOS only there.

## Open questions

