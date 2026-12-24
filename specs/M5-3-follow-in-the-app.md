---
id: M5-3
title: Show what is appended to the open file, keep chips up to date, and follow the end
status: approved     # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/5
---

## Problem

`skylog-core` follows a file since specs M5-1 and M5-2, but the app does not use it. A log that is open stays as it was: new lines never show, a file that was rotated shows lines that are gone, and nobody can keep the newest lines on screen.

## Goal

The app watches the file it shows. Lines that are appended appear, and the chips take them in without scanning the file again. A file that was cut, rewritten or replaced is shown anew, and the status bar tells when the file is gone. `Follow` keeps every pane at its end, like `tail -f`.

This is spec 3 of 3 for milestone M5, and ends it.

## Non-goals

- A way for the user to switch watching off, and settings for it: how often the file is polled.
- A notice that the file was loaded again. The panes show it: they are at the first line of the new file, or at its end with `Follow`.
- Keeping the place, the selection or anything found over a load.
- Going on with a search of the find bar when lines come: it covers the lines there are when it starts, as since spec M4-2.
- A button for `Follow` in the window, `Follow` on by itself for a new file, and `Follow` by the key End.
- Keeping `Follow` or anything else for the next start: M7.
- A line of many MB that grows: it is read again from its start after each append (spec M5-1).
- What a pane of an earlier load shows in the frames before the new load is on screen. It must not crash.

## Acceptance criteria

Lines have the numbers on screen, counted from 1. The **upper** and the **lower pane**, **split** and **in place** are as in spec M3-3. The **left** and the **right text** are those of the status bar. A pane is **at its end** when it is where the key End puts it.

The app **watches** the files it opens once `app::watch_files` was called: it follows them with `FileLog::follow` of specs M5-1 and M5-2. The app that a user starts calls it before its window opens, with `FollowOptions::default()`. Everything below is for a watched file, but AC-1.

A **fresh window** is a second window that opens the file as it is now, gets the same chips in the same order, on or off, and the same mode, and has come to rest. Two windows **show the same** when they have the same left text and the same number at each chip, and when each pane, scrolled to the same place, has the same rows: numbers, texts, what is colored and what has a strip.

The examples use the file of AC-10 of spec M3-2, `table.log`:

| Line | Text |
| --- | --- |
| 1 | `INFO start` |
| 2 | `ERROR disk a.b` |
| 3 | `DEBUG axb` |
| 4 | `WARN slow ERROR` |
| 5 | `INFO error disk` |
| 6 | `DEBUG idle` |

Watching:

- **AC-1**: Without `app::watch_files`, a file is taken as it is when it is opened, as before this spec: what is appended never shows, and every test of today passes as it is.
- **AC-2**: `app::watch_files` counts for the files opened after it, in every window. A generated log (`--lines`) is as before.

Lines that come:

- **AC-3**: What is appended shows without a key or a click: after `ERROR late\n` the left text is `7 lines`, and line 7 is on screen, as the six lines do not fill the window.
- **AC-4**: A last line without a line ending is shown, and changes when more of it comes: after `WARN ha` the log has line 7 `WARN ha`, after `lf\n` line 7 is `WARN half`, and the left text is `7 lines` both times.
- **AC-5**: Lines that come move nothing: each pane keeps its position, its sideways position and its selection, and the keys stay where they are. In a log of 1,000 lines scrolled to line 400, the top row is line 400 after 1,000 more lines came.
- **AC-6**: The right text is `Indexing 42%` from when a file is opened or loaded again until all of it has been indexed once. After that it is the size of the file, which grows with it, and never `Indexing` again for what is appended.
- **AC-7**: Once everything written is on screen and nothing scans, the window comes to rest: it draws no more frames until something changes.
- **AC-8**: The window works while lines come without end: the panes scroll and take clicks, chips can be added and removed, and the find bar finds.

Chips:

- **AC-9**: Chips that are on take in what is appended. With the include `disk`, the left text is `2 of 6 lines` and the lower pane has lines 2 and 5. After `DEBUG disk full\n` and `INFO ok\n` it is `3 of 8 lines`, the chip shows `3`, and the lower pane has lines 2, 5 and 7. In place, the one pane has them.
- **AC-10**: The last line is filtered as it is now. With the regex include `full$`: after `INFO disk full`, without a line ending, line 7 passes. After ` again\n` it passes no longer and is gone from the lower pane, and the chip shows one less.
- **AC-11**: After any series of appends, with any chips, once the window has come to rest it shows the same as a fresh window. This holds for includes and excludes, for chips that were off while lines came and are switched on then, for a chip added while lines come, for a chip changed by a double click, and in both modes.
- **AC-12**: A chip that has looked at every line stays as it is while lines come, but for its number: in no frame does the number end with `…` or has the chip a bar, the right text never starts with `Filtering`, and the item `Stop Filtering` stays grey.
- **AC-13**: A chip that was stopped with `Stop Filtering` before it had looked at every line stays stopped while lines come, and shows `(stopped)`. `Continue Filtering` lets it scan them too.

`Follow`:

- **AC-14**: The menu `Go` has the items `Go to Line…` and `Follow`, in this order. `Follow` and Cmd-Shift-F switch `Follow` on, and off again. The item has a checkmark while it is on. It is off in a new window.
- **AC-15**: Cmd-Shift-F works while a pane, the filter field or the find field has the keys, and the keys stay where they are. Without a log, or while a dialog of the app is open, key and item do nothing.
- **AC-16**: While `Follow` is on, the status bar shows `Following`, in an element of its own between the left and the right text, and `MainView::follows` is `true`. While it is off, that element is not there.
- **AC-17**: Switching it on puts every pane on screen at its end. Sideways positions and selections stay.
- **AC-18**: While it is on, every pane on screen is at its end in every frame that is drawn after its lines changed: the upper pane at the last line of the log, the lower pane at the last line that passes. The same holds after the window was resized, the find bar came or went, the lower pane came on screen, the mode was switched, and chips were added, switched or removed.
- **AC-19**: `Follow` goes off when the user takes a pane on screen away from its end: by the wheel, by Up, Page Up, Home or Cmd-Up, by a drag of the scrollbar or of a selection, by `Go to Line`, by a hit of the find bar, or by a click in one pane that moves the other. The pane that was not moved stays where it is, and from then on lines that come move nothing.
- **AC-20**: Nothing else switches it off: scrolling sideways, selecting and copying at the end, End, Page Down, a click on a line that moves no pane, typing in a field, and whatever comes from the file.
- **AC-21**: `Follow` works for every log, also one that does not grow: with a generated log and a chip that scans, the lower pane is at its last line in every frame.
- **AC-22**: `Follow` stays on when another file is opened, and that file is shown at its end, also while it is being indexed. Everything else of AC-37 of spec M3-2 and AC-33 of spec M4-2 holds.

Files that change in other ways:

- **AC-23**: When the file is loaded again, after it was cut, rewritten or replaced, the window shows the same as a fresh window, once it has come to rest. Chips, mode, find bar and `Follow` are as before, and so is the border between the panes.
- **AC-24**: After a load every pane is at its first line and at column 0, or at its end if `Follow` is on, and nothing is selected. Nothing of the earlier file is on screen then, and the numbers of the chips start anew.
- **AC-25**: A load takes no keys: they stay in a pane, in the filter field with its text, in the find field with its text, or in `Go to Line`, which stays open. A search that runs is stopped, and the notice of the find bar goes.
- **AC-26**: When the file is not at its path, the right text tells so, in place of everything else it would show:

  | `Following::status()` | Right text |
  | --- | --- |
  | `Missing` | `File is gone` |
  | `NotAFile` | `Not a file any more` |
  | `Utf16` | `New file is UTF-16` |
  | `Unreadable(PermissionDenied)` | `New file: no permission` |
  | `Unreadable` with another kind | `New file cannot be read` |

  The lines stay on screen and can be scrolled, filtered, searched and copied. What is still appended to the file shows as before. With `Followed` again, the right text is as in AC-6.
- **AC-27**: A rotation shows like this, with `Follow` off: `table.log` is renamed to `table.log.1`: `6 lines`, `File is gone`. `late\n` is appended through the handle of the writer: `7 lines`. A new `table.log` with `first\n` is written: `1 line`, its line on screen, and the right text is `6 bytes`.
- **AC-28**: With the file of the table, `Following` and each right text of AC-26, in a window 480 pixels wide, the three texts of the status bar are inside the window and none overlaps another.
- **AC-29**: Nothing crashes, whatever is done to the file: while a thread appends to it, cuts it, writes over its start, renames another file over it, deletes it and writes it anew, 200 steps at random, the window takes keys and clicks that scroll, select, copy, add and remove chips, search and go to lines. The last step leaves a file at the path. Afterwards, once the window has come to rest, it shows the same as a fresh window. A dialog `Cannot copy` may have come meanwhile.

Other files and the end:

- **AC-30**: When another file is opened, the earlier one is watched no longer: what is appended to it changes nothing on screen, and it is closed soon. The same holds when the window is closed.

The find bar:

- **AC-31**: Hits in lines that came are colored as all others, and a search that starts after they came finds them: with `late` typed after `ERROR late\n` came, the current hit is `7:6..10`.
- **AC-32**: `Not found so far` comes only while the file has not been indexed to its end once, or a chip that is on has not looked at every line. Lines that came since do not bring it back, once the chips have them.
- **AC-33**: A search among shown lines covers what the chips found: when every chip that is on has looked at every line, its notice is `Not found` and never `Not found so far`, also when the pane does not show their last result yet. So a text typed right after a chip that matches nothing shows its final number gives `Not found`.

## Test plan

All tests are headless, in new modules of the one binary `crates/skylog/tests/suite`, with names that start with `follow_`. Existing tests stay as they are. They never call `app::watch_files`, and so run as before.

- **Watching in tests**: `app::watch_files` right after `app::init`, with events and a poll of 10 ms. The file is followed on real threads in real time, while the clock of the tests is simulated: wait as the helpers of `filter_ui.rs` do.
- **Writing**: through one handle that stays open in append mode, without sync, as in spec M5-1. Cuts, rewrites in place and renames as in spec M5-2.
- **Waiting**: for the left text, the numbers of the chips or the rows. A look at the file may come between two writes of a test: assert what is on screen only after waiting for it.
- **At rest**: `Ui::settle` comes back only when nothing is due. With a watched file that must be so soon after the last write. A test that has a writer thread stops it first.
- **The fresh window**: a second window in the same test, on the same path. Chips are added to it as to the first. Compare the texts, the numbers, and the rows of each pane at its first line, at its end and at one place between.
- **In every frame**: as the tests of AC-33 of spec M3-2 do, drawing frames in a loop and looking at each.
- **Handles**: as `handles` in `crates/skylog-core/tests/follow_end.rs`. An entry of `/dev/fd` that cannot be read is no file: the kqueue of a watcher is one. `is_open` of `files.rs` gives up on such an entry.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | headless | Open the table file without `watch_files`, append, wait a second of real time: `6 lines`. Cut it to 0 with a chip on: `0 (incomplete)`, as today |
| AC-2 | headless | A file opened before the call and one after. Two windows. A generated log |
| AC-3 | headless | The example. Then 200 lines, one at a time |
| AC-4 | headless | The example. A last line that comes in 20 pieces |
| AC-5 | headless | The example, with a selection of some words and scrolled sideways. Split, with the lower pane scrolled. The keys in a pane, and in the filter field |
| AC-6 | headless | The table file: the size after each of 5 appends. The huge file of spec M1-2: `Indexing` while it is indexed. A file of 20,000 lines with a writer: no frame has `Indexing` after the first size was shown |
| AC-7 | headless | After appends, with and without chips, split and in place: `Ui::settle` comes back, and 30 more frames change nothing |
| AC-8 | headless | A writer thread that appends 100 lines every millisecond, and stops before 20 MB. Each action, and what it does, while it runs |
| AC-9 | headless | The example, split and in place |
| AC-10 | headless | The example. Then a text include `full`, which the line matches before and after |
| AC-11 | headless | Each of them. A file of 2,000 lines of `keep_drop`, 2,000 more appended in pieces of 1 to 300 lines, some pieces without a line ending. Up to four chips |
| AC-12 | headless | Two chips, 200 appends, frames drawn in a loop meanwhile. The menu item in each frame |
| AC-13 | headless | The endless scan cannot be appended to: use the huge file, which never ends, or a file of some MB stopped as the tests of spec M3-4 do |
| AC-14 | headless | Names and order. The checkmark after each switch. A new window |
| AC-15 | headless | Each of the three. Without a log. With `Go to Line` open |
| AC-16 | headless | `main_view::STATUS_FOLLOW`, its text, and where it is between the two others |
| AC-17 | headless | Split, both panes scrolled up and sideways, a selection in each. In place |
| AC-18 | headless | A writer, frames in a loop: the position of each pane against its end, in each frame. Then each of the other changes |
| AC-19 | headless | Each of them, each from `Follow` on. The other pane after it, and 100 lines more |
| AC-20 | headless | Each of them, with a writer |
| AC-21 | headless | The endless scan, 300 frames |
| AC-22 | headless | A second file of 10,000 lines, and the huge file |
| AC-23 | headless | A cut to the middle of a line, a cut to 0 and lines appended, a first byte written over, another file renamed over the path. Two chips, split and in place. The border dragged before |
| AC-24 | headless | Scrolled down and sideways with a selection before. `Follow` on and off. The other file has no line of the first |
| AC-25 | headless | Each of the four places of the keys. A search that never ends cannot run on a file: use the huge file and a text that is not in it |
| AC-26 | headless | Every row: after a delete, then a folder, a UTF-16 file, a file with the mode `000`. Unit for the last row: `status::file_status`. Scroll, a chip, a search and Cmd-C while `File is gone`. Appends through the handle |
| AC-27 | headless | The steps in a row |
| AC-28 | headless | The bounds of the three elements |
| AC-29 | headless | With the panic watch that the core tests use, or the like. Split and in place. A guard of 60 seconds of real time on each wait |
| AC-30 | headless | Two files. Appends to the first after the second is on screen, then a second of real time. The handles of the first. A window that is closed |
| AC-31 | headless | The example. Hits in 20 lines that came, on screen |
| AC-32 | headless | The huge file: `Not found so far`. A file of 2,000 lines with a chip: `Not found` after 100 lines came and the chip shows its number |
| AC-33 | headless | 50 times: a new chip that matches nothing, wait for its number without `…`, then the text at once |

No test writes more than 20 MB. No test has a timing limit.

## Constraints and notes

Interface, so that tests and code agree:

```rust
// app.rs
actions!(skylog, [/* ... */ Follow]);

/// Files that are opened from now on are watched, with these options.
/// Without it a file is taken as it is when it is opened.
pub fn watch_files(options: FollowOptions, cx: &mut App);

// main_view.rs
/// The element around `Following` in the status bar. There while `Follow`
/// is on.
pub const STATUS_FOLLOW: &str = "status-follow";

impl MainView {
    /// Whether `Follow` is on.
    pub fn follows(&self) -> bool;
}

// status.rs
/// The right text for a file that is not at its path: AC-26. `None` for
/// `Status::Followed`.
pub fn file_status(status: Status) -> Option<&'static str>;
```

- The key: `cmd-shift-f`. Check that the text fields of gpui-kit pass it on to the window, as they do Cmd-F.
- Why watching is switched on by a call: 25 tests of earlier specs cut the file under the app and look at what cannot be read then: `(incomplete)`, `Cannot copy`, `Some lines can no longer be read`. A watched file is loaded again instead. Those states still come for a watched file, between a cut and the next look and when a read fails, so their tests stay, on files that are not watched.
- A file that is not watched may be opened as today, or followed with options that never look again, if every test of today passes. One way for both is better.
- `skylog-core` tells of changes by a callback, on a thread of its own. It must wake the window without a frame that asks: when nothing changes, nothing is drawn. No crate is needed for that: a waker of `std` does it, as `log_view.rs` already polls by hand. If a wake from another thread does not reach the executor of the tests, say so.
- At most one snapshot is shown per frame, however often the callback comes.
- Scans go on with `Scan::file_after` from the result cut to `complete_lines()` of the snapshot it was made on, and `combine_after` likewise, as spec M5-1 says. A snapshot can have new bytes without a new line. Nothing found is carried over a load: `generation()` tells.
- `Following::error()`, a read that failed, shows as the right text `File can no longer be read`, and the lines stay. No test reaches it.
- `LogView` stays plain gpui and knows nothing about files. `skylog-core` may change where this needs it. What is public there stays, and its tests stay as they are.
- The keys of today keep their meaning. `--bench` works as before.
- No new dependency.

Checked in review and not by tests:

- The UI thread never waits for the file, a scan or a long computation. It calls `snapshot`, `progress`, `status` and `error` of `Following`, never `check`.
- While nothing is written and nothing scans, no frame is drawn and no timer of the app runs.
- A chip that has looked at every line and then scans what came shows `…`, its bar and `Filtering` only if that takes longer than 0.2 s by the clock of the executor. The menus are not set anew for each append.
- An append costs what is new: the scans read only the new lines and the last line, `combine_after` looks only at them, and nothing is copied that grows with the log.
- Snapshots, scans and results of an earlier load are dropped when a load is shown, so that its file is closed.

When the code is finished:

- Run `cargo bench -p skylog --bench scroll` against a baseline saved before the change. No bench may get more than 20 % slower.
- Look at the running app through the `driver` feature, with a copy of the 8 GB file of the benches, never the file itself, and a shell loop that appends to it. Screenshots in light and dark mode: `Following` with lines that come, split with two chips, each right text of AC-26 that a shell can cause, and the smallest window.
- With that file, `Follow` on, two chips, and 10,000 lines appended per second for 30 seconds: layout and paint of both panes per frame, as in PLAN.md for M3. 99 % of the frames within 8.3 ms. And the CPU of the app while nothing is written, which must be about nothing.
- Rotate that copy by hand: rename it, write a new one. And cut it to nothing while it is being indexed.

Give the numbers in the final answer, and say so if the app could not be started.

Then update the docs:

- README.md: a section about following: what shows by itself, `Follow` and what switches it off, what happens when the file is rotated or gone. The key.
- PLAN.md: the numbers. The row of M5: that it is done with this spec. "Limits in v0.1": that watching cannot be switched off.
- AGENTS.md, "Tests": that tests watch files only after `app::watch_files`.

## Open questions

None.
