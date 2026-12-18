---
id: M3-2
title: Filter the log with chips
status: implemented  # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/3
---

## Problem

`skylog-core` can find the lines that match a pattern, but the app does not use it. A person who looks at a huge log has to scroll past everything that does not matter.

## Goal

A bar above the log takes texts and regular expressions as chips. Each chip includes or excludes lines, and can be switched off, changed and removed. The log shows only the lines that pass, with their own line numbers, and the window never waits for a scan.

This is spec 2 of 5 for milestone M3. Until the split pane comes, the one pane is filtered in place.

## Non-goals

- The split pane: spec 3 of M3. The hotkey for filtering in place, a progress display, and a way to cancel a scan other than removing its chip: spec 4 of M3.
- Coloring what a chip matches in the log: a spec of its own after those, because it needs the places of matches in a line. Here a color is only on the chip.
- Choosing the color of a chip, changing the order of chips, removing all at once, undo.
- Changing a chip with the keyboard alone.
- Filtering while typing. A chip is made with Enter or a button.
- Saving chips for the next start: M7. Find: M4. Following a file that grows: M5.
- A tab in the field: the field of gpui-kit drops tabs. The regex `\t` finds them.

## Acceptance criteria

Line numbers are those on screen, counted from 1. **On** and **off** are the two states of a chip. The **shown lines** are the lines in the log pane.

The bar:

- **AC-1**: With a log on screen, also one without lines, there is a bar above it with a text field with the label `Filter`, the toggles `Regex` and `Match case`, both off, and the buttons `Include` and `Exclude`. Without a log there is no bar.
- **AC-2**: Cmd-Option-F, and the item `Add Filter` in a new menu `Filter` between `Edit` and `Go`, give the keys to the field: what is typed appears in it without a click. Without a log, or while a dialog of the app is open, they do nothing.
- **AC-3**: Enter in the field and the button `Include` add a chip that includes. Shift-Enter and the button `Exclude` add a chip that excludes. The chip is the last one, is on, and has the text of the field as it is, spaces included, and the state of both toggles.
- **AC-4**: After a chip was added in any of these ways, the field is empty and has the keys, and both toggles are as they were.
- **AC-5**: With an empty field, none of these ways does anything. A text of one space makes a chip.
- **AC-6**: A regex that cannot be used adds no chip. The text stays in the field, and the bar shows `Invalid regex: ` with the reason that `PatternError` gives, such as `Invalid regex: unclosed group` for `(`. The message goes away when the text or a toggle changes. The same text with `Regex` off makes a chip.
- **AC-7**: If there is a chip already with the same text, the same toggles and the same kind (include or exclude), no second one is added. That chip is on afterwards, and the field is emptied as in AC-4.
- **AC-8**: Escape in the field empties it, takes a message away, and gives the keys to the log.
- **AC-9**: Line breaks at the end of a pasted text are left out: `ERROR disk`, copied together with its line break, pasted and added, finds the line `ERROR disk`.

Which lines are shown, once every chip that is on has looked at the whole log:

- **AC-10**: The shown lines are those that match at least one include chip, without those that match any exclude chip. Without include chips, they are all lines without the excluded ones. Chips that are off do not count, and if none is on, all lines are shown. A text matches in any case unless `Match case` is on, and no character in it is special unless `Regex` is on. For this file:

  | Number | Line |
  | --- | --- |
  | 1 | `INFO start` |
  | 2 | `ERROR disk a.b` |
  | 3 | `DEBUG axb` |
  | 4 | `WARN slow ERROR` |
  | 5 | `INFO error disk` |
  | 6 | `DEBUG idle` |

  | Chips | Shown lines |
  | --- | --- |
  | include `error` | 2, 4, 5 |
  | include `ERROR`, match case | 2, 4 |
  | include `a.b` | 2 |
  | include `a.b`, regex | 2, 3 |
  | include `^error`, regex | 2 |
  | include `error`, include `debug` | 2, 3, 4, 5, 6 |
  | include `error`, exclude `disk` | 4 |
  | exclude `debug` | 1, 2, 4, 5 |
  | exclude `debug`, exclude `disk` | 1, 4 |
  | include `error` off, exclude `debug` | 1, 2, 4, 5 |
  | include `error` off | 1 to 6 |
  | include `nothing` | none |

- **AC-11**: Each shown line has its number in the whole log, and the numbers take as much room as without chips: the text does not move sideways when chips change, and neither does the sideways position.
- **AC-12**: The log on screen is the same `LogView` whatever happens to the chips. Scrolling, its keys, the scrollbars and selecting work on the shown lines. Cmd-A and Cmd-C copy only shown lines.
- **AC-13**: With at least one chip on, the left text of the status bar is `1,234 of 64,000,000 lines`: the shown lines, and the lines of the whole log found so far. For a log of one line it is `0 of 1 line` or `1 of 1 line`. With no chip on it is as today. The right text does not change.
- **AC-14**: If no line is shown, the log has lines, indexing has ended, and every chip that is on has looked at all lines, the window shows `No matching lines`. Otherwise it does not.

The chips:

- **AC-15**: A chip that is on shows how many lines of the log match it, whatever the other chips do: `1,234`. While not all lines of the log have been looked at, also because the file is still being indexed, it is the number found so far with `…` after it: `1,234…`. A chip that is off shows no number.
- **AC-16**: A click on a chip switches it off or on.
- **AC-17**: Switching a chip off and on again does not scan again: if the file was cut to 0 bytes after the chip had looked at all lines, the chip shows the same number afterwards, the same lines are shown by number, and so does the status bar.
- **AC-18**: Each chip has a button that removes it. A removed chip no longer counts for the shown lines.
- **AC-19**: After a click on a chip or on its remove button, the keys go to where they went before: if that was the log, Down scrolls it without another click.
- **AC-20**: The accessible label of a chip tells what it does, in this form: `Include error`, `Include error, match case`, `Exclude regex a.b`, `Exclude regex a.b, match case`.
- **AC-21**: Eight chips have eight different colors. A chip keeps its color when it is switched or changed, or when other chips are removed. A new chip gets a color that no other chip has, as long as there is one.
- **AC-22**: With 50 chips, the log still has at least half the height of the window, and every chip can be reached by scrolling the bar.

Changing a chip:

- **AC-23**: A double-click on a chip puts its text in the field, in place of what was there, sets both toggles as the chip has them, and gives the keys to the field. The chip stays where it is and goes on filtering, and is on or off as it was before the double-click.
- **AC-24**: Then Enter or `Include`, and Shift-Enter or `Exclude`, change this chip instead of adding one: it has the text, the toggles and the kind given now, the same place among the chips and the same color, and is on.
- **AC-25**: Escape ends the change without changing the chip. After a change was made or ended, the field is empty, both toggles are as they were before the double-click, and the next Enter adds a chip again.
- **AC-26**: A regex that cannot be used is refused as in AC-6. The chip stays as it was, and the change goes on.
- **AC-27**: If the chip would become equal to another one as in AC-7, it is removed, and the other one is on.
- **AC-28**: Removing the chip that is being changed ends the change as Escape does, but leaves the keys where they are. A double-click on another chip changes that one instead, without changing the first.

Where the log is after the chips changed:

- **AC-29**: The **fixed line** keeps its height on screen, to 1 pixel. It is the first line of the selection if that line is at least partly visible, or else the top line, which may be partly above the log. If it is not among the shown lines, the first shown line after it takes its place. If there is none, or scrolling does not go that far, the log is as near to it as scrolling goes.
- **AC-30**: The fixed line and its height stay the same for all further changes of chips, until the log is scrolled, something is selected, or another log is shown. So a chip switched off and on again, or added and removed again, puts the log back exactly where it was.
- **AC-31**: This holds at the end of a scan as if its result had been there at once, if the log was not scrolled and nothing was selected meanwhile. After it was scrolled during a scan, lines found later do not move it.
- **AC-32**: When the chips that are on change, a selection within one line stays on that line if the line is shown, and Cmd-C copies the same text as before. If the line is not shown, or the selection covers more than one line, nothing is selected any more. While a scan runs, a line counts as not shown only once every chip that is on has looked at it. Lines found later never change a selection.

While a scan runs:

- **AC-33**: Lines are shown before the scan ends, in the order of the log, and new ones are added only after the last one. Every line shown passes the chips as AC-10 says.
- **AC-34**: The window works during a scan that takes more than minutes: the log scrolls, and chips can be added, switched, changed and removed. After the last chip is removed or switched off, all lines are shown.
- **AC-35**: Chips work while the file is still being indexed: matching lines among those found so far are shown. When indexing has ended, the shown lines and the numbers on the chips are the same as if the chips had been added then.
- **AC-36**: If a line can no longer be read, the scan ends: the chip shows ` (incomplete)` after its number instead of `…`, such as `0 (incomplete)`, and only lines before the one that could not be read are shown. Nothing panics, and `No matching lines` is not shown.

Other logs and lines:

- **AC-37**: When another file is opened, all chips stay, on or off as they were, and filter the new log from its first line. Numbers, shown lines and the status bar are those of the new log. A chip that was off filters it once it is switched on. The keys go to the log, as today.
- **AC-38**: With chips on, also while they scan, opening another file closes the earlier one soon, not after the rest of it was read.
- **AC-39**: A file that cannot be opened changes nothing about the chips and the shown lines.
- **AC-40**: Chips filter a generated log (`--lines`) too.
- **AC-41**: Cmd-L takes the number of the line in the whole log, and shows and selects that line as in spec M2-4. If the line exists but is not shown, the dialog stays open with one of these messages. All other messages are as today, and count all lines of the log.

  | The line | Message, for line 1,200 |
  | --- | --- |
  | was looked at by every chip that is on, and does not pass | `Line 1,200 is hidden by the filters.` |
  | was not yet looked at by every chip that is on | `Line 1,200 is not filtered yet.` |

- **AC-42**: When the system changes between light and dark, the bar takes the colors of the theme, and chips, shown lines, typed text and a change that was started stay as they are.

## Test plan

All tests are headless, in new modules of the one binary `crates/skylog/tests/suite`. Existing tests stay as they are, with one exception, needed because there is now a second text field: the helper `field` in `go_to_line.rs` takes the first element with the role `TextInput`. It has to take the one with the label `Line`. Tried: with a field, a toggle, a button and a chip above the log and that one change, all 216 tests of today pass.

How to see things, tried with a throwaway test on gpui-kit 1.0.0:

- **The field**: `window.find(FIELD)` has role, label, value and focus. `window.input` types, `window.press("shift-enter", cx)` works. Pasting: put a text on the clipboard and press Cmd-V.
- **Toggles and chips**: `checked()` of the snapshot is on or off, `label()` the accessible label. `window.within((CHIP, n)).find(SWITCH)`.
- **The number of a chip**, messages and the status bar: `gpui_kit::base::test_support::texts(window)` after `render_frame`, with the element ids around each text in `path()`. It reports only texts drawn with a component such as `Label`.
- **A double-click**: `double_click` sends two clicks, with the click counts 1 and 2, as macOS does.
- **Numbers of rows**: `row.number.text` in `LogView::frame`. `Row::line`, `LogView::position`, `viewport` and `selection` count the shown lines from 0.
- **The height of a line**: `row.top` in the frame, less `frame.bounds.top()`. The bar itself can get higher when a chip is added, so heights are measured from the top of the log.

**The endless scan.** A generated log of `u64::MAX` lines opens, and a scan of it never ends. With the text `INFO`, about 3 of 8 lines match. The test removes its chips or closes the window at the end. Compare only the first shown lines with `SyntheticLog::line`.

**Waiting.** As in spec M2-1: async tests with `wait_for`, a limit of 600 seconds of test time, and 1 ms of real sleep in the condition. Never assert that a scan of a file is still running.

**The huge file** of spec M1-2 is for indexing that does not end. Its line 301 is a gap of 1 GiB and must never be drawn: use it only with an include chip such as `first`, which shows lines 1 to 300, add the chip before scrolling, and do not remove it or switch it off while lines near 301 could be drawn.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | headless | Without a log, with a file, with an empty file, with a generated log |
| AC-2 | headless | Both ways. Without a log, and with `Go to Line` open |
| AC-3 | headless | All four ways. A text with spaces at both ends. Each toggle |
| AC-4 | headless | All four ways. Type the next text without a click |
| AC-5 | headless | All four ways |
| AC-6 | headless | `(`, `(?=a)`, `(a)\1`. The message goes away on typing and on each toggle |
| AC-7 | headless | Equal and on, equal and off. Another kind, another toggle: a second chip |
| AC-8 | headless | With text, and with a message. Then Down scrolls the log |
| AC-9 | headless | `\n` and `\r\n` at the end |
| AC-10 | headless | Every row, and once more with the chips added in another order |
| AC-11 | headless | A log of 100,000 lines of which only early ones match: `frame.text.left()` is the same. Scrolled sideways, with long lines |
| AC-12 | headless | `log_view()` is the same entity. End, Page Down, drag of the scrollbar, Cmd-A and Cmd-C |
| AC-13 | headless, and unit for `status::filtered` | 0, 1, 1,000. One line, no lines |
| AC-14 | headless | No match. One match. Not with an empty file, not during an endless scan |
| AC-15 | headless | Two chips over the same lines. `…` with the endless scan, and with the huge file |
| AC-16 | headless | |
| AC-17 | headless | Cut with `File::set_len` through a second handle |
| AC-18 | headless | The first, a middle and the last of three |
| AC-19 | headless | With the keys in the log, and in the field |
| AC-20 | headless | All four forms |
| AC-21 | headless | `MainView::chip_color`. Remove the second of eight, then add one |
| AC-22 | headless | `LogView::frame`. Scroll the bar, then the last chip is visible and can be clicked |
| AC-23 | headless | A chip that is on and one that is off, and text in the field before |
| AC-24 | headless | All four ways. From exclude to include and back |
| AC-25 | headless | Both ends. Toggles set before the double-click that differ from the chip |
| AC-26 | headless | |
| AC-27 | headless | The other one off |
| AC-28 | headless | Both |
| AC-29 | headless | A top line partly above the log that is shown, and one that is not. A selected line in the middle of the screen that is shown, and one that is not. A selected line off screen. Near both ends of the log |
| AC-30 | headless | Off and on. Two chips one after the other, removed in another order. After scrolling, the new place counts |
| AC-31 | headless | A file of about 20 MB, from its middle and from its end. The endless scan: scroll, wait for more matches |
| AC-32 | headless | A word, a whole line, two lines. Lines found later: the endless scan |
| AC-33 | headless | The endless scan: frames in a loop |
| AC-34 | headless | The endless scan, each action |
| AC-35 | headless | A file of about 20 MB, the chip added at once after opening. The huge file for lines shown while it is indexed |
| AC-36 | headless | Index a file, cut it to 0 bytes, add a chip. Then cut it in the middle: the number ends with ` (incomplete)`, and the shown lines are some of the first matching ones |
| AC-37 | headless | One chip on, one off |
| AC-38 | headless | The huge file with the chip `first`, then a small one. Closed: as for AC-11 of spec M2-1 |
| AC-39 | headless | A missing file |
| AC-40 | headless | 1,000 lines against `SyntheticLog::line` |
| AC-41 | headless | Every row. The second one with the endless scan and a line near `u64::MAX`. A shown line is in the middle and selected |
| AC-42 | headless | `Theme::change` in both directions, while a chip is being changed |

No test writes more than 20 MB. No test has a timing limit.

## Constraints and notes

Interface, so that tests and code agree:

```rust
// filter_bar.rs, new: element ids
pub const BAR: &str = "filter-bar";
pub const FIELD: &str = "filter-field";
pub const REGEX: &str = "filter-regex";
pub const MATCH_CASE: &str = "filter-match-case";
pub const INCLUDE: &str = "filter-include";
pub const EXCLUDE: &str = "filter-exclude";
/// Chip `n`, counted from 0 in the order on screen, is `(CHIP, n)`.
pub const CHIP: &str = "filter-chip";
/// Within a chip: what a click switches, with the accessible label and
/// `checked`, the number, and the button that removes the chip.
pub const SWITCH: &str = "switch";
pub const COUNT: &str = "count";
pub const REMOVE: &str = "remove";

// main_view.rs
impl MainView {
    /// The color of chip `n`.
    pub fn chip_color(&self, n: usize, cx: &App) -> Option<Hsla>;
}

// status.rs
/// `1,234 of 64,000,000 lines`.
pub fn filtered(shown: u64, lines: u64) -> String;
```

- `LogView` stays plain gpui and knows nothing about files, chips or patterns. The bar comes from gpui-kit. `gpui_kit::base::Toggle` gives the click count, `Input::on_paste` sees a paste first.
- `skylog-core` may change where this needs it. What is public today stays, and anything new in `LineSource` has a default, so that its implementations go on compiling. Its tests stay as they are.
- The keys of today keep their meaning, in the log and in text fields. Cmd-F stays free for find (M4).
- `--bench` works as before.

Measured with a throwaway program on the 8 GB file of the benches (M4 Max, release build), two scans at once, `INFO` and `ERROR`:

| Operation | Time |
| --- | --- |
| A snapshot of both running scans, at most | 0.009 ms |
| `combine` of the two snapshots while they run, at most | 234 ms |
| `combine` of `INFO` alone while it runs, at most | 165 ms |
| `combine` of both once they are complete | 0.9 ms |

So `combine` on running scans must not run on the UI thread as it is today.

Checked in review and not by tests:

- The UI thread never waits for a scan, a file or a long computation. That includes `combine` on running scans, and the end of a scan: `Task::run` in `scan.rs` frees the old parts of a result while it holds the lock that `matches()`, `scanned()` and `is_finished()` take. It must free them after the lock. This was found in the review of M3-1.
- A chip that has looked at all lines is not scanned again, whatever happens to other chips. While a file is being indexed, a chip has at most one scan at a time and goes on with `Scan::file_after`.
- The scan of a chip that was removed or changed, or of a log no longer shown, is dropped at once.
- Changes are shown at most once per frame. When all scans have ended, nothing goes on running or redrawing.
- A match far down costs no more to show than one at the top: the place of the fixed line is looked up with `rank`, not by walking the matches.

When the code is finished:

- Run `cargo bench -p skylog --bench scroll` and `cargo bench -p skylog-core --bench filter` against baselines saved before the change (see AGENTS.md). No bench may get more than 20 % slower.
- Look at the running app through the `driver` feature, with the 8 GB file of the benches, and take screenshots in light and dark mode (its command `appearance`): no chips, an include and an exclude chip with one of them off, a chip with `Regex` and `Match case`, a chip being changed, a message, 20 chips, a chip with a text of 300 characters, and `No matching lines`. Check that include and exclude, on and off, the two toggles, and the chip being changed can be told apart without reading the accessible label, that a long text is cut with `…` at the end and does not push anything out, and that nothing overlaps.
- With that file and the chips include `INFO`, include `worker-0\d.*user=7` as regex, and exclude `took 4\d{3}ms` as regex: `draw_time` of the log, or the longest time between two frames, while they scan. No frame may take more than 8.3 ms because of them. Then memory, which stays under 200 MB (`footprint -p PID`).

Give the numbers in the final answer, and say so if the app could not be started.

Then update the docs:

- README.md: what chips do, Cmd-Option-F, Enter, Shift-Enter and Escape in the keys, click and double-click on a chip.
- PLAN.md: in the row of M3, that coloring matches is a spec of its own after the in-place mode.

No new dependencies.

## Open questions

None.
