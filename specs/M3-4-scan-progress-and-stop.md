---
id: M3-4
title: Show how far the chips have scanned, and stop and continue them
status: implemented   # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/3
---

## Problem

A chip that scans shows `1,234…` and nothing else: not how far it is, and not how long it may still take. On a file that is not in the cache, or with a slow regex, that can be minutes. The only way to stop a scan is to remove its chip, and then the lines it found are gone too. A chip that is switched off goes on scanning, unseen.

## Goal

Each chip that scans shows how far it is, and the status bar tells it for all of them. Cmd-. stops the scans and keeps what they found, and continues them later. A chip that is switched off does not scan.

This is spec 4 of 5 for milestone M3.

## Non-goals

- Coloring what a chip matches, and marking in the upper pane the lines that pass: spec 5 of M3.
- A button that stops one chip, a button in the status bar, and Escape as a way to stop.
- Stopping the indexing of a file.
- The time a scan still takes, and its speed.
- Progress in the title of the window or in the Dock.
- Keeping stopped chips for the next start: M7. Following a file that grows: M5.
- The memory of 227 to 235 MB with two chips on the 8 GB file, and the scan of `INFO` that is slower than PLAN.md says. Both were measured in the run of spec M3-3 and get a task of their own.
- The minor findings of the review of spec M3-3, and more than one window.

## Acceptance criteria

A chip **scans** while it is on, is not stopped, and its number has `…` as AC-15 of spec M3-2 says: not all lines of the log have been looked at for it, also because the file is still being indexed. The **part** of a chip is how much of the log has been looked at for it, from 0 to 100. For a file it is counted in bytes: those before the first line not looked at, of the size of the file. For a generated log it is counted in lines. The **shown lines** are as in spec M3-2. The **item** is the third item of the menu `Filter`.

Progress in a chip:

- **AC-1**: A chip that scans has a bar, the element `PROGRESS` within the chip, with the part of the chip as its value.
- **AC-2**: The bar lies inside the chip, along its bottom edge. It is as wide as the chip, to 2 pixels, and at most 4 pixels high. The chip is as high as a chip without a bar. The accessible label of the bar is `Scan progress`.
- **AC-3**: While a chip scans one log, the value of its bar never gets less. Its number is as today: `1,234…`.
- **AC-4**: A chip has no bar when all lines have been looked at for it, when it is off, and when it shows `(incomplete)`.

The status bar:

- **AC-5**: While no file is being indexed and at least one chip scans, the right text is `Filtering 42%`: the least part of the chips that scan, rounded down. So `Filtering 99%` is the most.
- **AC-6**: While a file is being indexed, the right text is `Indexing 42%` as today, also with chips that scan. When nothing is indexed, no chip scans and no chip that is on is stopped, it is as today: the size of the file, why indexing failed, or nothing for a generated log. The left text is as today in all cases.

Stopping:

- **AC-7**: The menu `Filter` has a third item, after `Filter in Place`. Cmd-. does what the item does.

  | In the window | The item | Is grey |
  | --- | --- | --- |
  | At least one chip scans | `Stop Filtering` | no |
  | No chip scans, and a chip that is on is stopped | `Continue Filtering` | no |
  | Anything else, also no log | `Stop Filtering` | yes |

  While the item is grey, the item and Cmd-. do nothing.
- **AC-8**: `Stop Filtering` makes every chip that scans **stopped**. A stopped chip that is on shows ` (stopped)` after its number in place of `…`, such as `1,234 (stopped)`, and keeps its bar. From the first frame after the stop on, its number and the value of its bar stay as they are.
- **AC-9**: The lines that were shown at the stop stay shown, and from the first frame after the stop on, no line is added. The left text of the status bar counts them. `No matching lines` is not shown while a chip that is on is stopped.
- **AC-10**: While no file is being indexed, no chip scans and a chip that is on is stopped, the right text is `Filtering stopped`.
- **AC-11**: When chips are stopped while the file is still being indexed, indexing goes on: `Indexing 42%` and the lines of the whole log go on counting, and the stopped chips do not look at the lines found since.
- **AC-12**: The item and Cmd-. work while a pane has the keys, and while the filter field has them: the field keeps the keys and its text. While a dialog of the app is open, they do nothing.
- **AC-13**: With stopped chips everything else works as while a scan runs: scrolling, selecting and copying, a press in one pane that moves the other, the switch between split and in place, and Cmd-L, with `is not filtered yet` in place for a line after the stop.

Continuing:

- **AC-14**: `Continue Filtering` makes every stopped chip, on or off, not stopped any more. Those that are on scan again from where they stopped: the number does not get less, the value of the bar does not get less, the shown lines stay, and new ones are added only after the last one.
- **AC-15**: Stopping and continuing any number of times ends with the same number on each chip, the same shown lines and the same status bar as a scan that was never stopped.

What a stopped chip keeps:

- **AC-16**: A stopped chip stays stopped when it is switched off and on again, when the window is switched between split and in place, and when other chips are added, switched, changed or removed. While it is off it has no number and no bar. On again, it has the number and the bar it had.
- **AC-17**: A chip that is added while others are stopped scans at once. The others stay stopped, and the item is `Stop Filtering` until the new chip has ended.
- **AC-18**: After a chip was changed as in AC-24 of spec M3-2, it is not stopped, and it ends with the number of a scan that was never stopped.
- **AC-19**: When another file is opened, no chip is stopped: all chips that are on scan the new log, as AC-37 of spec M3-2 says.
- **AC-20**: A stopped chip is removed as any other. When the last stopped chip is gone, the item and the right text are as AC-7 and AC-6 say.

A chip that is switched off:

- **AC-21**: A chip that is switched off while it scans does not scan any more: it does not count for `Filtering 42%` or for the item, and `Stop Filtering` does not make it stopped. If it was the only chip that scanned, the item is grey, and the right text is as today.
- **AC-22**: Switched on again, it scans from where it was: its number and the value of its bar are never less than they were when it was switched off, and it ends as a scan that was never interrupted.
- **AC-23**: A chip for which all lines were looked at switches as today: on again, it shows its number without `…` in the first frame, and has no bar.

The rest:

- **AC-24**: All of this holds for a file and for a generated log (`--lines`), split and in place.
- **AC-25**: A chip that shows `(incomplete)`, as in AC-36 of spec M3-2, does not scan and is not stopped: stopping and continuing change nothing about it, and it does not count for the item or the right text.
- **AC-26**: When the system changes between light and dark, the bars, the stopped chips, the item and the right text stay as they are.

## Test plan

All tests are headless, in new modules of the one binary `crates/skylog/tests/suite`. Existing tests stay as they are, with one exception: `ac13_the_status_bar_counts_shown_and_all_lines` in `filter_lines.rs` reads the right text while its chip may still scan, which now may be `Filtering 0%`. It gets a `wait_until_scanned` before it reads the right text. Nothing else in it changes.

How to see things, tried with a throwaway test on gpui-kit 1.0.0:

- **The bar**: `window.within((CHIP, n)).find(PROGRESS)`, with `n` as `usize`. `numeric_value()` is the value from 0 to 100, `bounds()` and `label()` the rest. That there is none: `find_all(PROGRESS)` is empty.
- **The item**: `name` and `disabled` of `OwnedMenuItem::Action` in `App::get_menus`, the third of the menu `Filter`. `menu_item` in `filter_ui.rs` gives its action, which a test dispatches also while it is grey.
- **The key**: `window.press("cmd-.", cx)` reaches the window while a pane has the keys, and while the filter field has them.
- **Stopped**: the text of `COUNT` in the chip ends with ` (stopped)`.

Scans that are long enough:

- **Never ends**: the endless scan of `filter_ui.rs`. Its part stays 0, to 0.001.
- **Ends, but not at once**: a generated log, and a chip that every line matches. Then the number of the chip is the number of lines looked at, and the value of the bar is that number of the lines of the log, times 100, to 0.01. Choose the lines by trying, so that the scan takes seconds in a debug build. Press Cmd-. in the frame after the chip was added, and assert that the stopped chip has a number above 0 and below the lines of the log: a test must fail, and not pass empty, if the scan was too fast for it.
- **A file that is still indexed**: the huge file of spec M3-2. The part of a chip that has looked at its first 300 lines is below 1.

Files, waiting and the rest are as in the test plans of specs M3-2 and M3-3.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | headless | The generated log, stopped: the value against the number. The endless scan. Two chips with a bar each |
| AC-2 | headless | The bounds against those of the chip. The height of the chip with a bar and when its scan has ended. The label |
| AC-3 | headless | The generated log: the value in 20 frames in a row, and the number ends with `…` |
| AC-4 | headless | A scan that has ended. The endless scan with the chip switched off. A file cut as for AC-36 of spec M3-2 |
| AC-5 | headless | The endless scan: `Filtering 0%`. The generated log with one chip stopped half-way and continued: the percent is the value of the bar, rounded down. Two chips, one added later: the percent of the later one. Unit: `status::filtering` for 0 of 0, 1 of 3, 2 of 3, `u64::MAX - 1` of `u64::MAX`, 5 of 3 |
| AC-6 | headless | The huge file with a chip: `Indexing`. A small file after its scan: the size. The left text with a scan running, stopped and ended |
| AC-7 | headless | Every row, the name and `disabled`. The place of the item. Grey: the action and the key change nothing, with a log without chips and without a log |
| AC-8 | headless | The endless scan and the generated log. Number and value in 30 frames after the stop. Two chips that scan: both stopped. By the item and by the key |
| AC-9 | headless | The generated log: the shown lines and the left text in 30 frames after the stop. A chip that matches nothing, stopped: no `No matching lines` |
| AC-10 | headless | After a stop. With the stopped chip switched off: as today |
| AC-11 | headless | The huge file with the chip `first`: stop, then the right text starts with `Indexing`, and the chip keeps its number |
| AC-12 | headless | From each pane. From the field with text in it. With `Go to Line` open: the chip still scans |
| AC-13 | headless | The generated log stopped half-way: Page Down and End in the lower pane, Cmd-A with Cmd-C there, a press in each pane, Cmd-Option-S, and Cmd-L in place to a line after the stop |
| AC-14 | headless | The generated log: numbers and values before and after. The shown lines before are the first of those after. A stopped chip that is off: on after continuing, it scans |
| AC-15 | headless | The generated log, stopped and continued three times, against the same log and chip never stopped: the number, the shown lines from a random place, both texts of the status bar |
| AC-16 | headless | Each of them. The number and the value before and after |
| AC-17 | headless | The endless scan stopped, a second chip added: the names of the item, and the first chip keeps its number |
| AC-18 | headless | A stopped chip changed to another text, and to the same text as exclude |
| AC-19 | headless | The endless scan stopped, then a small file: the numbers of that file without `(stopped)` |
| AC-20 | headless | One stopped chip removed. Two stopped chips, one removed: still `Continue Filtering` |
| AC-21 | headless | The endless scan with one chip, switched off: the item, the right text. With two chips, one off: stop, then the off one on: it scans |
| AC-22 | headless | The generated log: the number at the switch, the first number after, and the end against a scan never interrupted |
| AC-23 | headless | A small file, the chip switched off and on: the number in the first frame |
| AC-24 | headless | AC-8, AC-14 and AC-15 once in place, with `Ui::start`, and once split. A file: the huge file for AC-8 and AC-14 |
| AC-25 | headless | The file cut as for AC-36 of spec M3-2: the item is grey, the number stays after the key was pressed twice |
| AC-26 | headless | `Theme::change` in both directions, with one chip that scans and one that is stopped |

No test writes more than 20 MB. No test has a timing limit.

## Constraints and notes

Interface, so that tests and code agree:

```rust
// filter_bar.rs
/// Within a chip: the bar of a chip that scans or is stopped.
pub const PROGRESS: &str = "progress";

// status.rs
/// How far the chips are, rounded down: `Filtering 42%`. `done` of `total`,
/// in any unit. 0 of 0 is `Filtering 0%`, and more than `total` is
/// `Filtering 100%`.
pub fn filtering(done: u64, total: u64) -> String;
/// `Filtering stopped`
pub const FILTERING_STOPPED: &str = "Filtering stopped";
```

- The bar may be the `Progress` of gpui-kit, in the color of the chip. Its `numeric_value` is what tests read.
- A grey item is `MenuItem::disabled`. A key still reaches the window while its item is grey, so the window has to ignore it then.
- `skylog-core` may change where this needs it: today the scan of a generated log (`Scan::lines`) always starts at the first line, and continuing needs one that starts later. What is public today stays, and its tests stay as they are.
- The keys of today keep their meaning, in the log and in text fields.
- `--bench` works as before.

Checked in review and not by tests:

- A chip that is stopped or off has no running `Scan`. Its work on the pool ends soon after the stop, not after the rest of the file was read.
- The UI thread never waits for a scan to stop, for a file or for a long computation.
- Continuing, and switching a chip on again, look only at lines not looked at before.
- When no chip scans and nothing is indexed, nothing goes on running or redrawing, also with chips that are stopped or off.
- The part of a file is counted in bytes, without reading the file for it.
- Bars and the right text change at most once per frame.

When the code is finished:

- Run `cargo bench -p skylog --bench scroll` and `cargo bench -p skylog-core --bench filter` against baselines saved before the change (see AGENTS.md). No bench may get more than 20 % slower.
- Look at the running app through the `driver` feature, with the 8 GB file of the benches, and take screenshots in light and dark mode (its command `appearance`): two chips stopped half-way with their bars and `Filtering stopped`, a chip that scans with `Filtering` and a percent, the same chips after continuing to the end, and in place. Check that a bar can be seen on a chip of every color, that it can be told from the border of the chip, and that the text of a chip is not covered.
- With that file and the chips include `INFO` and exclude `took 4\d{3}ms` as regex: how long after Cmd-. the process is idle again (under 100 ms), and `draw_time` of both panes together while the chips scan with their bars. No frame may take more than 8.3 ms. Then memory (`footprint -p PID`) against the same on `main`: it may not be more.

Give the numbers in the final answer, and say so if the app could not be started.

Then update the docs:

- README.md: the bar in a chip, `Filtering 42%`, Cmd-. with `Stop Filtering` and `Continue Filtering`, and that a chip that is off does not scan.
- PLAN.md: in the row of M3, that progress and cancel are done with this spec.

No new dependencies.

## Open questions

None.
