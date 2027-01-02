---
id: 95
title: The change count of the clipboard is unknown where macOS gives no pasteboard
status: implemented     # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: low            # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/95
---

## Problem

On macOS a process can be without a general pasteboard: one of a user who has no desktop, or one in a sandbox. `app::clipboard_count()` panics there, inside `objc2-app-kit`, which takes the pasteboard as always there. The test `copy_count::ac14_macos_gives_a_change_count` of spec 85 panics with it, so `.skymill/gates.sh` fails in such a place. The app asks the same function at each copy from a log.

## Goal

Where macOS gives no general pasteboard, `app::clipboard_count()` gives `None` and does not panic, and where it gives one the count is still `Some`.

## Non-goals

- A clipboard that works without a pasteboard, and what gpui does there.
- When a copy asks for the count, and what it does with it: `watch_clipboard`, `LogView` and `LatestCopy` stay as they are.
- Linux: `clipboard_count()` still gives `None`.
- No message at all on stderr where there is no pasteboard. AC-4 allows one.
- An upgrade of `objc2-app-kit` or of gpui.
- `unsafe`, a new dependency, and a public function that takes the pasteboard as an argument.

## Acceptance criteria

All but AC-6 are for macOS.

**The probe** tells if a process has a general pasteboard, without asking Skylog and without reading the clipboard:

```sh
/usr/bin/osascript -l JavaScript -e 'ObjC.import("AppKit"); $.NSPasteboard.generalPasteboard.isNil()'
```

It prints `false` where **a pasteboard is there**, and `true` where there is **none**. It tells this of itself, which is the same for the process that starts it.

**The sandbox** runs a command without a pasteboard, and so all that the command starts:

```sh
/usr/bin/sandbox-exec -p '(version 1)(allow default)(deny mach-lookup (global-name "com.apple.pasteboard.1"))' COMMAND [ARGUMENT...]
```

**The message** is the line that `objc2-app-kit` writes to stderr when it panics for the missing pasteboard. It has the text `unexpected NULL returned from +[NSPasteboard generalPasteboard]`.

- **AC-1**: Where a pasteboard is there, `app::clipboard_count()` gives `Some`. A `clipboard_count` that always gives `None` fails this.
- **AC-2**: Where there is none, `app::clipboard_count()` gives `None` and does not panic.
- **AC-3**: In the sandbox the probe prints `true`, and a process in the sandbox gets `None` from `app::clipboard_count()` without a panic, at the first call and at the second.
- **AC-4**: A process without a pasteboard writes the message at most once, however often it calls `app::clipboard_count()`. Example: two calls in the sandbox, and stderr of the process has the message once or not at all.
- **AC-5**: A copy from a log with a count that is not known is as before. The tests of AC-8 to AC-13 of spec 85 in `copy_count.rs` pass as they are.
- **AC-6**: On Linux `app::clipboard_count()` gives `None`. The test `copy_count::ac14_linux_gives_no_change_count` passes as it is.

## Test plan

The tests of AC-1 to AC-4 are in a new module `copy_no_pasteboard.rs` of the one binary `crates/skylog/tests/suite`. The whole module has `#[cfg(target_os = "macos")]`, as it runs tools of macOS. The names of its tests start with the numbers of their criteria, as in `copy_count.rs`.

The test writer removes `ac14_macos_gives_a_change_count` from `copy_count.rs`: the test of AC-1 and AC-2 takes its place. Nothing else in `copy_count.rs` changes, and no other test of today.

How to see things:

- **The probe**: `std::process::Command` with `/usr/bin/osascript` and the arguments above. Its stdout without the line end is `false` or `true`. If it is anything else, or the probe cannot be started, the test fails and shows the exit status, stdout and stderr of the probe. It never passes on a guess.
- **One test for AC-1 and AC-2**, called **the plain test** below: it runs the probe, then calls `app::clipboard_count()` two times, and asserts after each call that `is_some()` is what the probe told: `true` for `false` of the probe, `false` for `true`. It never takes the result of `clipboard_count()` to decide what to assert. Where the gates run on a desktop this proves AC-1, and where they run without a pasteboard AC-2.
- **One test for AC-3 and AC-4**, in these steps:
  1. **Can a sandbox be made here?** It runs `/usr/bin/true` in the sandbox. A process that is in a sandbox itself cannot make this one: `sandbox-exec` then exits with a failure and writes `sandbox_apply` to stderr. In that case alone the test prints `skipped: no sandbox in a sandbox` and passes. If `sandbox-exec` cannot be started, or fails in another way, the test fails.
  2. **The sandbox hides the pasteboard**: the probe, run in the sandbox, prints `true`. If not, the test fails and says that the sandbox no longer hides the pasteboard.
  3. **The plain test in the sandbox**: it runs the binary of the tests itself in the sandbox, `std::env::current_exe()` with the arguments `--exact copy_no_pasteboard::NAME --nocapture`, where `NAME` is the name of the plain test. That run exits with success, and its stdout has `1 passed`: without that a wrong name would pass with no test run. This is AC-3.
  4. **The message**: stderr of that run has the message at most once. This is AC-4. `--nocapture` is what lets it through to stderr.
- AC-5 and AC-6 have no new test: the tests named there are the proof.

Before the code changes: the plain test passes on a desktop, and so pins AC-1. The test of AC-3 and AC-4 fails, since the run in the sandbox panics. In a place without a pasteboard the plain test fails too.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | headless | The plain test, where a pasteboard is there |
| AC-2 | headless | The plain test, where there is none |
| AC-3 | headless | Steps 1 to 3. Skipped only as step 1 says |
| AC-4 | headless | Step 4, in the same test and of the same run as AC-3 |
| AC-5 | headless | The tests of today, unchanged |
| AC-6 | headless | The test of today, unchanged |

No test reads or writes the clipboard of the system: the probe and `clipboard_count()` ask only if there is a pasteboard, and for its count. No test writes a file. No test has a timing limit.

## Constraints and notes

- `unsafe` stays forbidden. No new dependency, and no change of a `Cargo.toml`.
- The public names stay as they are: `app::clipboard_count() -> Option<u64>` and `app::watch_clipboard`. `run` still calls `watch_clipboard(clipboard_count, cx)`.
- Likely touched: `clipboard_count` in `crates/skylog/src/app.rs`, and nothing else in `src/`.
- `clipboard_count` may remember, for the rest of the process, that there is no pasteboard. A process does not get one later. It never remembers a count.
- `objc2-app-kit` 0.3.2 has no safe call that gives a pasteboard that may be missing: `generalPasteboard`, `pasteboardWithName` and `pasteboardWithUniqueName` all panic. A panic of it can be caught while panics unwind, and no profile of the workspace has `panic = "abort"`.
- Nothing reads the clipboard because of this.

Checked on 2 January 2027, on macOS 27.3.1, with a crate that has only `objc2-app-kit` 0.3.2 and `#![forbid(unsafe_code)]`:

- In the sandbox, `NSPasteboard::generalPasteboard().changeCount()` panics with the message of the issue, and the probe prints `true`. Outside it prints `false`, in 70 ms.
- `std::panic::catch_unwind` around that call gives the count outside the sandbox, and an error in it. The message still goes to stderr at each panic, so AC-4 needs more than that.
- The two tests of the plan, written for that crate: both pass with a count that catches the panic and remembers it. The test of AC-3 fails with the code of today. The plain test fails with a count that is always `None`.
- The binary of the tests of Skylog, as built from `edb8f5e`, run in the sandbox with `--exact copy_count::ac14_macos_gives_a_change_count --nocapture`: it fails with the message, as in the issue. The tests of AC-10 of spec 85 pass in the sandbox.
- A sandbox in a sandbox: `sandbox-exec` with the profile above exits with 71 and writes `sandbox-exec: sandbox_apply: Operation not permitted`. With a profile that denies nothing it works there, so step 1 has to try the profile of the test.

Checked in review and not by tests:

- Where a pasteboard is there, `clipboard_count` asks the system at each call, as today.
- The doc comment of `clipboard_count` tells of the missing pasteboard.

By hand, once:

- On a Mac with a desktop, outside any sandbox: `cargo test --locked -p skylog --test suite copy_no_pasteboard -- --nocapture` passes and does not print `skipped`.
- As the issue says, as a user without a pasteboard: the same command passes, and `.skymill/gates.sh` does.

When the code is finished, the coder changes:

- Spec 85, AC-14, to: "`app::clipboard_count()` gives `Some` on macOS where the process has a general pasteboard. It gives `None` where it has none, and on Linux. Spec 95 says how that is told." And in the row of AC-14 of its test plan, in place of the first sentence: "On macOS the tests of spec 95, `#[cfg(target_os = "linux")]` for `None`."
- AGENTS.md, "Tests": a test that needs a process without a pasteboard runs itself again under `sandbox-exec`, as `copy_no_pasteboard.rs`. In a process that is in a sandbox itself it cannot, and says so.
- README.md stays as it is: nothing that a user sees changes.

No bench to run: the count is asked at Cmd-C and at most once after each slice of a copy, as before.

## Open questions

None.
