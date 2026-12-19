---
id: M3-5
title: Color what the chips match, and mark the lines that pass
status: approved     # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/3
---

## Problem

A chip has a color, but the log does not use it: in a shown line, the reader has to find by eye what the chip matched. And the upper pane, with all lines, does not tell which of them pass the chips and which do not, or why.

## Goal

In every line on screen, what a chip matches has the color of the chip behind it. In the upper pane, a strip at the left edge marks the lines that pass.

This is spec 5 of 5 for milestone M3.

## Non-goals

- Choosing the color of a chip, and coloring a whole line: highlighters are M6.
- Find with its own highlight: M4. Marks set by the user, and a minimap: M6.
- A strip in the lower pane or in place, where every line passes.
- Colors for the text itself, and ANSI colors.
- Exact colors in a line that is longer than what is searched: see AC-4.
- The memory and scan speed findings of the run of spec M3-3, and the minor findings of the reviews of specs M3-3 and M3-4.

## Acceptance criteria

Lines have the numbers on screen, counted from 1. Columns are counted from 0, and a range `5..10` is columns 5 to 9. The **shown lines** are as in spec M3-2. The **scanned part** of a line is its first `LINE_LIMIT` bytes (4 MB), which is all a scan looks at. A column is **colored** if a `Highlighted` of its row covers it. The examples use the file of AC-10 of spec M3-2:

| Line | Text |
| --- | --- |
| 1 | `INFO start` |
| 2 | `ERROR disk a.b` |
| 3 | `DEBUG axb` |
| 4 | `WARN slow ERROR` |
| 5 | `INFO error disk` |
| 6 | `DEBUG idle` |

The places of matches, in `skylog-core`:

- **AC-1**: `Pattern::find` gives the places in a text that match, as ranges of bytes: all of them, from left to right, none overlapping and none empty. For a regex they are those of `find_iter` of the crate `regex`, without the empty ones. For a text, also in any case, the search goes on after the end of each match: `aa` in `aaaaa` is at `0..2` and `2..4`.
- **AC-2**: `LineSource::matched(index, pattern, columns)` gives the columns of line `index` that the pattern matches, among `columns`: for each match of `Pattern::find` in the bytes of the line, the columns of every character that has at least one byte in it. The ranges come from left to right, none overlapping and none empty, and lie in `columns`. For line 5 of the file, a text `error` in any case, and columns `0..400`, it is `5..10`. For columns `7..9` it is `7..9`.
- **AC-3**: A tab in a match gives all the columns the tab takes, a character that is two columns wide gives both, and a character without a width gives none. Bytes that are not UTF-8 are matched as a scan matches them, and give the column of the U+FFFD that is drawn for them. A match without columns gives nothing.
- **AC-4**: Only the **near part** of a line is searched: its characters that lie at least partly in the columns from `MATCH_MARGIN` (1,000) before `columns` to 1,000 after. Matches are those `Pattern::find` gives when it starts at the start of the near part and stops at its end, so each lies completely in it. `^`, `$`, `\b` and the like see the line around the near part, at both of its ends: `^` matches only at the start of the line, and an assertion at the end of the near part sees the text that follows it. So for a line of 100,000 digits and the regex `^\d+`, columns `0..400` give `0..400`, and columns `50000..50400` give nothing; and for a line of 3,000 `a` and the regex `a+\b`, columns `1500..1600` give nothing, because `\b` does not hold at the end of the near part. If the near part is the whole line, the result is exact.
- **AC-5**: Nothing after the scanned part of a line is matched, and `$` matches at the end of the scanned part.
- **AC-6**: `matched` gives `None` past the last line and for a line that can no longer be read, and no ranges for empty `columns`. A `FileLog`, a `SyntheticLog`, the default of the trait and a `Filtered` give the same for the same line.

Colors in the log:

- **AC-7**: In every row on screen, the columns that a chip matches, as AC-2 to AC-5 say for the columns on screen, are colored for that chip: with the hue, saturation and lightness of the chip (`MainView::chip_color`), and an opacity above 0 and below 1 that is the same for all chips. With the chip include `error`, line 2 is colored at `0..5`, line 4 at `10..15`, line 5 at `5..10`, and nothing else is.
- **AC-8**: This holds in every pane: the only pane, the upper and the lower pane, and in place. In the upper pane and the only pane it holds for all lines, also those that do not pass.
- **AC-9**: A chip that excludes colors as one that includes. With the chips include `error` and exclude `disk`, split: line 2 is colored at `0..5` and `6..10` and line 5 at `5..10` and `11..15`, each in the color of its chip, in the upper pane. The lower pane shows line 4, colored at `10..15`.
- **AC-10**: Where chips overlap, the column has the color of the chip that comes later in the bar. With the chips `error` and then `or d`, line 2 is colored at `0..3` for the first and `3..7` for the second, and line 5 at `5..8` and `8..12`.
- **AC-11**: Colors do not wait for a scan. In the first frame after a chip is on, the rows on screen are colored, also lines the scan has not looked at. A chip that scans, is stopped, or shows `(incomplete)` colors as any other.
- **AC-12**: A chip that is off colors nothing. With no chip on, no row has a `Highlighted`.
- **AC-13**: Colors follow the chips in the frame after a chip was added, switched, changed or removed, and when another file is opened. A chip that was changed colors what it matches now, in the color it keeps.
- **AC-14**: Colors change nothing else in a row: the line number, the pieces of the text, their places and the color of the text are as without chips.
- **AC-15**: `Highlighted::bounds` is where its columns are drawn: as high as the row, from the left edge of its first column to the right edge of its last, to 1 pixel, and inside the text area of the frame. When the log is scrolled sideways, a color stays with its text, and a match that is partly outside is colored where it is visible.
- **AC-16**: A selection is as today, with the same `Row::selected`, and the colors under it stay. Copying gives the same text as without chips.
- **AC-17**: In a line of 2,000,000 columns, scrolled sideways to column 1,000,000, a text that stands there is colored, and a regex that starts with `^` colors nothing there.
- **AC-18**: A line that can no longer be read has no colors, and nothing panics.
- **AC-19**: A generated log (`--lines`) is colored too.
- **AC-20**: When the system changes between light and dark, the colors in the log stay those of the chips.

The strip:

- **AC-21**: While the window is split and the lower pane is on screen, each row of the upper pane whose line is one of the lines of the lower pane in that frame has a strip, `Row::strip`: 3 pixels wide at the left edge of the pane, as high as the row, and left of the line number without touching it. With the chips of AC-9, only line 4 has one.
- **AC-22**: So a line gets its strip only when the lower pane has it: while a scan runs, strips come as the lines come, and with a stopped chip, lines after the stop have none.
- **AC-23**: No row has a strip in the lower pane, in place, and while no chip is on.
- **AC-24**: Strips move nothing: line numbers and text are where they are without strips, in both panes.
- **AC-25**: The color of the strips, `Frame::strip_color`, is the color `primary` of the theme, and follows a change between light and dark.

## Test plan

Tests of AC-1 to AC-6 are unit tests in new files in `crates/skylog-core/tests/`. All others are headless, in new modules of the one binary `crates/skylog/tests/suite`. Existing tests stay as they are.

How to see things:

- **Colors**: `row.highlights` of `LogView::frame`, for each pane. Ranges that touch may be one `Highlighted` or two, so compare by column: the color of each column on screen, or none. The same for `matched`: compare the set of columns.
- **Which chip**: hue, saturation and lightness of `Highlighted::color` against `MainView::chip_color(n, cx)`.
- **Colors without chips**: a `LogView` on a source of the test, as in `log_view.rs`, with `set_highlights`. Good for long lines, tabs, and overlaps.
- **The strip**: `row.strip` and `frame.strip_color` of the upper pane. The left edge of the line number is `frame.text.left()` less 10 pixels less the width of `row.number`.
- **Near part**: keep what a test checks at least 100 columns away from both of its ends, because a pane may ask for a few more columns than it shows.

Files, waiting, the endless scan, stopping and the huge file are as in the test plans of specs M3-2 to M3-4.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | unit | A text with and without case, `aa` in `aaaaa`, a regex with alternatives, `x*` and `\b`: no empty range. Against `find_iter` of `regex` for some regexes. Bytes that are not UTF-8 |
| AC-2 | unit | The examples. Two matches in one line. `columns` that cut a match on each side, and that hold no match |
| AC-3 | unit | A tab at column 3 inside a match. `日本` matched as a whole and by one character. `e` with U+0301 after it. The byte 0xFF with the regex `(?-u)\xFF`. A match of only U+200B |
| AC-4 | unit | The digits example. The `a+\b` example, and the same regex on a line of 1,200 `a` from columns `0..400`, whose near part is the whole line: `0..1200`. A line of 100,000 columns with `needle` at 50,000, and one that straddles the start of the near part: not given. `\bab` in `xabab…`. A line of 1,500 columns from column 0: exact |
| AC-5 | unit | A `FileLog` with a line of 4 MB and 1,000 bytes, `needle` before and after the limit, and `e$` with an `e` as the last byte of the scanned part. At most 5 MB |
| AC-6 | unit | Each kind of source on the same 100 lines, for three patterns. Index `line_count()`. A file cut to 0 bytes. `5..5` |
| AC-7 | headless | The example, column by column for all six lines. Two chips: two different colors, the same opacity |
| AC-8 | headless | The same chip in each of the four panes |
| AC-9 | headless | The example, both panes |
| AC-10 | headless | The example. The same chips added in the other order |
| AC-11 | headless | The endless scan: scroll to a line far past what was looked at. A stopped chip. A file cut as for AC-36 of spec M3-2 |
| AC-12 | headless | Two chips, one switched off, then both |
| AC-13 | headless | Each of them. A chip changed from `error` to `disk`: the columns, and the color before and after |
| AC-14 | headless | The rows of a log of 1,000 lines with and without three chips: `number.text`, the text and `left` of each piece |
| AC-15 | headless | The bounds against `frame.text`, `column_width` and `row.top`. Scrolled sideways by 3 columns, and by half a column. A match cut by the left edge |
| AC-16 | headless | A selection over a colored word: `selected` with and without the chip. Cmd-A and Cmd-C |
| AC-17 | headless | A file of 2 MB with one line. Through a chip, and in a pane of its own |
| AC-18 | headless | As for AC-36 of spec M3-2, then scroll to lines that cannot be read |
| AC-19 | headless | 1,000 lines against `SyntheticLog::line` and `Pattern::find` |
| AC-20 | headless | `Theme::change` in both directions |
| AC-21 | headless | The example. A log of 100,000 lines with a chip that every 1,000th line matches: the rows with a strip against the lines of the lower pane. The bounds of a strip. Two lines in a row: the strips touch |
| AC-22 | headless | The endless scan: scroll the upper pane far past what was looked at. The same, stopped |
| AC-23 | headless | Each of them, and after Cmd-Option-S there and back |
| AC-24 | headless | `frame.text.left()` and the numbers of both panes with and without a chip on |
| AC-25 | headless | Light and dark |

No test writes more than 20 MB. No test has a timing limit.

## Constraints and notes

Interface, so that tests and code agree:

```rust
// skylog-core: filter.rs
/// How many columns before and after the asked ones `LineSource::matched`
/// looks at.
pub const MATCH_MARGIN: u64 = 1000;

impl Pattern {
    pub fn find(&self, text: &[u8]) -> Vec<Range<usize>>;
}

// skylog-core: source.rs
pub trait LineSource {
    /// With a default that takes the line from `line`.
    fn matched(&self, index: u64, pattern: &Pattern, columns: Range<u64>)
        -> Option<Vec<Range<u64>>>;
}

// skylog: log_view.rs
pub struct Highlight {
    pub pattern: Pattern,
    pub color: Hsla,
}

/// The lines that get a strip, by their index in the source.
pub struct Strips {
    pub lines: Matches,
    pub color: Hsla,
}

pub struct Highlighted {
    pub columns: Range<u64>,
    pub bounds: Bounds<Pixels>,
    pub color: Hsla,
}

pub struct Row {
    // as today, and:
    /// What is colored in this row, without overlaps.
    pub highlights: Vec<Highlighted>,
    pub strip: Option<Bounds<Pixels>>,
}

pub struct Frame {
    // as today, and:
    pub strip_color: Hsla,
}

impl LogView {
    /// What to color in every line. Later ones lie over earlier ones.
    pub fn set_highlights(&mut self, highlights: Vec<Highlight>, cx: &mut Context<Self>);
    pub fn set_strips(&mut self, strips: Option<Strips>, cx: &mut Context<Self>);
}
```

- `LogStyle` keeps its fields as they are: three test files and the bench build it field by field.
- `LogView` stays plain gpui and knows nothing about chips: it gets patterns with colors, and lines with a color.
- `skylog-core` never depends on gpui. What is public in it today stays, and its tests stay as they are.
- No new key, menu item or text.

Checked in review and not by tests:

- Only lines on screen are searched, and only in their near part. No line is read as a whole for its colors, also not through `Filtered` or the filtered log of `main_view.rs`: both hand `matched` on to the log they show.
- The UI thread never waits for a scan, a file or a long computation. The work for colors in a frame depends on what is on screen, not on the length of the log or of a line.
- Whether a row gets a strip is looked up, with `contains`, not by walking the lines.
- When no chip is on, a frame costs what it costs today.
- When nothing scans and nothing is scrolled, nothing goes on redrawing.

The coder adds a group `colored` to the bench `scroll` of `skylog`, at 2560x1440, each case with eight highlights that match in every line: the log of the group `scroll` down by 3.5 px and by a page, and the line of 100 MB sideways by 3.5 px. AGENTS.md names it.

When the code is finished:

- Run `cargo bench -p skylog --bench scroll` and `cargo bench -p skylog-core --bench filter` against baselines saved before the change (see AGENTS.md). No bench may get more than 20 % slower, and every case of `colored` stays under 8.3 ms.
- Look at the running app through the `driver` feature, with the 8 GB file of the benches, and take screenshots in light and dark mode (its command `appearance`): eight chips that all match on screen, two chips that overlap, an include and an exclude chip split, a selection over colored text, and in place. Check that text can be read on each of the eight colors, that a selection can be told from a color, that the strip can be seen and does not look like the border between the panes or a scrollbar.
- With that file split and the chips include `INFO` and exclude `took 4\d{3}ms` as regex: `draw_time` of both panes together while they scan, and while each pane is scrolled by a page per frame. No frame may take more than 8.3 ms. Then memory (`footprint -p PID`) against the same on `main`: it may not be more.

Give the numbers in the final answer, and say so if the app could not be started.

Then update the docs:

- README.md: that chips color what they match, in all panes, and the strip in the upper pane.
- PLAN.md: in the row of M3, that coloring is done with this spec, and M3 with it.
- AGENTS.md: the group `colored` under Speed.

One new dependency, in `skylog-core` only: `regex-automata` 0.4 (already in `Cargo.lock` as a dependency of `regex`), so that a search can be bounded to the near part while `^`, `$`, `\b` and the like still see the whole line, as AC-4 asks. The coder adds it to `Cargo.toml`, with the features it needs and the version pinned as the other dependencies are. No other new dependency, in any crate.

How `Pattern` searches inside is up to the coder: only `Pattern::find` is part of the interface above.

## Open questions

None.
