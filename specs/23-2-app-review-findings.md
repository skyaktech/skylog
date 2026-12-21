---
id: 23-2
title: Fix the minor review findings in the app
status: approved      # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: low            # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/23
---

## Problem

The reviews of M2-1 to M3-5 left minor findings in the app, collected in issue #23. A double-click on a chip switches it twice and loses a selection over several lines. A change of a chip that changes nothing scans the log again. A file shown behind an error dialog takes the keys from it. The lower pane comes back empty for a frame. Cmd-L says `is not filtered yet` for lines no scan will ever look at. In a very low window the log gets less than half. The rest is missing tests, a second type for the lines that pass, and state kept twice.

## Goal

The findings of #23 that are in the app are fixed, tested or decided, each as the table under Constraints and notes says.

This is spec 2 of 2 for issue #23. Spec 23-1 has the findings in `skylog-core`.

## Non-goals

- The findings in `skylog-core`: spec 23-1.
- What can only be measured or looked at by hand, findings 21 (the colors of the bar), 22, 30 to 33 and 37 of #23. They stay open in #23.
- The checkmark of `Filter in Place` with more than one window (finding 23): the app has one window.
- One snapshot in the first frame of a file (finding 8), a test for the rule of AC-32 of spec M3-2 during a scan (finding 21), and a test for the color of the text under a highlight (finding 34): accepted as they are.
- Waiting for the double-click time before a single click switches a chip.
- A chips area that shrinks with the window.

## Acceptance criteria

Lines have the numbers on screen, counted from 1. The **shown lines**, the cut file and the endless scan are as in specs M3-2 to M3-4. A pane **has the keys** when Down scrolls it. **As before** means the same lines with the same line numbers, each as far below the top of its pane as it was, to 1 pixel. The pane itself may have moved, because the filter bar may be higher while a chip is changed.

The keys (findings 6, 7, 27 and 28):

- **AC-1**: With a log on screen, a click on the left text or the right text of the status bar leaves the keys where they are: Down and Page Down scroll the log, without a click on it. While split, the pane that had the keys before the click has them after it.
- **AC-2**: When a file is shown while the dialog `Cannot open …` is open, the dialog keeps the keys: Down and Page Down do not scroll the log behind it, and Enter, Escape and the button `OK` each close the dialog.
- **AC-3**: After that dialog closed, the new log has the keys, without a click.
- **AC-4**: While split, Enter in `Go to Line`, opened from the lower pane, with a line that exists, closes the dialog and gives the keys back to the lower pane.
- **AC-5**: While split, after the dialog `Cannot copy`, shown for a Cmd-C in the lower pane, closed with Enter, Escape or `OK`, the lower pane has the keys.

A double-click on a chip (finding 12). A click switches the chip at once, as today:

- **AC-6**: After a double-click on a chip, the chip is on or off as it was before the first click, and once the scans and the lines on screen are at rest, every pane shows its lines as before the first click. This holds in place and split, for a chip that was on and for one that was off, and when it is the only chip, so that the lower pane goes and comes back.
- **AC-7**: A selection is as before the first click, in every pane, also one over several lines: Cmd-C copies the same text as before.
- **AC-8**: After a double-click on a chip that is off, no scan runs for it: the item `Stop Filtering` and the right text of the status bar are as before the first click, and the chip has no number and no bar.
- **AC-9**: Escape in the field after a double-click gives the keys to the pane that had them before the first click.
- **AC-10**: A third click of the same series, and any later one, changes nothing: after a triple-click, everything is as after a double-click.
- **AC-11**: What AC-23 of spec M3-2 says of the field, the toggles and the keys after a double-click holds as today.

A change that changes nothing (finding 13):

- **AC-12**: When a change of a chip is submitted with the same text, the same toggles and the same role as the chip has, the chip is not scanned again. With the file cut to 0 bytes after the chip had looked at all lines, the chip shows the same number afterwards, and the same lines are shown by number.
- **AC-13**: When only the role differs, include for exclude or the other way, the chip is not scanned again either: with the file cut as in AC-12 it shows the same number, and the shown lines are those the new role gives.
- **AC-14**: After AC-12 and AC-13 the chip is on, at its place and in its color, the field is empty and the toggles are as before the change started, as after any change today. A chip that showed `(incomplete)` still does.
- **AC-15**: A change of the text or of a toggle scans again from line 1, as today.
- **AC-26**: After AC-12 and AC-13 a chip that was stopped is not stopped any more, as AC-18 of spec M3-4 says of any change. It scans on from where it stopped: its number and the value of its bar are never less than they were at the stop, and it ends with the number of a scan that was never stopped. Other stopped chips stay stopped.

Cmd-L after a scan that failed (finding 15):

- **AC-16**: In place, when a chip that is on shows `(incomplete)` and has not looked at the line asked for, which exists, the dialog stays open and says `Line 1,234 was not filtered: the log could not be read that far.`, with the number of the line.
- **AC-17**: All other messages of Cmd-L are as today. A line after the stop of a stopped chip still says `is not filtered yet`, and so does a line that a chip that still scans has not reached, if every chip with `(incomplete)` has looked at it.

The size of the window (finding 16):

- **AC-18**: `app::MIN_WINDOW_WIDTH` is 480 and `app::MIN_WINDOW_HEIGHT` is 320. In a window of that size with 50 chips, the log has at least half the height of the window, and every chip can be reached by scrolling the bar.

A selection through a change of the chips (finding 18):

- **AC-19**: A selection that stays on its line when the shown lines change, as AC-32 of spec M3-2 says, goes on as it was made. After a double-click on a word, then a change of the chips, Shift and a click extend the selection by words, from the word first selected: the selection is the one the same clicks give without the change of the chips.
- **AC-20**: The same for a selection of a whole line, which goes on by lines, and for one by characters, which keeps the place of its first press.
- **AC-21**: After a click that selected nothing, then a change of the chips, Shift and a click select from the place of that click, if its line is still shown.
- **AC-22**: When the selection was dropped, or the line of the last click is not shown any more, Shift and a click are a click like any other.
- **AC-23**: AC-19 to AC-22 hold in place and in the lower pane, and also when the shown lines change because a scan found more of them.

The lower pane that comes back (finding 24):

- **AC-24**: Split, with one chip that has looked at all lines: after the chip was switched off and on again, the first frame with the lower pane on screen shows in it the lines it showed before the chip was switched off. The left text of the status bar is that of before, in the same frame.
- **AC-25**: In place, the first frame after the chip is on again shows the shown lines of before, not all lines.

## Test plan

All tests are headless, in new modules of the one binary `crates/skylog/tests/suite`. Existing tests stay as they are, but for `wide_line`: the test writer removes the copy in `split_modes.rs` and uses the one of `split_ui.rs` (finding 29).

How to see things:

- **A file that cannot be opened**: `MainView::open_file` with a path that does not exist, then with a file while the dialog is open.
- **Clicks of a series**: mouse events with `click_count` 1, 2 and 3 at the same place, with frames between them.
- **At rest**: wait as the tests of specs M3-2 and M3-3 do, until the numbers of the chips and the lines of the panes change no more.
- **The first frame**: one `render_frame` after the click, then `LogView::frame` of the pane, before anything waits.
- **A selection**: `LogView::selection`, and what Cmd-C puts on the clipboard.
- AC-1, AC-4, AC-11, AC-15 and AC-17 are expected to hold today, and AC-5 may. Their tests pin them. The reviewer checks that each would fail without the code it names in #23.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | headless | One pane, and split from each pane |
| AC-2 | headless | Each of the three ways to close. Also with no log on screen before |
| AC-3 | headless | Down after each of the three ways |
| AC-4 | headless | As the test of AC-15 of spec M3-3 that closes with Escape |
| AC-5 | headless | As the test of AC-33 of spec M3-3, then each of the three ways |
| AC-6 | headless | The file of AC-10 of spec M3-2 and a log of 1,000 lines scrolled to its middle. Each of: in place and split, the chip on and off, one chip and two |
| AC-7 | headless | A word, a whole line, three lines. In place, and in the lower pane with the only chip |
| AC-8 | headless | The endless scan, the chip switched off before |
| AC-9 | headless | From the lower pane and from the upper pane, with the only chip and with two |
| AC-10 | headless | Three and four clicks, on a chip that is on and on one that is off |
| AC-11 | headless | As the tests of AC-23 of spec M3-2 |
| AC-12 | headless | Enter for an include chip, Shift-Enter for an exclude chip, and the buttons |
| AC-13 | headless | Both directions. The file of AC-10 of spec M3-2 with `error`: the lines by number before and after |
| AC-14 | headless | A chip that was off. A file cut as for AC-36 of spec M3-2 |
| AC-15 | headless | Another text, the regex toggle, the case toggle |
| AC-26 | headless | The generated log stopped half-way, changed with the same text and role, and to the other role: not stopped in the first frame, number and bar against those at the stop, then the end. A second stopped chip stays stopped. The tests of AC-18 of spec M3-4 stay as they are |
| AC-16 | headless | A file cut as for AC-36 of spec M3-2, a line after the one that could not be read |
| AC-17 | headless | The tests of AC-41 of spec M3-2 and AC-13 of spec M3-4 stay. A cut file with a second chip that is stopped before the cut |
| AC-18 | headless | As the test of AC-22 of spec M3-2, at 480 x 320 |
| AC-19 | headless | The steps with and without a chip added in between, compared by copied text. The click with Shift is on the line of the selection, three words on |
| AC-20 | headless | A triple-click, a press on a line number, a drag by characters |
| AC-21 | headless | A click in the middle of a line that passes |
| AC-22 | headless | A selection over two lines. A click on a line that the new chip hides |
| AC-23 | headless | The lower pane. The endless scan in place |
| AC-24 | headless | The file of AC-10 of spec M3-2 with `error`. `rows` of the lower pane and the status bar |
| AC-25 | headless | The same file, in place |

No test writes more than 20 MB. No test has a timing limit.

## Constraints and notes

Interface, so that tests and code agree:

```rust
// skylog: app.rs
/// The window cannot get smaller than this, in pixels.
pub const MIN_WINDOW_WIDTH: f32 = 480.;
pub const MIN_WINDOW_HEIGHT: f32 = 320.;

// skylog: go_to_line.rs
/// Why `line`, counted from 1, is not shown: a scan that failed never
/// looked at it. `Line 1,234 was not filtered: the log could not be read
/// that far.`
pub fn could_not_filter(line: u64) -> String;
```

What each finding of #23 gets here:

| Finding | In this spec |
| --- | --- |
| 6 | AC-1. Thought to be fixed since M2-2, without a test |
| 7 | AC-2 and AC-3 |
| 8 | Accepted: a snapshot is one read lock and one clone |
| 12 | AC-6 to AC-11 |
| 13 | AC-12 to AC-15, and AC-26 |
| 14 | Done in M3-4: a chip that is off does not scan |
| 15 | AC-16 and AC-17, and a rule below |
| 16 | AC-18, and a rule below |
| 17, 25, 26 | Checked in review, see below |
| 18 | AC-19 to AC-23 |
| 21 | The rule of AC-32 during a scan is accepted without a test. The colors of the bar are looked at by hand |
| 23 | Left for the spec that brings a second window |
| 24 | AC-24 and AC-25 |
| 27 | AC-4 |
| 28 | AC-5 |
| 29 | The test writer, see Test plan |
| 34 | Accepted: gpui does not show the color of a shaped text |

Checked in review and not by tests:

- Finding 12: the second click undoes the first only if the first switched the same chip. Clicks of one series on two chips are single clicks. The width a chip holds after it was switched off stays as today.
- Finding 13: if a change makes the chip equal to another chip, the rule of today holds: the other one is switched on, and the changed one goes.
- Finding 15: in place, Cmd-L never goes by lines that were combined for other chips than those that are on now. Until the first result for them is there, a line that exists says `is not filtered yet`. No test can hold that result back.
- Finding 16: `app::open` opens the window with that minimum size.
- Finding 17: the app has no type of its own for the lines that pass. It uses `skylog_core::filter::Filtered`. `skylog-core` may get what that needs and no more, such as `LineSource` for an `Rc` of a source.
- Finding 25: whether the window is in place is kept in one place.
- Finding 26: the comment on `copy_failed` of `Log` says only what it does.
- `LogView` stays plain gpui and knows nothing about chips.
- The UI thread never waits for a scan, a file or a long computation. When nothing scans and nothing is scrolled, nothing goes on redrawing.
- No new key or menu item. The only new text is the message of AC-16.

When the code is finished, the coder updates README.md where it says otherwise: the message of AC-16 if the messages of Cmd-L are listed, and the minimum size of the window.

By hand after the run, not by the coder: `cargo bench -p skylog --bench scroll` against a baseline of `main`.

No new dependency, in any crate.

Spec 23-1 changes `highlighted` in `log_view.rs`. Run the two specs one after the other, each from `main` with the other merged or not started.

## Open questions

None.
