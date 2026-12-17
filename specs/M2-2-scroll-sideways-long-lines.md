---
id: M2-2
title: Scroll sideways and show very long lines
status: implemented     # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/2
---

## Problem

Text to the right of the window cannot be reached. Each frame reads and shapes the visible lines as a whole, so a file with one line of 100 MB makes the app stall. Tabs and control characters are drawn however the font happens to draw them.

## Goal

The log scrolls sideways with the trackpad, the keyboard and a scrollbar. A frame reads and shapes only the columns that are visible, so that a line of 100 MB scrolls as smoothly as a short one. Tabs, wide characters and control characters line up in columns.

This is spec 2 of 4 for milestone M2.

## Non-goals

- Word wrap: issue #11. ANSI colors: issue #12. Until then, an escape character is shown as `␛`.
- Select and copy: spec 3 of M2. Going to a line or column, and themes: spec 4 of M2.
- Right-to-left scripts, and characters that a font joins into one sign, such as some emoji. They are shown, but where exactly is not specified.
- A setting for the width of tabs.
- The first look at a line much longer than 100 MB, or on a slow disk. It may take noticeable time, because the line is read once from start to end.
- The longest line of the whole file. It is not known, and not needed.

## Acceptance criteria

Columns, in `skylog-core`:

- **AC-1**: A line is drawn as a row of characters that each take whole columns, counted from 0:

  | Character | Drawn as | Columns |
  | --- | --- | --- |
  | Tab | spaces | up to the next multiple of 8, at least 1 |
  | Other control characters below U+0020 | their picture, U+2400 plus the code: `␀` for NUL, `␍` for a lone `\r`, `␛` for escape | 1 |
  | U+007F | `␡` (U+2421) | 1 |
  | U+0080 to U+009F | U+FFFD | 1 |
  | Wide characters, such as `要` and `😀` | themselves | 2 |
  | Characters without a width, such as combining accents | themselves, right after the character before them. Left out at the start of a line | 0 |
  | All others, and U+FFFD for invalid UTF-8 | themselves | 1 |

  Widths are those of `UnicodeWidthChar::width` in the crate `unicode-width`. Examples: `a\tb` is drawn as `a`, 7 spaces, `b`, and takes 9 columns. `要\tb` is drawn as `要`, 6 spaces, `b`, and takes 9 columns, too. `\x1b[31mred` is drawn as `␛[31mred` and takes 8 columns.

- **AC-2**: `LineSource::part(index, columns)` gives the drawn characters of a line that lie at least partly in the range `columns`, with the characters without a width that follow them. It tells the column of the first one, and how many columns the whole line takes. If no character lies in the range, the text is empty and the column is the start of the range. Past the last line it is `None`.
- **AC-3**: For `FileLog`, with any content, any chunk size from 1 byte up and any range, `part` gives the same as a naive reference: the text of the whole line, drawn by the rules of AC-1, then cut to the range. This holds whatever the order in which parts and lines are asked for.
- **AC-4**: After the file is cut shorter in place, `part` does not panic. It gives either what it gave before or `None`.

Drawing. `W` is the width of one column: the advance of `0` in the font of the log:

- **AC-5**: A character of column `c` starts `c × W` to the right of where column 0 is, in every row, whatever characters are in front of it.
- **AC-6**: Every character that lies at least partly in the visible columns is drawn. For each frame and visible line, `part` is called once, for a range at most 512 columns larger than what is visible, and `line` is not called.
- **AC-7**: Line numbers stay in place when the log is scrolled sideways, and the text never covers them or the scrollbar on the right.

Moving sideways:

- **AC-8**: A wheel or trackpad event moves the log along one axis only: sideways if its sideways distance is larger than the vertical one, else vertically. Sideways, the text moves by exactly the distance of the event, and at column 99,999,000 still by single pixels.
- **AC-9**: The log does not move left of column 0. To the right, it stops where the end of the longest visible line touches the right edge of the text. If it is further right already, it does not move further.
- **AC-10**: Keys:

  | Key | Moves |
  | --- | --- |
  | Left, Right | 10 columns |
  | Option-Left, Option-Right | the number of whole columns that are visible, less 1, but at least 1 |
  | Cmd-Left | to column 0 |
  | Cmd-Right | to where the end of the longest visible line touches the right edge, or to column 0 if that line fits |

  Left, Right, Option-Left and Option-Right keep the limits of AC-9.
- **AC-11**: Nothing else moves the log sideways: not scrolling vertically, not Home and End, not more lines that are found, and not a window that changes its size, even if all visible lines are short and the rows look empty. A newly opened file starts at column 0.

The scrollbar at the bottom:

- **AC-12**: Below the rows there is a scrollbar 12 pixels high, always, so that rows never jump. It reaches from the left edge of the text to the scrollbar on the right. The rows, the line numbers and the scrollbar on the right end above it.
- **AC-13**: It has a thumb if a visible line does not fit, or if the log is not at column 0. The thumb shows the visible part of the range from column 0 to the end of the longest visible line, or to the right edge of the text if that is further right. It is at least 24 pixels long.
- **AC-14**: Dragging the thumb moves the log sideways, and the thumb follows the pointer, also outside the scrollbar, until the button is released. At the left end the log is at column 0, at the right end exactly at the end of that range. A press next to the thumb first centers it on the pointer. A press on the thumb that does not move it does not move the log.

Very long lines:

- **AC-15**: In a file with one line of 10 MB between two short ones, the app shows all three lines, Cmd-Right shows the last characters of the long one, and dragging the thumb to the middle shows the characters that are there.

Also fixed here, found in the review of M2-1:

- **AC-16**: After a click on the status bar, the keys of the log still work.

## Test plan

Core tests are integration tests in `crates/skylog-core/tests/`, in a new file. App tests are modules of the one binary `crates/skylog/tests/suite`.

Existing tests are changed only where this spec contradicts them: what `Row::text` is, that a row holds only the visible part of a line, and the height of the rows, which is 12 pixels less than the pane. In `log_view.rs`, a window that is 12 pixels higher keeps the rest as it is.

In the tests, gpui draws with a made-up font: every character is 0.6 times the font size wide, and those outside the Basic Multilingual Plane, such as `😀`, twice that. So `要` and combining accents do not have the width of their columns by themselves, and show whether the code keeps to AC-5.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | integration, through `part` of the whole range | Every row of the table and every example, tabs at columns 0, 1, 7 and 8 |
| AC-2 | integration | A range that cuts a wide character on either side, one inside a tab, one past the end, an empty one, and an empty line. For `FileLog` and for a source that has only `line` |
| AC-3 | integration, proptest | Content mostly from tabs, control characters, wide and combining characters, parts of them, invalid bytes, `\r\n` and `\n`. Lines of some bytes and of more than 200 KB, chunk sizes from 1 byte to larger than the file, several ranges per line in random order |
| AC-4 | integration | Cut inside a long line, with some parts read before and some not |
| AC-5 | headless | For every character with a width: the left edge of its piece plus `ShapedLine::x_for_index`, to 0.5 pixels. Rows with tabs, `要`, `😀`, an accent and plain text, at column 0 and scrolled |
| AC-6 | headless | A source that notes its calls |
| AC-7 | headless | |
| AC-8 | headless | Both axes in one event, equal distances go vertically. A source whose line has 100,000,000 columns and that makes up its parts |
| AC-9 | headless | Also after scrolling vertically from a long line to short ones |
| AC-10 | headless | Every key, from the middle and at both ends |
| AC-11 | headless | Every case |
| AC-12 | headless | `Frame`, for a log that fits and one that does not |
| AC-13 | headless | No thumb, a thumb because of a long line, and one because only the position is not 0 |
| AC-14 | headless | As the tests of today for the scrollbar on the right |
| AC-15 | headless | The file is indexed on real threads: wait as described in spec M2-1 |
| AC-16 | headless | Click it, then press Down |

No test writes more than 20 MB.

## Constraints and notes

Interface, so that tests and code agree:

```rust
// skylog_core::source
pub trait LineSource {
    fn line_count(&self) -> u64;
    fn line(&self, index: u64) -> Option<String>;
    /// The part of line `index` in these columns, as it is drawn. The default
    /// takes it from `line`.
    fn part(&self, index: u64, columns: Range<u64>) -> Option<LinePart> { /* ... */ }
}

/// Part of a line as it is drawn: no tabs and no control characters.
pub struct LinePart {                // Clone + Debug + PartialEq + Eq
    /// The column of the first character of `text`.
    pub column: u64,
    pub text: String,
    /// How many columns the whole line takes.
    pub line_columns: u64,
}

// skylog_core::scroll
/// What is at the left edge of the text.
pub struct ColumnPosition {          // Clone + Copy + Debug + Default + PartialEq
    pub column: u64,
    /// How many pixels of that column are hidden to the left of the edge.
    /// Less than its width.
    pub offset: f32,
}

// skylog::log_view
impl LogView {
    pub fn column_position(&self) -> ColumnPosition;
    /// Scrolls sideways to a position. It keeps the limits of AC-9, seen from
    /// the position the log has now.
    pub fn scroll_to_column(&mut self, position: ColumnPosition, cx: &mut Context<Self>);
}

pub struct Frame {
    /// The rows, their numbers and the scrollbar on the right. The scrollbar at
    /// the bottom is below it.
    pub bounds: Bounds<Pixels>,
    pub rows: Vec<Row>,
    pub text: Bounds<Pixels>,
    pub track: Bounds<Pixels>,
    pub thumb: Option<Bounds<Pixels>>,
    /// `W`.
    pub column_width: Pixels,
    pub bottom_track: Bounds<Pixels>,
    pub bottom_thumb: Option<Bounds<Pixels>>,
}

pub struct Row {
    pub line: u64,
    pub top: Pixels,
    pub number: ShapedLine,
    /// From left to right, together the visible part of the line.
    pub text: Vec<Piece>,
}

/// Characters shaped together.
pub struct Piece {
    /// The column of its first character.
    pub column: u64,
    /// Its left edge in window coordinates.
    pub left: Pixels,
    pub text: ShapedLine,
}
```

- Everything else public stays as it is. `LineSource::line` keeps giving the text as it is in the file, which copying will need.
- `LogView` stays plain gpui. The widths of characters are known only to `skylog-core`.
- A position is a column and some pixels, never a distance in pixels from column 0: 100 million columns are 720 million pixels, and an `f32` holds whole pixels only up to 17 million. `Viewport` solves the same for lines and can be used for columns too.
- `ShapedLine` with a forced width does not keep to columns for wide characters. Characters that the font does not draw in exactly their columns are put into a piece of their own.
- macOS itself turns the wheel of a mouse sideways while Shift is held. Nothing to do for it.

Checked in review and not by tests:

- For a long line of a `FileLog`, the first `part` reads the line once. What it learns is kept for all snapshots of the log, in a bounded amount of memory, and every later `part` reads only a few blocks, wherever in the line it is. Plain ASCII has a fast path.
- The 64 MiB limit of the block cache still holds. Reading a long line does not keep it in memory as a whole.

The benches, also checked by hand. Save a baseline before changing any code, as described in AGENTS.md:

- `crates/skylog-core/benches/file.rs`, on the file `generate-log --lines 1 --line-bytes 100000000` writes, kept in `target/tmp/` like the other one: the first 400 columns in a newly opened log, limit 50 ms, and 400 columns from a random place after that, limit 1 ms.
- `crates/skylog/benches/scroll.rs`, at 2560x1440: scrolling a log of generated lines sideways, and scrolling a line of 100 MB in a `FileLog` sideways. The limit is 8.3 ms per frame. The scrolls of today must not get more than 20 % slower.

Tried before this spec with throwaway code in a release build on an M4 Max: reading 100 MB and counting its columns took 6 ms for plain ASCII and 130 ms for text with many tabs, Cyrillic and Chinese characters. `line` alone takes 18 ms for such a line today, on every frame.

When the code is finished, look at the running app through the `driver` feature (see AGENTS.md) and take screenshots of a file with tabs, `要`, `😀`, accents, `\x1b[31m` and lines longer than the window, at column 0 and scrolled sideways. Check that columns line up and that nothing is cut off or overlaps. Do the same for the file with one line of 100 MB, at its end.

Then update the docs:

- README.md: the new keys.
- PLAN.md, "Evidence": the new results of the benches.
- AGENTS.md, "Speed": what the benches measure, and the second file in `target/tmp/`.

Dependencies allowed: `unicode-width` 0.2 for `skylog-core`. It is already in `Cargo.lock`. The coder adds it. Nothing else.

## Open questions

None.
