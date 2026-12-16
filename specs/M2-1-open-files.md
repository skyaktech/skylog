---
id: M2-1
title: Open real files in the app
status: implemented     # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/2
---

## Problem

`skylog-core` can read files of any size, but the app cannot open one. It only shows a log it makes up.

## Goal

The app opens a log file, from a dialog or from the command line. It shows the first lines while the rest is still being indexed, tells the line count and the progress in a status bar, and explains why a file cannot be opened.

This is spec 1 of 4 for milestone M2.

## Non-goals

- Horizontal scrolling, very long lines, and how tabs and control characters look: spec 2 of M2. Until then, a file with a very long line can make the app stall.
- Select and copy: spec 3 of M2.
- Go to line, and themes that follow the system while the app runs: spec 4 of M2.
- Several files at once, dropping a file on the window, recent files, and reopening files at the next start: M7.
- Following a file that grows: M5.
- A button to cancel indexing. Opening another file, or closing the window, stops it.
- `--bench` on a real file.

## Acceptance criteria

Arguments:

- **AC-1**: The arguments mean:

  | Arguments | At the start | Bench |
  | --- | --- | --- |
  | none | no file | no |
  | `server.log` | the file `server.log` | no |
  | `--lines 42` | a generated log of 42 lines | no |
  | `--bench 3` | a generated log of 1,000,000,000 lines | 3 s |
  | `--lines 42 --bench 3`, in any order | a generated log of 42 lines | 3 s |
  | anything with `--help` or `-h`, before a mistake | the usage, as today | |

- **AC-2**: Mistakes are explained as today, on stderr and with exit code 1. New or changed messages:

  | Arguments | Message |
  | --- | --- |
  | `a.log b.log` | `only one file can be opened, not also 'b.log'` |
  | `a.log --lines 5`, in any order | `--lines cannot be used with a file` |
  | `a.log --bench 3`, in any order | `--bench cannot be used with a file` |
  | `--follow`, or anything else unknown that starts with `-` | `unknown argument '--follow'` |

- **AC-3**: The usage text names `FILE`, `--lines`, `--bench` and `--help`.

The window at the start:

- **AC-4**: Without a file, the window has the title `skylog`, the text `No file open` and a button `Open…`. There is no log, and both texts of the status bar are empty.
- **AC-5**: With a file as argument, the window ends up as if the file had been chosen in the dialog (AC-10), or as if opening it there had failed (AC-19).
- **AC-6**: With a generated log, the window looks as it does today, with the title `skylog: 7 generated lines` for 7 lines. The left text of the status bar is `7 lines`, the right one is empty. `--bench` starts in the middle, as today.

Opening a file:

- **AC-7**: Cmd-O, the button `Open…` and the menu item `Open…` in the menu `File` each show the file dialog of the system. It takes one file, and no folders. Cmd-O and the menu item work with and without an open log.
- **AC-8**: While the file dialog is open, none of them shows a second one. After it was closed, they work again.
- **AC-9**: Cancelling the file dialog changes nothing.
- **AC-10**: A chosen file is shown: the title is its file name, the first line is at the top, and the rows have the text of the lines. The keys of the log work without a click.
- **AC-11**: If a log is open already, the chosen file takes its place in the same window and starts at its first line. Indexing of the earlier file stops, and that file is closed soon, not after the rest of it was read.
- **AC-12**: If a file is asked for while an earlier one is still being opened, the one asked for last is shown and stays.
- **AC-13**: An empty file is shown as a log without lines: the title is its name, the status bar says `0 lines` and `0 bytes`, and `No file open` is not shown.

The status bar:

- **AC-14**: The left text is the number of lines found so far: `0 lines`, `1 line`, `999 lines`, `1,000 lines`, `64,000,000 lines`.
- **AC-15**: When indexing is complete, the right text is the size of the file, in units of 1000 as in the Finder, with two decimals that are cut and not rounded:

  | Bytes | Text |
  | --- | --- |
  | 0 | `0 bytes` |
  | 1 | `1 byte` |
  | 999 | `999 bytes` |
  | 1000 | `1.00 KB` |
  | 999,999 | `999.99 KB` |
  | 1,234,567 | `1.23 MB` |
  | 8,000,000,000 | `8.00 GB` |
  | 17,592,186,044,416 | `17.59 TB` |

- **AC-16**: While a file is being indexed, the right text is `Indexing 42%`: the part of its bytes that is indexed, rounded down.
- **AC-17**: Lines are shown before indexing ends. In a file that takes minutes to index, its first lines are drawn, can be scrolled, and are counted on the left, while the right text still starts with `Indexing`.
- **AC-18**: More lines do not move the log. The line at the top, and how far it is scrolled, stay the same when lines are added at the end, also after the key End went to what was the last line then.

Errors:

- **AC-19**: If a file cannot be opened, a dialog of the app says `Cannot open server.log`, with the file name, and the reason:

  | Cause | Reason |
  | --- | --- |
  | It does not exist | `The file does not exist.` |
  | No permission to read it | `You do not have permission to read it.` |
  | A folder, a named pipe or anything else that is not a regular file | `It is not a regular file.` |
  | A UTF-16 byte order mark | `It is UTF-16, which skylog cannot read yet.` |
  | Anything else | the message of the system |

- **AC-20**: The button `OK`, Enter and Escape close that dialog. After that the keys of the open log work again, without a click.
- **AC-21**: A file that cannot be opened leaves the window as it was: the open log with its position, title and status bar, or the window without a file.

## Test plan

All tests are modules of the one binary `crates/skylog/tests/suite` and run without a window on screen.

Existing tests that contradict this spec are changed to match it, not kept: `args.rs` (no arguments, the fields of `Options`, and `server.log` as an unknown argument), `app.rs` (`Options`, and what `app::open` returns). All others stay as they are.

How to see things, tried with a throwaway test on gpui-kit 1.0.0:

- The file dialog: `did_prompt_for_paths` and `simulate_path_prompt_response` of `TestAppContext`. The second one also gets the options of the dialog.
- The title: `VisualTestContext::window_title`. The menu: `App::get_menus`.
- Texts: `gpui_kit::base::test_support::texts(window)` after `render_frame`, with the element ids around each text in `path()`. It reports only texts drawn with a component such as `Label`.
- The error dialog: the element with the role `AlertDialog`, its `label()` and `description()`. `window.within("dialog").click("ok", cx)` clicks the button. The focus comes back to the log some 100 ms of test time after the dialog is gone.
- Rows of the log: `LogView::frame`, as in the tests of today.

**Waiting.** Files are indexed on real threads, but the clock of the tests is simulated and runs much faster. Use async tests with `wait_for` and a limit of 600 seconds of test time, and sleep 1 ms of real time in its condition. `run_until_parked` does not wait for indexing.

**The huge file.** The sparse file from the test plan of spec M1-2: 300 short lines, a gap of 1 GiB, `\n`, 300 short lines, a gap of 16 TiB, `\nend\n`. 601 lines are found within a second, then nothing for more than 10 minutes. Never draw line 300, which is the gap of 1 GiB: stay within the first 250 lines, and do not use End or the scrollbar on it. Close the log or the window at the end of the test.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | unit, `args::parse` | Every row |
| AC-2 | unit, plus the real binary for one of them | Every row, and the messages of today |
| AC-3 | unit | |
| AC-4 | headless | |
| AC-5 | headless | A good file and a missing one |
| AC-6 | headless | |
| AC-7 | headless | Each way without a log, Cmd-O and the action of the menu item also with one. Look the item up in the menus |
| AC-8 | headless | Ask twice, answer once, then nothing is pending. Then ask again |
| AC-9 | headless | With and without a log |
| AC-10 | headless | Some hundred lines. Press Down and check the position |
| AC-11 | headless | First the huge file, scrolled down some lines, then a small one. Closed: no entry of `/dev/fd` has its inode any more, with a guard of 60 seconds, as for AC-15 of spec M1-2 |
| AC-12 | headless | The first file as argument, the second with Cmd-O at once. Several iterations, so that the order of background work differs |
| AC-13 | headless | |
| AC-14 | unit, `status::lines` | Plus one headless check of the left text |
| AC-15 | unit, `status::size` | Plus one headless check of the right text |
| AC-16 | unit, `status::indexing` | Include 0 of 0 bytes, which is 0%, and numbers near `u64::MAX`. The headless check is AC-17 |
| AC-17 | headless | Huge file |
| AC-18 | headless, `LogView::set_source` | Generated logs of 1,000, then 5,000 lines: from the middle of a line, and after End |
| AC-19 | headless | Every row but the last. Make the pipe with the `mkfifo` command, use mode `000` for no permission |
| AC-20 | headless | All three ways |
| AC-21 | headless | With a log scrolled down some lines, and without one |

## Constraints and notes

Interface, so that tests and code agree:

```rust
// args.rs
pub struct Options {                 // Clone + Debug + PartialEq, Default: Start::Empty, no bench
    pub start: Start,
    pub bench: Option<Duration>,
}

/// What the window shows first.
pub enum Start {                     // Clone + Debug + PartialEq
    Empty,
    File(PathBuf),
    Generated { lines: u64 },
}

// app.rs: the actions Open and Quit, and
pub fn open(options: Options, cx: &mut App) -> Task<Result<(AnyWindowHandle, Entity<MainView>)>>;

// main_view.rs, new: what is in the window
pub struct MainView { /* private */ }
impl MainView {
    /// `None` while no file is open.
    pub fn log_view(&self) -> Option<&Entity<LogView>>;
}
/// Element ids: the button, and the elements around the two texts of the status bar.
pub const OPEN_BUTTON: &str = "open-file";
pub const STATUS_LEFT: &str = "status-left";
pub const STATUS_RIGHT: &str = "status-right";

// status.rs, new: the texts of the status bar
pub fn lines(count: u64) -> String;
pub fn size(bytes: u64) -> String;
pub fn indexing(progress: skylog_core::file::Progress) -> String;

// log_view.rs
impl LogView {
    /// Shows other lines at the same position, or at the nearest one in range.
    pub fn set_source(&mut self, source: Rc<dyn LineSource>, cx: &mut Context<Self>);
}
```

- `args::parse` and `args::Command` keep their signatures.
- `LogView` stays plain gpui and knows nothing about files. The status bar, the button and the error dialog come from gpui-kit (`StatusBar`, `Button`, `AlertDialog`). The texts in the window are drawn with `Label`, so that tests can read them.
- `skylog-core` does not change.

Checked in review and not by tests:

- The UI thread never waits for the disk to open or index a file. `FileLog::open_in_background` reads the start of the file itself, so it is called in the background too. Drawing still reads the visible lines, as `LogView` does today.
- While a file is being indexed, the app takes at most one snapshot per frame, and draws again only if something changed. Once indexing has ended, nothing goes on running or redrawing.
- If reading fails while indexing, the lines found so far stay, and the right text of the status bar is `Indexing failed: ` with the message of the system.

When the code is finished, look at the running app through the `driver` feature (see AGENTS.md) and take screenshots in light mode: the window without a file, the 8 GB file of the benches (`target/tmp/generate-log-default.log`, or a new one from `generate-log`), and the error dialog. Check that nothing is cut off or overlaps. With the 8 GB file open and scrolled to the end, memory stays under 200 MB (`footprint -p PID`). Give the number in the final answer, or say so if the app could not be started.

Then update the docs:

- README.md: skylog opens files now. Show `cargo run --release -- server.log`, and add Cmd-O to the keys.
- PLAN.md, M7: one path as argument works since M2. Dropping files and more than one path are still to do.

Dependencies allowed: `tempfile` as a dev-dependency of `crates/skylog`. It is already in the workspace. The coder adds it and updates `Cargo.lock`. Nothing else.

## Open questions

None.
