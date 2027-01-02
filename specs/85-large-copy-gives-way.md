---
id: 85
title: A large copy gives way to what is copied after it, from a menu or in another app
status: implemented  # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: low            # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/85
---

## Problem

A large copy from a log is written to the clipboard only when it is ready, which can take seconds. What was copied after Cmd-C in another app, or with `Copy` or `Cut` from the menu of a text field of Skylog, is then replaced by the lines of the log. What is pasted is wrong, and may be many MB. Spec M2-3 says in AC-17 that only the later one counts, and since #69 that holds for Cmd-C and Cmd-X in a text field, but for nothing else.

## Goal

A copy from a log that is not yet done never replaces what was put on the clipboard after it: by any `Copy` or `Cut` of Skylog on macOS and Linux, and by any other app on macOS.

## Non-goals

- Linux, for what another app copies: it stays as today. X11 has no cheap way to tell, and Wayland tells nothing to a window without the keys.
- A change of the clipboard in the moment between the last look at its change count and the write.
- Reading the clipboard to compare it. It can block: on X11 for up to 4 seconds.
- How fast a copy is, its limits of 100 MB and 16 MB, and the texts of `Cannot copy`.
- What `Edit > Copy` does while the keys are in a dialog.
- An upgrade of gpui, and a change count from gpui itself.

## Acceptance criteria

A **copy from a log** starts with Cmd-C in a pane, or with `Edit > Copy` while a pane has the keys. It **runs** from then until it **ends**: it has written the clipboard, or it has shown `Cannot copy`, or it was dropped. A copy that is **dropped** never writes the clipboard and shows no dialog, also if it would have failed. The clipboard then has what the later step put there. A copy that **lands** writes its lines, as AC-13 of spec M2-3 says.

A **field** is a text field of Skylog: that of the find bar, that of the filter bar, that of `Go to Line`, and a pattern of `Highlighters`. The **menu of a field** is the one a right-click in it shows. Its items `Cut` and `Copy` send the actions `input::Cut` and `input::Copy` of `gpui_kit::component` to that field, without a key.

The examples start the same way: a generated log of 200,000 lines, the clipboard has `on the clipboard before`, then Cmd-A and Cmd-C in the pane. That copy is **the large copy**. Nothing has let it work yet when the next step comes.

Copy and Cut that come without a key, on macOS and Linux:

- **AC-1**: With `typed` in the find field, all of it selected, `Copy` from the menu of the field drops the large copy. Once it has ended, the clipboard has `typed`.
- **AC-2**: With the same start, `Cut` from the menu of the field drops the large copy. Once it has ended, the clipboard has `typed`, and the field is empty.
- **AC-3**: With the same start, `Edit > Copy` while the find field has the keys drops the large copy. Once it has ended, the clipboard has `typed`. The same holds for the field of the filter bar.
- **AC-4**: With `typed` in the find field and nothing selected in it, neither `Edit > Copy` nor the action `input::Copy` counts: the large copy lands.
- **AC-5**: With `typed` in the find field, all of it selected, the actions `input::Paste` and `input::SelectAll` do not count: the large copy lands.
- **AC-6**: AC-1 and AC-2 hold in the field of the filter bar, in the field of `Go to Line` with `123` in place of `typed`, and in a pattern of `Highlighters`.
- **AC-7**: A copy from a log that starts after such a step is not dropped by it. After AC-1, Escape closes the find bar, and Cmd-C in the pane starts a second copy before the first has ended. Once both have ended, the clipboard has the lines of the log.

The change count. `app::watch_clipboard` and `app::clipboard_count` are new, see the notes:

- **AC-8**: After `app::watch_clipboard(count, cx)`, a copy from a log is dropped if `count` gives another number when the copy has its text than it gave at Cmd-C. Example: `count` gives 7 at Cmd-C. Then the clipboard gets `from another app` and `count` gives 8. Once the large copy has ended, the clipboard has `from another app`.
- **AC-9**: If `count` gives the same number at both times, the copy lands. Example: `count` gives 7 all the time.
- **AC-10**: If `count` gives `None` at Cmd-C, or when the copy has its text, the copy lands. Examples: `None` all the time. `Some(7)` at Cmd-C and `None` after it. `None` at Cmd-C and `Some(8)` after it.
- **AC-11**: A copy from a log that starts after a change is not dropped by it. `count` gives 7, Cmd-C, `count` gives 8 from then on, and a second Cmd-C in the pane before the first copy has ended. Once both have ended, the clipboard has the lines of the log.
- **AC-12**: A dropped copy that fails says nothing. In a generated log of 2,000,000 lines, which is more than 100 MB: `count` gives 7, Cmd-A, Cmd-C, the clipboard gets `from another app` and `count` gives 8. Once the copy has ended, no dialog is open and the clipboard has `from another app`. With `count` at 7 all the time, the dialog `Cannot copy` is shown, as AC-15 of spec M2-3 says.
- **AC-13**: Without `app::watch_clipboard` nothing is asked, and a copy is as before this spec but for AC-1 to AC-7: every test of today passes as it is.
- **AC-14**: `app::clipboard_count()` gives `Some` on macOS where the process has a general pasteboard. It gives `None` where it has none, and on Linux. Spec 95 says how that is told.

## Test plan

All tests are headless, in new modules of the one binary `crates/skylog/tests/suite`, with names that start with `copy_`. They run the real app, through `Ui` of `filter_ui.rs`, since where Skylog counts a step is not given. Existing tests stay as they are. If one of them says otherwise than this spec, the test writer leaves it and says so.

How to see things:

- **The log**: `generated(200_000)` of `filter_ui.rs`, and `generated(2_000_000)` for AC-12. No file is written.
- **The large copy does not work between two steps**: a copy works only when the executor runs. So from Cmd-C to the step that should count, a test uses only what does not run it: `act`, `press`, `type_text`, clicks and `window.dispatch_action`. Never `settle`, `wait`, `idle` or `run_until_parked`, and no helper that calls one of them, as `open_highlighters` of `rules_ui.rs`. Right before that step each test asserts that the clipboard still has `on the clipboard before`: without that it proves nothing.
- **The copy has ended**: after `Ui::settle`, which runs what is due until nothing is. For AC-12 that takes some seconds in a debug build.
- **It landed**: the clipboard has more than 1,000,000 bytes, and they start with the first line of the log, `SyntheticLog::new(200_000).line(0)`.
- **The menu of a field**: it is a menu of the system, which no test can click. A test gives the field the keys and sends what the item sends: `window.dispatch_action(Box::new(input::Copy), cx)`, and `input::Cut` for `Cut`.
- **`Edit > Copy`**: `menu_item("Edit", "Copy", cx)`, sent with `window.dispatch_action`, as `ac18_the_menu_edit_has_copy_and_select_all` of `selection.rs` does.
- **A field with the keys**: the find field by `secondary-f`, that of the filter bar by `secondary-alt-f`, `Go to Line` by `secondary-l`, `Highlighters` by `secondary-shift-h` and a click in a pattern. All of the text is selected by `secondary-a`.
- **A dialog without `settle`**: `press` its key, then `act` for the frames it needs. If `Go to Line` or `Highlighters` does not show that way, the test writer says so, leaves that field out of the test of AC-6, and the reviewer checks it in the code.
- **The count**: an `Rc<Cell<Option<u64>>>` that the test changes, given to `app::watch_clipboard` after `app::init` and before Cmd-C. Another app that copies is `cx.write_to_clipboard` and a new number in the cell.
- **No dialog**: `alert` of `selection.rs`, or what the `instance_*` modules use for dialogs.
- **The keys of the system**: `secondary-`, as AGENTS.md says.
- AC-4 and AC-5 hold before any code changes: their tests pin them. The tests of AC-8 to AC-14 need the new names, so they do not compile before the code is there. They are in a module of their own.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | headless | The find field |
| AC-2 | headless | The find field. `find_text` is empty after it |
| AC-3 | headless | The find field and the field of the filter bar, a test each |
| AC-4 | headless | `Edit > Copy` and `input::Copy`, a test each. The cursor is at the end of `typed` |
| AC-5 | headless | Both actions in one test, `input::Paste` first |
| AC-6 | headless | A test for each field, `Copy` and `Cut` in each |
| AC-7 | headless | The second Cmd-C comes without `settle` after Escape. Asserts before it that the pane has the keys and still has all lines selected |
| AC-8 | headless | The example |
| AC-9 | headless | The example. This is also the test that the large copy lands at all |
| AC-10 | headless | The three examples, a test each |
| AC-11 | headless | The example |
| AC-12 | headless | Both halves, a test each. No other test has a log this large |
| AC-13 | headless | Cmd-A and Cmd-C without `watch_clipboard`, the clipboard gets `from another app` before `settle`: the copy lands. The rest is the tests of today |
| AC-14 | headless | On macOS the tests of spec 95, `#[cfg(target_os = "linux")]` for `None`. It only reads the count, never the clipboard, and writes nothing |

No test writes a file. No test reads or writes the clipboard of the system: all but that of AC-14 have the clipboard of the test platform. No test has a timing limit.

## Constraints and notes

New public names, which the tests use:

```rust
// skylog: app.rs
/// From now on a copy from a log asks `count` for the change count of the
/// clipboard: a number that is another one after each change of the
/// clipboard, by any app. `None`: not known. Without this call nothing is
/// asked.
pub fn watch_clipboard(count: impl Fn() -> Option<u64> + 'static, cx: &mut App);

/// The change count that the system gives: on macOS that of the general
/// pasteboard, on Linux `None`.
pub fn clipboard_count() -> Option<u64>;
```

What `run` does, which no headless test can prove:

- It calls `watch_clipboard(clipboard_count, cx)` in every start that becomes an app, before it opens the window.

Notes:

- Likely touched: `LogView::copy` and `LatestCopy` in `crates/skylog/src/log_view.rs`, `copies_in_a_field` in `keys.rs`, `main_view.rs` or `around_field` of `filter_bar.rs` for the actions, `app.rs` for the new names.
- `LogView` stays plain gpui.
- A field tells that it copied nothing by passing the action on: `copy` and `cut` of gpui-base call `cx.propagate()` when nothing is selected.
- On macOS a `Copy` in a field changes the count too. Both ways may drop the same copy.
- The count of macOS: `NSPasteboard::generalPasteboard().changeCount()` of `objc2-app-kit`. Both are safe calls in 0.3.2. `unsafe` stays forbidden.
- One new dependency, of the crate `skylog` and for macOS only: `objc2-app-kit = { version = "0.3.2", default-features = false, features = ["NSPasteboard"] }`, under `[target.'cfg(target_os = "macos")'.dependencies]`. gpui brings this version, so `Cargo.lock` gets no new package. Checked on 31 December 2026: a crate with only this line and `#![forbid(unsafe_code)]` builds and reads the count. No other new dependency, in any crate.
- If the test of AC-14 in `bundle_licenses.rs` fails after that, the coder runs `scripts/licenses.sh`.
- Nothing reads the clipboard because of this.

Checked in review and not by tests:

- A copy that will be dropped gives up after the slice it is in, as after a later Cmd-C today. It does not read on to its end.
- `count` is asked on the UI thread, at Cmd-C and at most once after each slice.
- The tests of #69 in `selection.rs` still pass: Cmd-C and Cmd-X in a field count, also in a window that has nothing but a field.
- By hand on a Mac, once, as the issue says: a large log, Cmd-A, Cmd-C, at once copy a word in another app, wait, paste. The word is pasted.

When the code is finished, the coder adds:

- To README.md, where it tells of Cmd-C: a copy that takes long gives way to what is copied after it, in Skylog, and on macOS in any other app. On Linux, what another app copies meanwhile is replaced when the copy is done.
- To AGENTS.md, "Tests": a test gives the change count of the clipboard with `app::watch_clipboard`. Without it nothing is asked.

No bench to run: nothing is done per frame, and a copy asks one number after each slice of 4 ms.

## Open questions

None.
