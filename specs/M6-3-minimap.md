---
id: M6-3
title: Show marks and the lines that pass on the scrollbar
status: approved     # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: low            # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/6
---

## Problem

Marks and the lines that pass the chips show only in the rows on screen. In a log of millions of lines nobody sees where they are, or how many, without scrolling through all of it.

## Goal

The scrollbar at the right of each pane is a map of its log. Small ticks on it show where the marked lines are, and in the upper pane also where the lines are that pass the chips. A press on a tick goes to its line.

This is spec 3 of 3 for milestone M6, and ends it.

## Non-goals

- Ticks for highlighter rules, for each chip in its own color, and for hits of the find bar: each needs a scan of the whole log that is not there today.
- A wider scrollbar, a map with the text of the log in small, and a tooltip with the line of a tick.
- Ticks on the scrollbar at the bottom.
- Ticks while the whole log fits in the pane: every line is on screen then, with its dot and its strip.
- Selecting the line that a press on a tick goes to.
- Another scrollbar anywhere else: a press on the thumb, and one on the track where no tick is, are as today.

## Acceptance criteria

The **upper** and the **lower pane**, **split** and **in place** are as in spec M3-3. Marks, the margin and `Frame::mark_color` are as in spec M6-1, strips and `Frame::strip_color` as in spec M3-5.

The **track** is `Frame::track` of a pane, the **thumb** `Frame::thumb`. The **lines of a pane** are those it shows, counted from 0 in their order there: in the lower pane and in place only the lines that pass.

The **place** on the track of a point of the log is as far down the track as the point is down the lines of the pane: with `N` lines and a track `T` pixels high, the top edge of line `i` has the place `i * T / N` below the top of the track, its middle `(i + 0.5) * T / N`, and its bottom edge `(i + 1) * T / N`.

A **tick** is an entry of `Frame::ticks`, of the kind `Mark` or `Pass`. The ticks of a kind **stand for** a set of lines when together they cover, for each line of the set, the part of the track from the place of its top edge to the place of its bottom edge, made 2 pixels high around the place of its middle if it is less and moved into the track if it reaches out of it, and nothing else, all to 1 pixel.

Ticks for marks:

- **AC-1**: In every pane with a thumb, the ticks of the kind `Mark` stand for the marked lines among the lines of the pane. In a log of 10,000 lines with line 5,001 marked, the pane has one such tick, 2 pixels high, and its middle is in the middle of the track, to 1 pixel.
- **AC-2**: They are in the left half of the track: from its left edge to its middle, and inside it from top to bottom. A mark on the first line gives a tick at the top of the track, one on the last line a tick at its bottom, each 2 pixels high and inside the track.
- **AC-3**: In the lower pane and in place, the place of a line is that among the lines of the pane: with 10,000 lines of which every tenth passes, and the last line that passes marked, the tick is at the bottom of the track. A marked line that does not pass has no tick there, and has one in the upper pane.
- **AC-4**: The tick of a line on screen is under the thumb: after `Go to Line` to a marked line, anywhere in the log, its tick is inside the thumb from top to bottom, to 2 pixels.

Going to a tick:

- **AC-5**: A press of the left button on the track, outside the thumb, at most 3 pixels above or below a tick of the half of the track the pointer is in, goes to a line of that kind: of the lines its ticks stand for, the one whose middle has the place nearest to the pointer, and of two that are as near the earlier. With one mark in a log of 1,000,000 lines, at line 300,000, a press on its tick, 3 pixels above it or 3 pixels below it goes to line 300,000.
- **AC-6**: Going there puts the middle of the line in the middle of the rows, or as near as scrolling goes, as in AC-11 of spec M2-4. Nothing is selected, no selection changes, the pane does not move sideways, the other pane does not move, and the pane has the keys as after any press on its scrollbar. `Follow` goes off as for a drag of the scrollbar, AC-19 of spec M5-3.
- **AC-7**: The half decides: with a mark at line 2,000 and only line 8,000 passing, in a log of 10,000 lines, a press in the left half of the track at the tick of the line that passes is a press on the track as today, and one in the right half goes to line 8,000.
- **AC-8**: While the button stays down after such a press, the thumb is grabbed where the pointer is: the log does not move until the pointer moves, and then follows it as in a drag of the thumb.
- **AC-9**: A press on the thumb, also on a tick under it, and a press on the track further than 3 pixels from every tick of its half, do what they do today.

Ticks for the lines that pass:

- **AC-10**: In the upper pane, while the window is split and the lower pane is on screen, the ticks of the kind `Pass` stand for the lines of the lower pane in that frame: the lines that have a strip when they are on screen, AC-21 of spec M3-5. In a log of 10,000 lines where only the lines 2,001 to 3,000 pass, they cover the track from the place of line 2,001 to that of line 3,000, and nothing else.
- **AC-11**: They are in the right half of the track: from its middle to its right edge.
- **AC-12**: So they come as a scan finds lines, in the frame that shows them in the lower pane, and with a stopped chip no tick is after the stop. A line that came to a watched file and passes has its tick in the frame that has its strip.
- **AC-13**: No pane has a tick of the kind `Pass` in the lower pane, in place, and while no chip is on.

Both:

- **AC-14**: Ticks of one kind do not overlap each other, and those of lines whose parts of the track touch or overlap are one tick. No frame has more ticks of a kind than its track is high in pixels: in a generated log of 1,000,000,000 lines with every line marked, one tick of the kind `Mark` goes from the top of the track to its bottom.
- **AC-15**: A pane without a thumb, as the whole log fits in it, has no ticks. A new log, without marks and without chips, has none.
- **AC-16**: Ticks follow in the next frame when marks are made or taken away, when chips are added, switched, changed or removed, when the mode is switched, when the lower pane comes or goes, and when the window gets another size. After a watched file was loaded again, no pane has a tick of the kind `Mark`.
- **AC-17**: Ticks follow the lines that come: in a watched log of 2,000 lines with the last line marked, the tick is at the bottom of the track, and after 2,000 more lines came its middle is in the middle of the track, to 2 pixels. `Follow` is off.
- **AC-18**: Ticks change nothing else: the track, the thumb, the rows, the text area and the scrollbar at the bottom are as without them, in every frame.
- **AC-19**: After the ticks changed the window comes to rest: it draws no more frames until something changes.

## Test plan

All tests are headless, in new modules of the one binary `crates/skylog/tests/suite`, with names that start with `minimap_`. Existing tests stay as they are.

- **Ticks**: from `LogView::frame` of each pane, by kind.
- **Covered**: a place on the track is covered when a tick of the kind has it between its top and its bottom. Check the middle of what should be covered, and places 2 pixels above and below it that should not be.
- **The place of a line**: from `Frame::track` and the number of lines of the pane.
- **Files**: written by the test, with lines that pass where the criterion says: `keep` and `drop` lines as `filter_ui.rs` makes them, or lines of its own.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | headless | The example. Three marks far apart: three ticks, in the order of their lines, each at its place. A mark by a press in the margin and by Cmd-D |
| AC-2 | headless | The bounds of each tick against the track. The first and the last line of a log of 10,000 and of 1,000,000 lines |
| AC-3 | headless | The example, split and in place. The same mark in the upper pane: at its place among all lines |
| AC-4 | headless | Logs of 2,000 and of 1,000,000 lines: the first line, the last, and three between. The thumb has its smallest length in the second log |
| AC-5 | headless | The example. Marks at the lines 300,000 and 300,400, which are one tick: a press at the place of each goes to that one. A press 4 pixels below the tick: as without marks |
| AC-6 | headless | Each of them. A mark in line 3: the log is at its start. From the lower pane, split. With `Follow` on at the end of the log |
| AC-7 | headless | The example, and the other way round |
| AC-8 | headless | A press on a tick, the position, a move of 0 and then of 40 pixels, against a drag of the thumb by 40 pixels from the same position |
| AC-9 | headless | Each of them against the same press in a log without marks and chips, at the same position |
| AC-10 | headless | The example. A file where every hundredth line passes: each line at its place |
| AC-11 | headless | The bounds of each tick against the track, with marks and lines that pass at the same places |
| AC-12 | headless | A scan that is slow, as the tests of spec M3-5 for AC-22 have it: ticks against the lines of the lower pane in each frame. A stopped chip. A watched file |
| AC-13 | headless | Each of the three, with a chip that matches every second line |
| AC-14 | headless | The example. Two marks on lines next to each other in a log of 1,000,000 lines: one tick. Every second line marked in a log of 100,000: no two overlap. The number of ticks against the height of the track |
| AC-15 | headless | The table file of spec M3-2 with marks and a chip, split. A new log of 10,000 lines |
| AC-16 | headless | Each of them: the ticks before and after against what they should stand for. A cut of a watched file to 0 and 5,000 new lines |
| AC-17 | headless | The example, with `app::watch_files` |
| AC-18 | headless | `Frame` with and without marks and chips, at the same position: bounds of track, thumb, text area and rows |
| AC-19 | headless | `Ui::settle` after a mark and after a chip has scanned, then 30 frames that change nothing |

No test has a timing limit.

## Constraints and notes

Interface, so that tests and code agree:

```rust
// log_view.rs
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TickKind {
    /// Marked lines. Painted in `Frame::mark_color`.
    Mark,
    /// Lines that pass the chips. Painted in `Frame::strip_color`.
    Pass,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tick {
    pub kind: TickKind,
    /// Inside `Frame::track`.
    pub bounds: Bounds<Pixels>,
}

pub struct Frame {
    /// What the scrollbar at the right shows of marks and of lines that
    /// pass. From top to bottom within a kind.
    pub ticks: Vec<Tick>,
    // ...
}
```

- `LogView` already knows the marks and the lines with strips: the ticks come from those. It stays plain gpui and knows nothing about chips or files.
- The thumb is painted over the ticks, so that it can always be seen. Its color lets them show through.
- Over the scrollbar the pointer is an arrow, as today.
- Which line a press goes to is asked of the marks and of the lines that pass, around the point of the log that has its place at the pointer. It needs no list of the lines of a tick.
- No new dependency. `skylog-core` may get what the ticks need, with tests of its own kind, if its public names of today stay.

Two findings of the review of spec M6-2, to correct with this spec:

- `app::init` puts an empty list in place of the rules through `set_rules`, which counts as a change and saves. It must make the rules without a change, so that it can never write over the file of the user.
- `--bench` and `--lines` read the rules of the user too. With either, the app has no rules and reads and writes no file for them.

Checked in review and not by tests:

- The ticks cost about the same for any number of marks and of lines that pass, and for any number of lines: nothing goes through the lines or the marks one by one, and no more than a few thousand ranges are asked for in a frame.
- A frame in which neither the marks, nor the lines that pass, nor the size of the track, nor the number of lines changed does not compute the ticks again.
- A frame without marks and without strips costs what it cost before this spec.
- The two findings above.

When the code is finished:

- Add a group `minimap` to `cargo bench -p skylog`: at 2560x1440, the log of `scroll` with a mark on every 1,000th line and a strip for every 100th, down by 3.5 px and by a page. Then the same with the lines of the strips given anew before each frame, as while a scan runs. 8.3 ms per frame is the limit for all four. Describe it in AGENTS.md, "Speed".
- Run `cargo bench -p skylog --bench scroll` against a baseline saved before the change. No bench of before may get more than 20 % slower.
- Look at the running app through the `driver` feature, with `HOME` set to a folder of its own. Screenshots in light and dark mode: a log of 100,000 lines, split, with a chip that passes lines in three places and five marks; the same in place; the thumb over ticks; and the 8 GB file of the benches, or a copy, with the chip `ERROR`. Say so if the app could not be started.

Give the numbers in the final answer.

Then update the docs:

- README.md: in the sections about marks and about chips: what the scrollbar shows, in which pane and in which half, and that a press on a tick goes to its line.
- PLAN.md: the numbers. The row of M6: that it is done with this spec.

## Open questions

None.
