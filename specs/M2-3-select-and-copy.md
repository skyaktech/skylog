---
id: M2-3
title: Select and copy text
status: implemented     # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/2
---

## Problem

Text in the log cannot be selected, so an ID, an IP address or a stack trace has to be typed off the screen.

## Goal

The mouse selects characters, words and whole lines, also across many screens. Cmd-C copies them as they are in the file, up to 100 MB.

This is spec 3 of 4 for milestone M2.

## Non-goals

- Selecting with the keyboard, except Cmd-A. There is no text cursor.
- A context menu, dragging the selected text to another app, and several selections at once.
- Saving a selection to a file.
- Showing the size of the selection in the status bar.
- Right-to-left scripts, as in spec M2-2.
- Going to a line, and themes: spec 4 of M2.

## Acceptance criteria

A selection goes from one place in the log to a later one. A place is a line and a column, as in spec M2-2, and lies between two characters. Characters without a width belong to the character before them.

Selecting:

- **AC-1**: Pressing the left button on the text and dragging selects the characters between the place of the press and the place of the pointer, in both directions, within a line and across lines. The place is the edge of a character that is nearest to the pointer. A tab, a wide character such as `要`, and a character with its accents are selected as a whole or not at all.
- **AC-2**: Right of the end of a line, the place is the end of the line. Below the last line, it is the end of the last line.
- **AC-3**: A click without a drag removes the selection. So does a drag that ends at the place where it started.
- **AC-4**: A double-click selects the word under the pointer: all letters, digits and characters of `_-./\+~` in a row. On a space or tab, it selects all spaces and tabs in a row. On anything else, it selects that character. A word is cut 4,096 columns to the left and right of the pointer. Right of the end of a line and below the last line, a double-click selects nothing. Examples:

  | Line | Double-click on | Selected |
  | --- | --- | --- |
  | `user=70205 from 10.0.0.1:8080` | `7` | `70205` |
  | the same | the first `0` of `10.0` | `10.0.0.1` |
  | the same | `=` | `=` |
  | `open /var/log/my-app_1.log, ok` | `app` | `/var/log/my-app_1.log` |
  | `id 3f2b-41aa žćš` | `ć` | `žćš` |

- **AC-5**: A triple-click on the text, and a click on a line number, select the whole line.
- **AC-6**: Dragging from a line number selects all lines from that one to the one at the pointer, as whole lines, in both directions. Dragging after the second press of a double-click goes on by words, and after the third press of a triple-click by lines. The word or line of the press stays selected.
- **AC-7**: Shift and a click on the text move the end of the selection to the pointer, and leave its start where the first press was. It goes on by characters, words or lines, as the selection was made. Without a selection, it starts at the last click. If nothing was clicked yet, it is a click like any other. Shift and a click on a line number select whole lines, from the one of the first press to the one clicked.
- **AC-8**: Cmd-A selects all lines found so far as whole lines. Lines found later are not part of it.
- **AC-9**: While the button is held after a press on the text or on a line number, and the pointer is above or below the rows, the log scrolls on by itself in that direction, and the selection goes along. The further away the pointer is, the faster. It ends at the first or last line, or when the button is released or the pointer is back on the rows.
- **AC-10**: The same goes for a press on the text with the pointer left or right of the text: the log scrolls sideways, within the limits of AC-9 of spec M2-2.
- **AC-11**: These do not change the selection: scrolling in any way, pressing or dragging a scrollbar, other mouse buttons, the click that brings the window to the front, more lines that are found, another size of the window, cancelling the file dialog, and a file that cannot be opened. A newly opened file starts without a selection.

Showing it:

- **AC-12**: In every visible row, the selected part has the selection color behind the text. It goes from the left edge of its first selected character to the right edge of its last one. If the selection goes on in the next line, or if the line is selected as a whole line, it goes to the right edge of the text area. It never covers line numbers or scrollbars.

Copying:

- **AC-13**: Cmd-C puts the selected text on the clipboard as it is in the file: tabs as tabs, control characters as themselves, and U+FFFD for invalid UTF-8. Lines are joined by `\n`, also if they end in `\r\n` in the file. There is no `\n` at the end, also not for whole lines. The selection stays.
- **AC-14**: Without a selection, Cmd-C leaves the clipboard as it is.
- **AC-15**: If the text is larger than 100,000,000 bytes in UTF-8, the clipboard stays as it is, and a dialog of the app says `Cannot copy` and `The selection is larger than 100 MB.` Text of exactly that size is copied.
- **AC-16**: If a selected line can no longer be read, for example because the file was cut shorter, the clipboard stays as it is, and the dialog says `Cannot copy` and `Some of the lines can no longer be read.`
- **AC-17**: What is copied is what was selected when Cmd-C was pressed, also if the selection changes or another file is opened before copying is done. If Cmd-C is pressed again before that, only the later one counts.
- **AC-18**: There is a menu `Edit` with the items `Copy` and `Select All`. They do the same as Cmd-C and Cmd-A.

Very long lines:

- **AC-19**: In a line of 10 MB, scrolled to its end or its middle, dragging, double-clicking and copying work as in a short line.

## Test plan

Core tests are integration tests in `crates/skylog-core/tests/`, in a new file. App tests are a new module of the one binary `crates/skylog/tests/suite`.

Existing tests are changed only where `LogStyle` gets its new field.

Clicks: `pointer_down` of gpui-kit always sends a first press. For the second and third press, dispatch a `MouseDownEvent` with `click_count` 2 or 3, or use `click_with_options`. The click that brings the window to the front has `first_mouse` set. Clipboard: `TestAppContext::read_from_clipboard`. Copying and scrolling by itself may take several frames: advance the clock of the tests and draw frames in a loop, with a guard. For files, wait as described in spec M2-1.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | headless | Press and release left and right of the middle of characters. Forward, backward, one line, several lines, scrolled sideways. Check the copied text, too |
| AC-2 | headless | Also an empty line, and an empty log, where nothing can be selected |
| AC-3 | headless | |
| AC-4 | headless | Every row of the table, spaces and tabs, a word longer than the limit |
| AC-5 | headless | |
| AC-6 | headless | Down, up, and back past the start |
| AC-7 | headless | Before and after the first press, with characters, words and lines, and after scrolling far away in between |
| AC-8 | headless | More lines through `LogView::set_source` |
| AC-9 | headless | Above and below. Compare how far it gets in the same time from near and from far away. It stops on release |
| AC-10 | headless | Left and right, with the limits |
| AC-11 | headless | Every case. The last two through the app |
| AC-12 | headless | `Row::selected`: first, middle and last line of a selection, an empty line, whole lines, and scrolled sideways so that the start or the end is out of sight |
| AC-13 | integration, proptest, for `selection::text` | Content as for AC-3 of spec M2-2, random places, any chunk size. Compare with a naive reference made from `line`. Plus headless: the clipboard after Cmd-C |
| AC-14 | headless | |
| AC-15 | integration with a small limit: below, at and above it, within one line and across lines. Headless once | Headless: `--lines 2000000`, Cmd-A, Cmd-C. This takes some seconds in a debug build |
| AC-16 | integration, and headless once | Cut the file in place after opening it |
| AC-17 | headless | |
| AC-18 | headless | Look the items up in the menus and dispatch their actions |
| AC-19 | headless | A file with a line of 10 MB, half of it scrolled by |

No test writes more than 20 MB.

## Constraints and notes

Interface, so that tests and code agree:

```rust
// skylog_core::source
pub trait LineSource {
    // as before, and
    /// The characters of line `index` that lie at least partly in `columns`,
    /// as they are in the file, with those without a width that follow them.
    /// The default takes them from `line`.
    fn characters(&self, index: u64, columns: Range<u64>) -> Option<Vec<Character>> { /* ... */ }
}

pub struct Character {               // Clone + Copy + Debug + PartialEq + Eq
    pub char: char,
    /// The column where it starts.
    pub column: u64,
    /// How many columns it takes.
    pub width: u64,
}

// skylog_core::selection, new
/// A place between two characters. A column past the end of the line stands
/// for the end.
pub struct TextPosition {            // Clone + Copy + Debug + PartialEq + Eq + PartialOrd + Ord
    pub line: u64,
    pub column: u64,
}

pub const COPY_LIMIT: usize = 100_000_000;

pub enum CopyError {                 // Clone + Copy + Debug + PartialEq + Eq
    TooLarge,
    Unreadable,
}

/// The text between two places, as Cmd-C copies it: the characters that start
/// in the range, with the lines joined by `\n`. At most `limit` bytes.
pub fn text(
    source: &dyn LineSource,
    range: Range<TextPosition>,
    limit: usize,
) -> Result<String, CopyError>;

// skylog::log_view: the actions Copy and SelectAll, and
impl LogView {
    /// From the earlier to the later place. `None` if nothing is selected. For
    /// whole lines, the end is at or past the end of the last line.
    pub fn selection(&self) -> Option<Range<TextPosition>>;
}
/// Sent when copying failed.
impl EventEmitter<CopyError> for LogView {}

pub struct LogStyle {
    // as before, and
    pub selection: Hsla,
}
pub struct Row {
    // as before, and
    /// Where the selection color is, within the text area.
    pub selected: Option<Bounds<Pixels>>,
}
```

- `LogView` stays plain gpui. It sends `CopyError`, and `MainView` shows the dialog, with the same component as for files that cannot be opened.
- The selection color is the one of the gpui-kit theme.
- What is a word is decided in `skylog-core`, where characters and columns are known.
- The keys and the mouse of today keep their meaning. A press on the text does not scroll, as before.
- gpui-kit has its own actions named `Copy` and `SelectAll` for input fields. Keep them apart: the ones here work only while the log has the focus.

Checked in review and not by tests:

- The window keeps drawing and scrolling while a large selection is copied. Nothing on the UI thread takes longer than a frame, except handing the finished text to the clipboard.
- Copying never holds much more than the limit in memory, also if a single selected line is many GB long.
- A selection costs the same however many lines it has. Only visible rows are looked at for drawing it.
- Nothing runs or redraws when the button is not held and nothing is being copied.
- Over the text the pointer is an I-beam, over line numbers and scrollbars an arrow.

When the code is finished:

- Run `cargo bench -p skylog --bench scroll` against a baseline saved before the change (see AGENTS.md). No scroll may get more than 20 % slower.
- In a release build with the 8 GB file of the benches, select a little less than 100 MB, about 790,000 lines, and copy it. Give the time in the final answer.
- Look at the running app through the `driver` feature and take screenshots: part of a line, several lines, whole lines, and a row with tabs, `要` and accents. Check that the color fits the characters, and that selected text can be read in light and dark mode. Say so in the final answer if the app could not be started.

Then update the docs: README.md with the keys and what the mouse does.

No new dependencies.

## Open questions

None.
