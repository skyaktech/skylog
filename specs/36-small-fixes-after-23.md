---
id: 36
title: Show Match case on a chip, tell a toggle that is on, and tests that pass alone
status: implemented     # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: low            # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/36
---

## Problem

A chip with `Match case` looks like one without: its text is underlined in the code, but the underline is cut away and never drawn. The toggles `Regex` and `Match case` look almost the same on and off. Thirteen tests of the app pass only among the other tests of the suite, which slow the scans down: run alone, one never ends and twelve fail. Two small points are left from the reviews of #23: a comment that does not say when its check is reached, and a test with one chip where the code differs with several.

## Goal

`Match case` can be seen on a chip and on its toggle, and every test of the suite passes when it is run alone.

## Non-goals

- How `Regex` shows on a chip: its text stays in the monospace font.
- The other four checks of `has_active_dialog` in `main_view.rs`, and the menu of macOS with a dialog open. Nobody tried them.
- The buttons `Include` and `Exclude`, and every color of the bar but that of a toggle that is on.
- Tests that are slow when run alone (up to 56 s) but pass.
- A time limit for the gates or for a test.

## Acceptance criteria

The mark of `Match case`. It is the text `Aa`, in an element with the id `filter_bar::CASE` inside the chip, as the number is in one with the id `filter_bar::COUNT`:

- **AC-1**: A chip with `Match case` shows the mark, once. A chip without `Match case` has no element with that id. This holds for include and exclude, with and without `Regex`, and for a chip whose own text is `Aa`.
- **AC-2**: The mark is in the row of the chip's text, right of the text and left of the number, and no two of the three overlap. All of the mark is inside the chip. This holds for a text of 300 characters too: the chip is at most 280 px wide, as today, and the mark is as wide as on a chip with the text `a`.
- **AC-3**: A chip with the mark is as high as a chip without it.
- **AC-4**: The mark stays while the chip is off, and while it is being changed. After a change that is submitted, the chip has the mark if `Match case` was on when it was submitted, and none if it was off. After a change that is given up with Escape, the chip is as before the change.
- **AC-5**: A click on the mark switches the chip, and a double-click on it starts the change of the chip, as on the text of the chip.

A mode switch between two clicks, with two chips. The log has 1,000 lines and is scrolled to its middle. Both chips include and both are on: chip A matches every tenth line, chip B every line with a `5` in its number:

- **AC-6**: After a click on chip A, then Cmd-Option-S, then a click with `click_count` 2 on chip A: chip A is on, its change has started, and chip B is as before. Every pane shows the same lines at the same places, to 1 pixel, as after the same steps with a plain click as the last one. The same holds with chip A off before the first click, where it is off after the steps.

## Test plan

All tests are headless, in the one binary `crates/skylog/tests/suite`. The tests of AC-1 to AC-5 go into a new module, the test of AC-6 next to the tests of AC-7 of spec 23-3 in `chip_series.rs`.

The test writer also changes thirteen existing tests, so that each passes when it is run alone. Today they pass only in the whole suite, where the other tests take the cores:

- `filter_lines::ac34_the_window_works_during_an_endless_scan` never ends alone. It waits in `Ui::settle`, called by `click_chip`, `double_click_chip` and `remove_chip`: until nothing is due, and during a scan that never ends something always is. It waits for what it needs instead, and closes its window at its end as the other tests on that log do.
- Twelve fail alone because the scan of the 10,000,000 lines has ended before the test stops it (`not stopped: "10,000,000"`). Each stops its scan in a way that does not depend on how fast the scan is:
  - `chip_changes`: `ac26_a_stopped_chip_that_was_off`, `ac26_a_stopped_exclude_chip_to_include`, `ac26_a_stopped_exclude_chip_with_the_same_role`, `ac26_a_stopped_include_chip_to_exclude_split`, `ac26_a_stopped_include_chip_with_the_same_role`
  - `scan_continue`: `ac14_continue_scans_on_from_where_it_stopped`, `ac15_stopped_and_continued_ends_as_never_stopped`, `ac24_ac15_split`
  - `scan_progress`: `ac21_a_chip_that_is_off_does_not_count_for_the_percent`, `ac5_the_percent_is_the_bar_rounded_down`, `ac6_the_left_text_while_running_stopped_and_ended`
  - `scan_stop`: `ac24_ac8_split`

For these thirteen:

- Each still checks what it checks today.
- The helpers of the suite may change, and `LINES` of `scan_ui.rs` too. A test that uses a changed helper and is not one of the thirteen still checks what it checks today.
- The test writer runs each of the thirteen alone, 20 times in a row, and then the whole suite, and reports the counts. A run alone gets a limit from outside, such as `perl -e 'alarm shift; exec @ARGV' 90 <binary> <test> --exact`: one of them does not end today.
- If one of them cannot pass alone without a change to the app, the test writer leaves it as it is and says so.

How to see things:

- **The mark**: the texts of the window whose path has the id of the chip and `filter_bar::CASE`, as `shown_chip` of `filter_ui.rs` finds the number. `filter_bar::CASE` does not exist yet: the tests of AC-1 to AC-5 do not compile before the code, which is how they fail first.
- **A click of a series**: mouse events with the `click_count` given, as the tests of spec 23-2 do in `chip_ui.rs`.
- **A change that started**: the field has the text of the chip, and the chip has the border of a chip being changed, as the tests of AC-23 of spec M3-2 see it.
- **The same lines at the same places**: two windows with the same steps but the last click, compared row by row, as the tests of AC-7 of spec 23-3 do.
- AC-6 is expected to hold before any code changes: its test pins it. If it fails, the app is wrong and the coder fixes it.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | headless | Eight chips: include and exclude, with and without `Regex`, with and without `Match case`. Then the text `Aa`, with and without `Match case` |
| AC-2 | headless | The bounds of the text, the mark and the number, for the texts `a` and one of 300 characters |
| AC-3 | headless | Two chips in one bar, one with the mark |
| AC-4 | headless | Off and on again. A double-click, then Enter with the toggle changed, in both directions. A double-click, the toggle changed, then Escape |
| AC-5 | headless | A click and a click with `click_count` 2 at the middle of the mark |
| AC-6 | headless | From split and from in place. Chip A on and off |

No test writes more than 20 MB. No test has a timing limit.

## Constraints and notes

What each point of #36 gets here:

| Point | In this spec |
| --- | --- |
| 1, `Match case` on a chip | AC-1 to AC-5 |
| 2, a toggle that is on | Checked in review, see below, and looked at by hand after the run |
| 3, thirteen tests | The test writer, see Test plan |
| 4, the check in `switch_mode` | Checked in review, see below |
| 5, a mode switch with several chips | AC-6 |

Checked in review and not by tests:

- The text of a chip is no longer underlined for `Match case`: the mark tells it.
- The mark has the muted color of the theme, as the number has.
- A toggle of the bar that is on, `Regex` or `Match case`, has the color `primary` of the theme as its background and `primary_foreground` for its text. A toggle that is off looks as today. What the toggles do, their labels and their size stay as they are.
- The comment on the check of `has_active_dialog` in `switch_mode` says when the check is reached: a dialog that has the keys gets the action first, so the check is for a dialog that is open while something else has the keys. The check stays.
- The accessible label of a chip stays as AC-20 of spec M3-2 says. The number of a chip, its `×`, and what a click, a double-click and a triple-click on a chip do are as today. Their tests stay as they are.
- `filter_bar::CASE` is the only public name that is added.
- `LogView` stays plain gpui and knows nothing about chips.

When the code is finished, the coder adds to README.md, under Filter, that a chip with `Match case` shows `Aa` after its text.

By hand after the run, not by the coder: screenshots of the bar through the `driver` feature, in light and dark mode, with `Regex` on and `Match case` off, and with chips with and without `Match case`.

No new dependency, in any crate.

## Open questions

