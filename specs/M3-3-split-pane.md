---
id: M3-3
title: Show the whole log above the filtered lines, in sync
status: implemented  # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/3
---

## Problem

With a chip on, the log shows only the lines that pass. What stood around such a line is gone: to read it, the chips have to be switched off, and the place has to be found again.

## Goal

While a chip is on, the window has two panes: the whole log above, the lines that pass below. A click on a line in one pane shows that line in the other. Cmd-Option-S switches to the one filtered pane of today, and back.

This is spec 3 of 5 for milestone M3.

## Non-goals

- A progress display, and a way to cancel a scan other than removing its chip: spec 4 of M3.
- Marking, in the upper pane, the lines that pass, and coloring what a chip matches: spec 5 of M3.
- Moving one pane by scrolling the other.
- Panes side by side, more than two panes, and hiding a pane other than by the chips or the mode.
- Saving the mode and the place of the border for the next start: M7.
- A key that moves the border, and a double-click that puts it back.
- Giving the keys to a pane from the filter field with one key. Escape gives them back first.
- The minor findings of the review of spec M3-2, such as the chip that is switched twice by a double-click.

## Acceptance criteria

Lines have the numbers on screen, counted from 1. The **shown lines** are the lines that pass the chips, as AC-10 of spec M3-2 says. The window is in one of two modes, **split** or **in place**. The **upper pane** is the `LogView` of `MainView::log_view`, the **lower pane** that of `MainView::matches_view`. A pane **goes to** a line as Cmd-L does in spec M2-4: the middle of the line is in the middle of the rows of the pane, to 1 pixel, or as near as scrolling goes, and the pane does not move sideways. The **fixed line** of a pane is the first line of its selection if that line is at least partly visible, or else its top line, as in AC-29 of spec M3-2.

The two modes:

- **AC-1**: A window starts split. Cmd-Option-S, and the item `Filter in Place` after `Add Filter` in the menu `Filter`, switch to in place, and back to split. The item has a checkmark while the window is in place, and `MainView::is_in_place` tells the same.
- **AC-2**: The switch works with and without a log, and while the filter field has the keys: the field keeps them, and its text. While a dialog of the app is open, it does nothing. Another file is opened in the mode the window has.
- **AC-3**: In place there is no lower pane, and everything is as spec M3-2 says.
- **AC-4**: While no chip is on, a switch changes nothing on screen.

The panes, when split:

- **AC-5**: While no chip is on, there is one pane with all lines of the log, and no lower pane.
- **AC-6**: While at least one chip is on, there are two panes between the filter bar and the status bar, one above the other and each as wide as the window. The upper pane shows all lines of the log. The lower pane shows the shown lines, each with its number in the whole log, also while there are none. The text starts equally far from the left in both.
- **AC-7**: The upper pane is the same `LogView` whatever happens to the chips and the mode. While split, nothing that happens to the chips changes its position, its sideways position or its selection: not a chip added, switched, changed or removed, not lines found by a scan, and not the lower pane that comes or goes.
- **AC-8**: The left text of the status bar is as AC-13 of spec M3-2 says, in both modes: `3 of 6 lines` with a chip on.
- **AC-9**: `No matching lines`, under the conditions of AC-14 of spec M3-2, is shown inside the lower pane, and the upper pane shows its lines.
- **AC-10**: At first both panes have the same height, to 1 pixel. A drag of the border between them moves it as far as the pointer moves, to 1 pixel, but each pane stays at least 100 pixels high. Where both have less than 200 pixels together, each has half of that. No row of a pane is drawn outside it.
- **AC-11**: The border stays where it was dragged to while the window is open: when the lower pane went and came back, and for another file, the upper pane has the height it had, to 1 pixel.

The keys:

- **AC-12**: A press of the left button in a pane gives it the keys. Up, Down, Page Up, Page Down, Home, End, the keys that move sideways, Cmd-A and Cmd-C, and `Copy` and `Select All` of the menu `Edit`, then act on that pane and not on the other.
- **AC-13**: While a pane has the keys, Cmd-Option-Down gives them to the lower pane and Cmd-Option-Up to the upper pane. Without a lower pane, Cmd-Option-Down does nothing.
- **AC-14**: When the lower pane comes on screen, the keys stay where they are. When it goes while it has the keys, the upper pane has them.
- **AC-15**: Escape in the filter field, and a dialog of the app that closes, give the keys back to the pane that had them last, or to the upper pane if that one is gone.

From the lower pane to the upper:

- **AC-16**: A press of the left button on a line in the lower pane makes the upper pane go to that line, and selects it there as a whole line, in place of any selection there, as Cmd-L does. This holds for a press on the text and on the line number, for a single, double and triple click, and with Shift.
- **AC-17**: Such a press does nothing else that it does not do today: the lower pane does not scroll, it selects what a click there selects, and it has the keys. A drag after the press does not move the upper pane again. A press below the last line of the lower pane, on one of its scrollbars or on the border changes nothing in the upper pane.

From the upper pane to the lower:

- **AC-18**: A press of the left button on a line in the upper pane makes the lower pane go to the first shown line at or after it. If that is the pressed line itself, it is selected there as a whole line. Otherwise nothing is selected in the lower pane any more. If no shown line is at or after it, the lower pane goes to its last line, and if it has no lines, nothing happens there. For the file of AC-10 of spec M3-2, with the chip include `error`, which shows lines 2, 4 and 5:

  | Press on line | The lower pane goes to | Selected there |
  | --- | --- | --- |
  | 2 | 2 | line 2 |
  | 3 | 4 | nothing |
  | 5 | 5 | line 5 |
  | 6 | 5 | nothing |

- **AC-19**: Such a press does nothing else that it does not do today: the upper pane does not scroll, it selects what a click there selects, and it has the keys. The shown lines are those the lower pane has at the press: lines found later do not move it or select anything.
- **AC-20**: When split, Cmd-L goes to any line of the log in the upper pane and selects it there, as in spec M2-4, and the lower pane follows as for a press on that line. The messages `is hidden by the filters` and `is not filtered yet` of spec M3-2 are shown only in place.
- **AC-21**: Nothing else moves the other pane: not the wheel, the keys of AC-12, a drag of a scrollbar or a selection that scrolls by itself. And nothing moves the other pane sideways.

Where the lower pane is:

- **AC-22**: While the lower pane is on screen, AC-29 to AC-33 of spec M3-2 hold for it when the chips that are on change. For them, a move made by a press in the upper pane or by Cmd-L counts as scrolling it.
- **AC-23**: When the lower pane comes on screen, its top line is the first shown line at or after the fixed line of the upper pane, with its top edge at the top of the rows, or as near as scrolling goes. It is at column 0, and nothing is selected in it.
- **AC-24**: But if it was on screen before with this log, and since it went the upper pane was not scrolled, nothing was selected there and the mode was not switched, it comes back as if it had been on screen all the time: with its sideways position, and with the position and selection that AC-29, AC-30 and AC-32 of spec M3-2 give. So the only chip that is on, switched off and on again, leaves the lower pane exactly as it was.
- **AC-25**: AC-23 and AC-24 hold at the end of a scan as if its result had been there at once, if the lower pane was not scrolled meanwhile, also not by a press in the upper pane, and nothing was selected in it.

Switching the mode while a chip is on:

- **AC-26**: To in place: the lower pane goes, and the upper pane shows the shown lines, placed as spec M3-2 says for chips that are switched on: its fixed line keeps its height (AC-29), and a selection is kept or not as AC-32 says.
- **AC-27**: To split: the upper pane shows all lines, placed as spec M3-2 says for chips that are all switched off, and the lower pane comes on screen as AC-23 says.
- **AC-28**: Two switches, with nothing scrolled or selected in between, put the upper pane back exactly where it was, in both orders.

Files, scans and the rest:

- **AC-29**: When another file is opened while split with chips on, the upper pane shows the new log from its first line and has the keys, the lower pane shows its shown lines from the first one, and the earlier file is closed soon, not after the rest of it was read, also while its scans run.
- **AC-30**: While a scan runs or a file is still being indexed, both panes work: lines come into the lower pane before the scan ends and only after its last line, both panes scroll, and a press in one moves the other with the lines found by then.
- **AC-31**: If a line can no longer be read, as in AC-36 of spec M3-2, the lower pane shows only lines before it, the upper pane stays as it is, and nothing panics.
- **AC-32**: A generated log (`--lines`) splits too.
- **AC-33**: If copying from the lower pane fails, the dialog `Cannot copy` says why, as for the upper pane.
- **AC-34**: When the system changes between light and dark, both panes take the colors of the theme, and the mode, the panes, their positions and selections and the border stay as they are.

## Test plan

All tests are headless, in new modules of the one binary `crates/skylog/tests/suite`. Existing tests stay as they are, with one exception: the tests of spec M3-2 (`filter_bar.rs`, `filter_lines.rs`) are about one filtered pane, which is the mode in place now. `Ui::start` in `filter_ui.rs`, through which all of them open their window, presses Cmd-Option-S once the window is open, and checks `is_in_place`. Nothing else in those three files changes. They then prove AC-3.

How to see things, tried with a throwaway test on gpui-kit 1.0.0, with two `LogView`s in a `v_resizable`:

- **A pane as an element**: `window.within(MATCHES_PANE).find(log_view::ID)`, and the same with `LOG_PANE`. Its `bounds()` are the pane, the scrollbar at the bottom included. Without a scope, `find(log_view::ID)` fails once there are two.
- **What a pane shows**: `LogView::frame`, `position`, `selection` and `column_position` of each. In the lower pane, `Row::line` counts the shown lines from 0, and `row.number.text` is the number in the whole log.
- **Which pane has the keys**: `view.read(cx).focus_handle(cx).is_focused(window)`.
- **The wheel**: `window.within(MATCHES_PANE).scroll(log_view::ID, delta, cx)`.
- **The border**: it is caught up to 3 pixels above and below the top of the lower pane. `pointer_move` there, `pointer_down`, `pointer_move` with the button held, `pointer_up`, and a frame after each. Dragged to the top or the bottom of the window, it stopped where a pane was 100 pixels high.
- **The keys**: `window.press("cmd-alt-s", cx)`, `"cmd-alt-down"` and `"cmd-alt-up"` reach the window while a `LogView` has the keys.
- **The checkmark**: `checked` of `OwnedMenuItem::Action` in `App::get_menus`.

Files, waiting, the endless scan and the huge file are as in the test plan of spec M3-2. With the huge file, the upper pane shows all lines: stay within its first 250 lines there, and do not press End in it.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | headless | Both ways, there and back. The checkmark each time |
| AC-2 | headless | Without a log. With text in the field. With `Go to Line` open. Another file in each mode |
| AC-3 | headless | The tests of spec M3-2, and no lower pane in place with a chip on |
| AC-4 | headless | The position, selection and height of the pane, with a log scrolled |
| AC-5 | headless | No chips, and one chip that is off |
| AC-6 | headless | The file of AC-18 against the table of AC-10 of spec M3-2, some rows. A chip that matches nothing. `frame.text.left()` of both panes, in a log of 100,000 lines |
| AC-7 | headless | The entity. A scrolled log with a selection, scrolled sideways: each change of chips, and the endless scan |
| AC-8 | headless | Both modes |
| AC-9 | headless | The bounds of the text lie in the lower pane. The rows of the upper pane are drawn |
| AC-10 | headless | Heights. A drag by 50 pixels up and down. A drag to the top and to the bottom of the window. `frame.bounds` of each pane lies in its pane |
| AC-11 | headless | Switch the only chip off and on. Open another file. Switch the mode twice |
| AC-12 | headless | Each pane: press in it, then Down, Page Down, End, Right, and Cmd-A with Cmd-C. The other pane keeps position, sideways position and selection. The menu items |
| AC-13 | headless | Both keys from both panes. Without a lower pane |
| AC-14 | headless | The keys in the upper pane, and in the field, when the first chip is added. The keys in the lower pane when the only chip is switched off, and when the mode is switched |
| AC-15 | headless | Escape after Cmd-Option-F from each pane. `Go to Line` closed with Escape from each pane. From the lower pane, which then goes: the upper pane |
| AC-16 | headless | A log of 100,000 lines, a chip that every 1,000th line matches. Each kind of press. A line near the start and near the end. With a selection in the upper pane before |
| AC-17 | headless | The position of the lower pane, its selection against the same click with no upper pane to move. A drag over three lines. A lower pane with two lines, a press below them. A drag of each scrollbar and of the border |
| AC-18 | headless | Every row, for the selection. Where the pane goes: a log of 100,000 lines with a chip that every 1,000th line matches, a press on such a line, between two, and after the last. A chip that matches nothing |
| AC-19 | headless | The endless scan: press on a line far past what was looked at, wait for more lines |
| AC-20 | headless | A shown line, and one that is not. In place, the two messages still come: tests of spec M3-2 |
| AC-21 | headless | Each of them, in both panes. A press with the upper pane scrolled sideways |
| AC-22 | headless | The cases of AC-29, AC-30 and AC-32 of spec M3-2, once each, on the lower pane with two chips. After Cmd-L, the new place counts |
| AC-23 | headless | The upper pane at its start, in the middle with a top line partly above, with a visible selected line, and near its end. A top line that is shown, and one that is not |
| AC-24 | headless | Scroll the lower pane, also sideways, select a word in it: switch the only chip off and on, and double-click it. Then with a scroll of the upper pane in between: AC-23 |
| AC-25 | headless | A file of about 20 MB, the upper pane in its middle, the chip added then. The endless scan: scroll the lower pane, wait for more lines |
| AC-26 | headless | A selected line that is shown, and one that is not. The keys in the lower pane |
| AC-27 | headless | From in place with a scrolled log |
| AC-28 | headless | Both orders |
| AC-29 | headless | The huge file with the chip `first`, then a small file. Closed: as for AC-11 of spec M2-1 |
| AC-30 | headless | The endless scan, and the huge file with the chip `first` |
| AC-31 | headless | As for AC-36 of spec M3-2 |
| AC-32 | headless | 1,000 lines against `SyntheticLog::line`, a press in each pane |
| AC-33 | headless | A chip that every line matches, the file cut to 0 bytes after the scan, Cmd-A and Cmd-C in the lower pane, as the test of today for the one pane |
| AC-34 | headless | `Theme::change` in both directions. `LogView::style` of both panes |

No test writes more than 20 MB. No test has a timing limit.

## Constraints and notes

Interface, so that tests and code agree:

```rust
// main_view.rs
/// The element around the upper pane, or the only pane. Always there with a log.
pub const LOG_PANE: &str = "log-pane";
/// The element around the lower pane.
pub const MATCHES_PANE: &str = "matches-pane";

impl MainView {
    /// The upper pane, or the only pane. As today.
    pub fn log_view(&self) -> Option<&Entity<LogView>>;
    /// The lower pane. `None` unless the window is split and a chip is on.
    pub fn matches_view(&self) -> Option<&Entity<LogView>>;
    pub fn is_in_place(&self) -> bool;
}
```

- `LogView` stays plain gpui and knows nothing about panes, chips or the other pane. It may tell which of its lines was pressed.
- The border comes from gpui-kit: `v_resizable` keeps each panel at least 100 pixels high by itself.
- `skylog-core` may change where this needs it. What is public today stays, and its tests stay as they are.
- The keys of today keep their meaning, in the log and in text fields. In the filter field, Cmd-Option-Up and Cmd-Option-Down stay what the field makes of them.
- `--bench` works as before: without chips there is one pane.

Checked in review and not by tests:

- The UI thread never waits for a scan, a file or a long computation, also with two panes.
- The line the other pane goes to is looked up, with `rank` and `nth`, not by walking the matches: a press costs the same at line 10 and at line 64,000,000.
- Both panes read one `FileLog`: one file handle and one block cache.
- The upper pane costs no more per frame than a log without chips. When all scans have ended, nothing goes on running or redrawing.
- A pane that goes lets go of its lines, unless it still copies.

When the code is finished:

- Run `cargo bench -p skylog --bench scroll` and `cargo bench -p skylog-core --bench filter` against baselines saved before the change (see AGENTS.md). No bench may get more than 20 % slower. The run of spec M3-2 left these out: also compare `filter` with the results in PLAN.md, and say what differs.
- Look at the running app through the `driver` feature, with the 8 GB file of the benches, and take screenshots in light and dark mode (its command `appearance`): split with an include and an exclude chip, a line selected in both panes after a click below, the border at both of its limits, `No matching lines` in the lower pane, and in place. Check that the border can be seen and told from a scrollbar, that the scrollbar at the bottom of the upper pane can still be grabbed, and that nothing overlaps.
- With that file split and the chips include `INFO` and exclude `took 4\d{3}ms` as regex: `draw_time` of both panes together while they scan, and while the lower pane is scrolled by a page per frame. No frame may take more than 8.3 ms. Then memory, which stays under 200 MB (`footprint -p PID`).

Give the numbers in the final answer, and say so if the app could not be started.

Then update the docs:

- README.md: the two panes, a click that shows the line in the other pane, Cmd-Option-S, Cmd-Option-Up and Cmd-Option-Down in the keys.
- PLAN.md: in the row of M3, that the in-place toggle is done with this spec.

No new dependencies.

## Open questions

None.
