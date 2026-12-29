---
id: M9-1
title: The gates pass on Linux, and a script confirms them on each machine
status: implemented     # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: PLAN.md, milestone M9
---

## Problem

Skylog builds on Linux, but its gates do not pass there. Of the 1,431 tests of the app, 149 fail on Arch Linux: 113 UI tests, because the app has its keys on Cmd while the text fields of gpui-kit have theirs on Ctrl on Linux, and 36 that run scripts and tools of macOS. One more test does not end on a machine with 20 threads. The app keeps its files under `~/Library`, which Linux does not have. Nothing tells a pull request whether the gates pass on the other system: a run of skymill has them on one machine only.

## Goal

`.skymill/gates.sh` passes on Linux as it does on macOS. One script runs it on a machine and tells GitHub the result for the commit, so that a pull request shows a check for Linux and one for macOS. On Linux the app has Ctrl where the Mac has Cmd, and keeps its files in the XDG folders.

This is the first of four specs for milestone M9. It was revised twice on 2026-12-29, after its first run and after its second: see `The first revision` and `The second revision` in the test plan.

## Non-goals

- The window on Linux: a menu bar, a title bar, the dialog to open files, drops, fonts. That is spec M9-2. The app still does not start on a Linux without fonts.
- Keys that a Linux desktop takes for itself, such as Ctrl-Alt-Down. They are looked at with the window, in spec M9-2.
- Downloads for Linux, a `.desktop` file, icons, and the licenses of the crates that only Linux has: spec M9-3. `THIRD-PARTY-LICENSES.txt` stays as it is.
- README.md. It tells of Linux with spec M9-4, when a person on Linux can have Skylog. Its keys and paths stay those of macOS.
- Any change to a key or a path on macOS.
- Making the scripts for macOS run on Linux.
- Moving files from `~/Library` on Linux: Skylog was never released there.
- Benches on Linux: spec M9-4.
- Any change to `.skymill/gates.sh`.
- Running the gates on GitHub, on its machines or on machines of the user that take jobs from it. The repository is public: a pull request from a fork would run its code there.
- Making the two checks required for a merge. They tell, and the one who merges decides.
- A second clone on a machine, and ssh between the machines. The user sets those up.
- The gates on Ubuntu. They were seen to build there, and no more.
- How the other tests on the generated log without an end wait, and `outside_session::ac19_a_drop_while_the_session_comes_back`, which failed once under load. Constraints and notes tells of both.
- Mode `0700` for the folders the app makes on Linux, and the `#[allow(clippy::large_enum_variant)]` on `Matcher` of `skylog-core`. Both were found in review and stay as they are.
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
- **AC-11**: `follow_end::ac21_a_generated_log_with_a_chip_that_scans` ends on a machine with 20 threads, also while each of them is busy with other work, and also with 40 threads that scan. It asserts what it did: in each of 300 frames in a row every pane is at its end, more lines are in the lower pane after them than before, and Follow is on. Before this spec it did not end within 20 minutes there, with 17 GB held. After the first revision it ended in most runs, and in one run of the gates it did not end in two hours.
- **AC-12**: `.skymill/gates.sh` passes on Arch Linux with 20 threads, by a user that is not root, with `TMPDIR` on a tmpfs. It passes on macOS at the same commit.

No workflow:

- **AC-13**: `.github/workflows` has no `gates.yml`, and no workflow there has `gates.sh` in it.
- **AC-14** to **AC-18** are gone with the first revision. They were about the workflow.

The words:

- **AC-19**: `Tests` of AGENTS.md says that a test presses `secondary-` for the key of the system and never `cmd-`, and that a test which runs a script or a tool for macOS has `#[cfg(target_os = "macos")]`. CONTRIBUTING.md names `pkg-config`, `libfontconfig-dev`, `libxcb1-dev`, `libxkbcommon-dev` and `libxkbcommon-x11-dev` as what Ubuntu needs to build, and says that the tests on Linux need `TMPDIR` on a file system that holds a file of 16 TiB, as tmpfs does and ext4 does not, and a user that is not root. It says how a pull request is confirmed: `scripts/confirm-gates.sh` on a Mac and on a Linux machine, which gives the checks `gates/macos` and `gates/linux`, and that nothing on GitHub asks for them. `Checks` of AGENTS.md names the script, and says that an agent may run it on the machine it is on. Neither file has `gates.yml` in it.

The script, `scripts/confirm-gates.sh`, without arguments. The **repository** is the one it is run in, which need not be the one the script is in. The **commit** is `HEAD` there when the script starts. The **status** is the call `gh api --method POST repos/{owner}/{repo}/statuses/COMMIT` with the full hash of the commit, and the fields `state`, `context` and `description`, each given with `-f`. `{owner}` and `{repo}` are written so: `gh` fills them in.

- **AC-20**: It refuses, with an exit code that is not 0, a message on stderr that has the text of the table, without running the gates and without a status:

  | When | The message has |
  | --- | --- |
  | A file of the repository is changed, or a new one is there that git does not ignore | `commit` |
  | After `git fetch origin`, the commit is the newest of no branch that the repository knows of `origin` (`refs/remotes/origin/`) | `push` |
  | `gh auth status` fails | `gh auth login` |
  | `.skymill/gates.sh` of the repository is not there, or is not executable | `gates.sh` |
  | On Linux, `id -u` gives `0` | `root` |
  | On Linux, `truncate -s 17T` fails for a new file in `TMPDIR`, or in `/tmp` without that variable | `TMPDIR` |

  The file of the last row is gone afterwards. On macOS the last two are not looked at.
- **AC-21**: Otherwise it runs `.skymill/gates.sh` of the repository, without an argument, and shows what that prints. If the gates pass, it gives the status with `state=success`, with `context=gates/linux` on Linux and `context=gates/macos` on macOS, and with `description=passed on ARCH in N min`. ARCH is what `uname -m` gives, N the whole minutes the gates took. It then ends with exit code 0, and its last line on stdout has the context, `success` and the first 7 characters of the commit.
- **AC-22**: If the gates fail, and AC-26 does not hold, it gives the status with `state=failure`, the same context and `description=failed on ARCH in N min`, and ends with an exit code that is not 0.
- **AC-23**: If, after the gates, `HEAD` is another commit, or a file is changed or new, it gives no status and ends with an exit code that is not 0 and a message that has `changed`.
- **AC-24**: If the status cannot be given, it ends with an exit code that is not 0 and a message that has `not posted` and tells whether the gates passed.
- **AC-25**: It commits nothing, pushes nothing and changes no file and no branch of the repository. After it, `HEAD`, the branch and `git status` are as before. It takes away no branch that the repository knows of `origin`: one that `origin` no longer has is still in `refs/remotes/origin/` afterwards, at the same commit.
- **AC-26**: If the script gets the signal `INT` while the gates run, as from Ctrl-C, it gives no status and ends with exit code 130, also when the gates end after it with a code of their own.

## Test plan

New tests are in new modules of the one binary `crates/skylog/tests/suite`, with names that start with `linux_`. Their tests have `m9_1_ac` and the number in the name.

The first run of skymill was on Linux, on the machine with 20 threads, where the code can be tried. The user decided so, against the rule of the run: the gates fail on `main` there, and a run stops on a base that fails. Here the failures of the base are what this spec is about. So, for that run:

- **The baseline is not run.** It is red by the 149 tests of Problem, at commit 9d9de2b. It would also never end: the test of AC-11 takes memory without limit until its chip is changed. For the same reason nobody runs the whole `test` stage on that machine before the commit of the tests, but with `RAYON_NUM_THREADS=4` in the environment.
- **The red check proves little.** The suite is red before the tests are written. The test writer shows for each new test that it fails without the code.
- **Red on Linux** before the code: AC-1 (once the tests press `secondary-`, every key of the app fails, as Ctrl has none yet), AC-3 (`cmd-l` still shows Go to Line), AC-4 to AC-9, and the words of AC-19.
- **Green before and after**: AC-2.
- **Not seen on Linux**: what is only for macOS. The tests of AC-10 are not compiled there, nor is the half of AC-3 for macOS. The user proves that they compile and pass, and with them the last sentence of AC-12, with `scripts/confirm-gates.sh` on the Mac, for the commit of the pull request, before it is merged.
- **Proven by the run itself**: AC-11, and AC-12 for Arch, by the gates at its end.

### The first revision

The first run made `.github/workflows/gates.yml`, for a pull request, and the tests of AC-13 to AC-18 as they were then, in `linux_ci.rs`. That workflow did not work out, as Constraints and notes tells. The revision takes it away and brings the script. It runs on Linux again, on the branch `skymill/M9-1`. What it changes:

- `linux_ci.rs`: the tests of AC-13 to AC-18 go. One test of the new AC-13 comes.
- `linux_words.rs`: the tests of AC-19 are brought in line with it.
- `linux_confirm.rs`, new: the tests of AC-20 to AC-25.
- Every other test stays as it is. So does the code of AC-1 to AC-11.

Red before the code of the first revision: AC-13 (the workflow is there), the new words of AC-19, and AC-20 to AC-25 (there is no script).

How the tests of the script work. They run on Linux and on macOS, and never talk to GitHub:

- **The repository of a test**: a new one in a `TempDir`, with one commit, and a bare one beside it as `origin`, to which its branch is pushed. Its `.skymill/gates.sh` is a stand-in of the test that notes that it ran and ends with the code the test wants. The real script is run by its full path, from that repository.
- **`gh`**: a stand-in first in `PATH`, as in `release_draft.rs`, that notes its arguments in a file. It fails for `auth status`, or for `api`, when the test wants that.
- **`id` and `truncate`**: for the last two rows of AC-20, stand-ins first in `PATH`, in tests with `#[cfg(target_os = "linux")]`. No test needs root or a disk with ext4.
- **The environment**: `HOME` is a `TempDir` with a `.gitconfig` that has a name and an address. `PATH` is the folder of the stand-ins and then what the test binary has.
- **The minutes**: a test does not wait. It looks for `passed on `, what `uname -m` gives, and ` in 0 min`.

### The second revision

The second run made the script and took the workflow away. Its fast gates and its review passed. Then the gates as a whole did not end: the test of AC-11 hung, and the run was stopped after two hours. The coder found why, as Constraints and notes tells, and that the text of the chip alone cannot help. The review left three findings on the script, which the user took up. The revision runs on Linux again, on the branch `skymill/M9-1`. What it changes:

- `follow_end.rs`: the test of AC-11 waits another way, as `Changes to tests that are there` tells below.
- `linux_confirm.rs`: tests for the new row of AC-20, for the last sentence of AC-25, and for AC-26. A test there that passes only because the script fetches with `--prune` is brought in line.
- Every other test stays as it is. So does all code but `scripts/confirm-gates.sh`.

Red before the code of the second revision: the new row of AC-20 (the script gives the status `failure` for gates that never ran), and the last sentence of AC-25 (the script fetches with `--prune`). Green before and after: AC-26, which the script does already. The test writer shows, with a copy of the script outside the repository, that its test fails without the `trap`. AC-11 is not red: the test ends in most runs.

### Changes to tests that are there

Made with the tests, before any code. Change these things and nothing else in them:

- **Keys**: every key a test presses with `cmd-` is pressed with `secondary-`, which is `cmd-` on the Mac, so nothing changes there. 56 files have such keys, three of them in a `format!`. Four places parse a key themselves, with `Keystroke::parse`, which knows no `secondary-`: `outside_ui.rs`, `tabs_ui.rs`, `scan_ui.rs` and `follow_chips.rs`. They parse with the system of the app under test, as `simulate_keystrokes` does. Texts of messages and comments that say Cmd may stay.
- **Paths**: the tests that call `highlighters_path`, `session_path` or `instance_folder` call them as Constraints and notes has them: in `rules_save.rs`, `outside_session.rs`, `session_start.rs`, `args.rs` and `cli.rs`. Where they expected a path under `Library`, they ask for `Os::MacOs` and expect the same path. `cli.rs` asks for `Os::HERE`.
- **The real `skylog`**: every test that starts it gives it a `HOME` of its own and takes `XDG_CONFIG_HOME` and `XDG_STATE_HOME` out of its environment, so that it never reads the files of the person who runs the tests.
- **macOS only**: `#[cfg(target_os = "macos")]` on each test of AC-10, and on what only such tests use, so that Linux has no warning for it. 36 tests fail on Arch today, and more only pass by luck: on Ubuntu two of `brew_tap.rs` fail that pass on Arch. So the rule is what a test runs, not whether it fails. By module, failing on Arch today: `bundle_app` 8, `bundle_licenses` 2, `bundle_parts` 3, `bundle_plist` 2, `release_download` 7, `release_signed` 5, `brew_cask` 1, `brew_tap` 5, `readme_command` 1, `readme_pictures` 2. `release_draft`, `release_files`, `brew_ci` and the rest of `brew_tap` and `brew_cask` have tests that run a script and pass on Arch: they are macOS only as well.
- **AC-11**: the test scans for `request 00`, which one generated line in 256 has, in place of `INFO`, which three in eight have. It needs a helper of its own or an argument for `endless` of `scan_ui.rs`. Every other test keeps `INFO`. Since the second revision it also waits another way, in both places where it waits: for the first line of the lower pane, and between the 300 frames. It waits with `wait_in_scan` of `filter_ui.rs`, which lets the app run one task between two frames. It no longer waits with `wait_for_lower_at_least` and `assert_stays_at_ends`, which let the app run until nothing is left to do. Its three assertions stay, and the message of the first still has the number of the frame. `assert_stays_at_ends` of `follow_ui.rs` stays as it is, for the other tests that use it. Nothing else changes in `follow_end.rs`.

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
| AC-10 | review | No test of its own. Linux: the gates of the run. macOS: the user, with the script on the Mac. The reviewer checks that no test is gone and none lost an assertion |
| AC-11 | the run, by hand | The `test` stage of the gates ends on the machine of the run. By hand, by the test writer, before the tests are committed: the test alone, each time under `timeout 300`, which is a guard against a run that hangs and no limit of the test. 5 times beside 20 loops that keep a thread busy each, and once more beside them with `RAYON_NUM_THREADS=40`. All 6 end and pass. The reviewer checks that the test changed only the text of its chip and how it waits, and lost no assertion |
| AC-12 | the run, by hand | The gates at the end of the run, for Arch. The user with the script on the Mac, for macOS: both checks on the commit of the pull request |
| AC-13 | unit | No file of that name. `gates.sh` in no file of `.github/workflows` |
| AC-19 | unit | AGENTS.md, in `Tests`: `secondary-`, `cmd-`, `target_os = "macos"`. In `Checks`: `scripts/confirm-gates.sh`. CONTRIBUTING.md: the five names, `TMPDIR`, `16 TiB`, `tmpfs`, `ext4`, `root`, `scripts/confirm-gates.sh`, `gates/macos`, `gates/linux`. `gates.yml` in neither |
| AC-20 | integration | Each row: the code, the text, that the stand-in of the gates did not run, and that nothing was noted for `gh api`. Row 1 twice: a changed file, and a new one. Row 2 twice: a commit that is not pushed, and an older commit of a branch that `origin` has gone on from. Row 4 twice, each committed and pushed: no `.skymill/gates.sh`, and one without the right to run it. Rows 5 and 6 on Linux only. After row 6 the folder is empty |
| AC-21 | integration | Gates that pass: the arguments noted, with the path that has the full hash, `--method POST` and the three fields. The context for the system here. The code, and the last line. Once from a branch, once with `HEAD` detached at `origin/BRANCH` |
| AC-22 | integration | Gates that end with 1: `state=failure`, the same context, `failed on `, and the code |
| AC-23 | integration | Gates that write a new file. Gates that make a commit. Each: the code, the text, nothing noted for `gh api` |
| AC-24 | integration | A `gh` that fails for `api`, with gates that pass and with gates that fail: the code, `not posted`, and `passed` or `failed` |
| AC-25 | integration | After AC-21 and after AC-22: the hash of `HEAD`, the name of the branch and what `git status --porcelain` prints, as before. One more, with gates that pass: a branch that was pushed and then deleted in the bare `origin`. After the script, `refs/remotes/origin/` still has it, at the same commit |
| AC-26 | integration | A stand-in of the gates that sends `INT` to the script, with `kill -INT $PPID`, and then ends with 1: the code 130, and nothing noted for `gh api` |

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
- Ubuntu 24.04 builds and links with the five packages of AC-19, next to a C compiler and `git`.
- 24 test files of the app, and tests of `skylog-core`, make a file with a gap of 16 TiB. ext4 holds no file that long: the `seek` fails with `Invalid argument`. Arch has `/tmp` on a tmpfs, Ubuntu on ext4. On tmpfs `truncate -s 17T` makes such a file at once, on ext4 it fails with `File too large`: that is how the script tells. `/dev/shm` will not do everywhere: a container has it without the right to run programs, and tests write stand-ins they run.
- As root, the tests of files that cannot be read or written fail: root may read and write them.
- AC-11, as the first run had it: in a test, gpui runs what the app gives to the background on the one thread of the test. So that thread combines, in a debug build, what all threads of the scan find. With `INFO` and more than about four threads it falls behind, each frame takes longer than the one before, and the test does not end. With 4 threads the test took 12 s, with 8 over 200 s. The app is not slow for it: there `combine` has a thread of its own, and the benches measure it.
- AC-11, as the coder of the second run found it. That is part of the cause only. A text that fewer lines have makes each round cheaper, and nothing makes the test end. The test waited with `ui.idle(1).await`, which waits for a timer of the test, and the clock of a test moves only when the app has no task left. In a test gpui draws a changed window at once, not at the next frame of a display. So the app goes round: lines are combined, the window is drawn, the drawing takes what the scan has found since, and that is combined again. A round without lines that the scan has newly looked at ends it, whether they match or not. With a log that has no end that is luck, and less likely the longer the scan runs, as each round copies a longer list. Measured in a copy with counters, not in the run that hung: alone the test ended in 21 to 40 s, with up to 72 rounds in one frame. Beside 20 busy loops, and with 40 threads that scan, it did not end: 965 and 460 rounds in one frame when it was stopped. With `wait_in_scan` it ended in 4 to 6 s in 10 runs of 10, under the same load, with 2 rounds in a frame at most. The app has no such round: there `combine` has a thread of its own, and a window is drawn once in a frame of the display. So no code of the app changes for this.
- Other tests wait with `await` while a scan of that log runs: 15 files use `endless` of `scan_ui.rs`, among them `split_sync.rs`, `minimap_pass.rs` and `find_running.rs`. They wait for few frames, and none hung in the eight runs of the gates for this spec. They stay as they are. If one does not end, that is a finding for the user.
- `session_busy::ac24_another_tab_works_while_one_is_indexed_and_filtered` failed once in the container, on 4 threads under load, and passes on Arch. If it fails again, that is a finding for the user, not a test to leave out.
- `outside_session::ac19_a_drop_while_the_session_comes_back` failed once on Arch, under the load of the whole suite, with `the tabs are back already`: it expects that the session is not back when the files are dragged in. It passed in every run of the gates. The same holds for it: a finding for the user, not a test to leave out or to change here.

Why no workflow runs the gates. The first run of this spec made one, for every pull request, with a job on `ubuntu-24.04` and one on `xcode-27`, each with 60 minutes. For pull request #60 the job on Linux built, linted and ran clippy in 22 minutes, and was about halfway through the tests when its time was up: about two hours for one run. The job on macOS was stopped by the user after 15 minutes. So the gates are run where they are fast, on the machines of the user, and the script tells GitHub.

The script:

```text
scripts/confirm-gates.sh

  In a clone of the repository, at a commit that origin has as the newest
  of a branch, with nothing changed. Needs gh, logged in.
```

- It is for a clone kept for it as much as for the one a person works in. On the other machine: `git fetch && git switch --detach origin/BRANCH && scripts/confirm-gates.sh`.
- A status is all it sends. GitHub shows the two contexts as checks of the pull request. Nothing asks for them.
- It posts in the name of whoever is logged in with `gh`. An agent may run it, on the machine it is on: it tells only what the gates gave, for a commit that is pushed. This is unlike the scripts of `Releases` in AGENTS.md.
- The stand-in of the gates in a test must not be the gates of this repository: a test that ran them would run itself.
- It fetches with `git fetch origin` and no `--prune`, which the script of the second run had: in the clone a person works in, that takes away what may be the last name of a commit. So a commit also counts as pushed when it is the newest of a branch that `origin` no longer has. GitHub then takes the status or refuses it, and AC-24 holds.
- AC-26: Ctrl-C in a terminal reaches the script and the gates. Gates that a person stops have not failed, so no check tells of them. The gates may end with a code of their own after the signal, and bash runs a `trap` only when they have ended.
- The new row of AC-20: without it, gates that cannot be started count as failed, and the script, run in another repository by mistake, gives a red check in the name of the user.

No new dependency, in any `Cargo.toml`.

When the code is finished, the coder updates the docs:

- AGENTS.md and CONTRIBUTING.md: as AC-19 tells. Both said that CI runs the gates: that goes.
- PLAN.md: the row `CI`: that no workflow runs the gates, why, and that `scripts/confirm-gates.sh` tells GitHub from each machine. The row of M9: that the gates on Linux and the script are done with this spec, in place of what it says of CI. Under `Linux before M9`: that the one test did not end with 20 threads, and why, as the coder of the second run found it, and that it now waits with one task of the app between two frames. The decisions: config and state folders of XDG, the socket with the session, and tests of the scripts for macOS only there.

## Open questions

