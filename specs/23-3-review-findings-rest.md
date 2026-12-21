---
id: 23-3
title: Test and fix what the runs of 23-1 and 23-2 left open
status: implemented   # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: low            # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/23
---

## Problem

The runs of specs 23-1 and 23-2 left small findings in issue #23 and in their pull requests #32 and #33. That `Filtered` and an `Rc` of a source pass `matched_each` on is known only from reading, and without it a filtered pane reads a whole line for every row. Two older tests fail by chance. A double-click on a chip goes wrong when the first click of its series hit something else, or when the mode is switched between its two clicks. And nobody tried whether a press on the lowest pixels of the scrollbar at the bottom of the upper pane moves the border.

## Goal

What is left of #23 and can be proven by a test is fixed or pinned by one.

This is spec 3 of 3 for issue #23.

## Non-goals

- What can only be measured or looked at by hand: findings 22, 30, 31, 33 and 37 of #23, the colors of the bar of finding 21, and the bench numbers for PLAN.md that specs 23-1 and 23-2 name. They are done by hand after this spec. If findings 30 or 31 need code, that is a spec of its own.
- The `×` of a chip that moves when the number of the chip gains a digit while it scans: accepted as it is.
- The checkmark of `Filter in Place` with more than one window (finding 23): the app has one window.
- A headless test of a filtered pane on a source of the test (finding 38 as it was written): the app shows files and generated logs only. AC-3 proves the same in `skylog-core`.

## Acceptance criteria

A **counting source** is a `LineSource` of a test with a `matched_each` of its own, which counts the calls of each of its methods. A **series** of clicks is what gives a click its `click_count`: the second click of a series has 2. The upper pane, the lower pane, split and in place are as in spec M3-3.

Passing `matched_each` on (findings 38 and 39). These hold today:

- **AC-1**: `Filtered::matched_each(index, patterns, columns)` calls `matched_each` of its source once, for line `matches.nth(index)` with the same patterns and columns, and gives what that gave. It does not call `line` of the source.
- **AC-2**: An `Rc` of a source, also an `Rc<dyn LineSource>`, gives for every method of `LineSource` what the source gives, with one call of the same method of the source and no call of another.
- **AC-3**: A `Filtered` over an `Rc<dyn LineSource>` of a counting source, as the app builds it for the lines that pass, asks the counting source once for `matched_each` and never for `line`, for one call of its `matched_each`.

A click after a click on something else (review of #33):

- **AC-4**: A click with `click_count` 2 on a chip is the second click of a double-click only if the click before it, in the same series, switched that chip. If that click was on anything else in the filter bar, it is a first click: it switches the chip, and no change of the chip starts. A series stays within a few pixels, so its clicks cannot lie in the bar and outside it.
- **AC-5**: So after a double-click on chip B, a click on the `×` of the chip before it and then a click with `click_count` 2 on B switches B.
- **AC-6**: And after a single click on chip B, then a click on the `×` of the chip before it and a click with `click_count` 2 on B: B is switched, the field stays empty and no chip is being changed.

The mode switched between two clicks (review of #33):

- **AC-7**: After a click on a chip, then Cmd-Option-S, then a click with `click_count` 2 on the same chip: the chip is on or off as before the first click and its change starts, as after any double-click. Nothing else of before the first click is put back: every pane shows the same lines at the same places, to 1 pixel, as after the same steps with a plain click as the last one.

The keys after a click on the status bar (review of #33):

- **AC-8**: After a click on the status bar, the pane that had the focus still has it before the next frame is drawn.

The scrollbar at the bottom of the upper pane (finding 32):

- **AC-9**: While split, a press on any pixel row of the scrollbar at the bottom of the upper pane, its lowest row included, and a drag by 30 pixels up or down from there, does not move the border between the panes: the upper pane is as high as before, to 1 pixel.
- **AC-10**: A press on the lowest pixel row of the thumb of that scrollbar and a drag sideways scrolls the upper pane sideways as far as the same drag from the middle of the thumb does.

## Test plan

Tests of AC-1 to AC-3 are unit tests in a new file in `crates/skylog-core/tests/`. All others are headless, in new modules of the one binary `crates/skylog/tests/suite`.

The test writer also changes three existing tests, which fail by chance or prove too little. Nothing else in existing tests changes:

- `filter_scan::ac7_any_content_chunk_size_and_pattern_match_the_reference` (finding 40): its content never starts with `FF FE` or `FE FF`, which `open` refuses as UTF-16. The bytes `FE` and `FF` stay among the fragments everywhere else. Plain tests are added for content that starts with `FE` alone, with `FF` alone, with `FE FE` and with `FF FF`: each scans as the reference says.
- `scan_progress::ac5_the_least_part_of_two_chips`: it passes when it is run alone, 20 times in a row, and not only when other tests slow the scans down. It still checks that both chips scan, that the later one is behind, and that the right text is the part of the later one. It gets a log of its own if it needs a larger one: `LINES` of `scan_ui.rs` stays 10,000,000.
- The tests of AC-1 of spec 23-2 in `dialog_keys.rs`: they stay, and the test of AC-8 is added next to them.

How to see things:

- **A click of a series**: mouse events with the `click_count` given, as the tests of spec 23-2 do in `chip_ui.rs`.
- **A change that started**: the field has the text of the chip, and the chip has the border of a chip being changed, as the tests of AC-23 of spec M3-2 see it.
- **The focus**: `is_focused` of the focus handle of the `LogView`, read in the same update as the click, before any `render_frame`.
- **The scrollbar**: `frame.bottom_track` and `frame.bottom_thumb` of the upper pane, on a log with lines wider than the pane, as `wide_line` of `split_ui.rs` gives.
- AC-1 to AC-3 and AC-8 pass before any code changes, and AC-9 and AC-10 may. Their tests pin them. The reviewer checks that each would fail without the code it is about.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | unit | Matches that leave lines out, so that `nth(index)` is not `index`. Past the last line: `None`, and no call |
| AC-2 | unit | A source that overrides every method with a value of its own: `line_count`, `line`, `part`, `characters`, `matched`, `matched_each`, `number`, `number_count` |
| AC-3 | unit | Eight patterns. The counts of `line`, `matched` and `matched_each` |
| AC-4 | headless | A chip that was clicked once before. Then a first click on the `Regex` toggle, and on `Include` with the field empty, then the click with `click_count` 2 on the chip, on and off |
| AC-5 | headless | Two chips. B on and B off |
| AC-6 | headless | Two chips. B on and B off |
| AC-7 | headless | A log of 1,000 lines scrolled to its middle, a chip that every tenth line matches. From split and from in place. Two windows with the same steps but the last click, compared row by row |
| AC-8 | headless | One pane, and split from each pane. The left and the right text |
| AC-9 | headless | The top, middle and lowest row of the track, on the thumb and beside it. The height of the upper pane before and after |
| AC-10 | headless | The column of the upper pane after each drag, by 100 pixels to the right |

No test writes more than 20 MB. No test has a timing limit.

## Constraints and notes

What each open point gets here:

| Point | In this spec |
| --- | --- |
| Finding 38 | AC-3. `FilteredLog` is gone since spec 23-2: the app uses `Filtered` over an `Rc` |
| Finding 39 | AC-1 |
| Finding 40 | The test writer, see Test plan |
| Finding 32 | AC-9 and AC-10 |
| #33: `switched` is never cleared | AC-4 to AC-6 |
| #33: the mode switched between two clicks | AC-7 |
| #33: Cmd-L with no chip on | Checked in review, see below |
| #33: the tests of AC-1 prove too little | AC-8 |
| Run 23-2: `scan_progress::ac5` fails by chance | The test writer, see Test plan |
| Run 23-2: the `×` that moves | Accepted |

Checked in review and not by tests:

- In place with no chip on, Cmd-L goes to the line asked for, whatever was combined last. It never says `is not filtered yet` then.
- What specs M3-2 and 23-2 say of a click, a double-click and a triple-click on a chip holds as today. Their tests stay as they are.
- The border between the panes is caught where it is today, so that the tests of AC-10 of spec M3-3 stay as they are.
- `LogView` stays plain gpui and knows nothing about chips.
- No new key, menu item or text. Nothing public is added to either crate.

No new dependency, in any crate.

## Open questions

None.
