---
id: M2-4
title: Go to a line and follow the system theme
status: implemented     # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: low            # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/2
---

## Problem

A line whose number is known, from a colleague or another tool, can only be found by scrolling. And the log takes its colors once, at the start: when macOS changes between light and dark, the log keeps the old ones.

## Goal

Cmd-L asks for a line number and shows that line, selected, in the middle of the window. The whole window follows macOS between light and dark while the app runs.

This is spec 4 of 4 for milestone M2.

## Non-goals

- Going to a column, to a percentage, or by a relative distance such as `+100`.
- Waiting for a line that is not indexed yet.
- A list of earlier line numbers, or filling the field in advance.
- Choosing light or dark in the app, other themes, and settings for colors or fonts.
- Going back to where the log was before.

## Acceptance criteria

The dialog:

- **AC-1**: With a log open, Cmd-L and the item `Go to Line…` in a new menu `Go` each show a dialog of the app with the title `Go to Line`, an empty text field with the label `Line`, and the buttons `Go` and `Cancel`. The field has the keys: what is typed appears in it without a click.
- **AC-2**: Without a log, Cmd-L and the menu item do nothing. While a dialog of the app is open, they do not show another one.
- **AC-3**: Enter in the field and the button `Go` do the same: they go to the line, or say why not.
- **AC-4**: Escape and the button `Cancel` close the dialog and change nothing: position, selection and status bar are as before.
- **AC-5**: After the dialog was closed in any way, the keys of the log work without a click.
- **AC-6**: Lines are counted from 1, as in the line numbers on screen. Spaces around the number are ignored, and so are commas anywhere in it. In a log of 1,000,000 lines:

  | Typed | Goes to line |
  | --- | --- |
  | `1200` | 1,200 |
  | `1,200` | 1,200 |
  | ` 1200 ` | 1,200 |
  | `007` | 7 |
  | `1` | 1 |
  | `1,000,000` | 1,000,000 |

- **AC-7**: If it cannot go to the line, the dialog stays open with the typed text, the log does not change, and the dialog shows one of these messages:

  | Typed | Log | Message |
  | --- | --- | --- |
  | nothing, only spaces or commas, `0`, `-5`, `+5`, `1.5`, `12:3`, `abc` | any | `Enter a line number, such as 1200.` |
  | a number past the last line | 1,000 lines, not being indexed | `There are only 1,000 lines.` |
  | the same | 1 line, not being indexed | `There is only 1 line.` |
  | the same | no lines, not being indexed | `There are no lines.` |
  | the same | 601 lines found so far, being indexed | `Only 601 lines are indexed so far.` |

  A number too large for 64 bits is a number past the last line. For 1 line and no lines while being indexed, the messages are `Only 1 line is indexed so far.` and `No lines are indexed yet.`
- **AC-8**: The message goes away when the text in the field changes. Each Enter tries again, with the lines found by then, also if the text is the same.
- **AC-9**: Lines found while the dialog is open do not change the typed text, and do not take the keys from the field.
- **AC-10**: If another log comes on screen while the dialog is open, because a file was still being opened, the dialog closes. The new log is at its first line, and has the keys.

Going to the line:

- **AC-11**: The dialog closes, and the middle of the line is in the middle of the rows, to 1 pixel. Near the start and the end of the log, it scrolls only as far as scrolling goes: line 1 is shown with the log at its start, the last line with the log at its end. This also holds if the line was visible already.
- **AC-12**: The line is selected as a whole line, in place of any earlier selection, as after a click on its line number. So Cmd-C copies it, and Shift-click on another line number selects from this line to that one.
- **AC-13**: The log does not move sideways.
- **AC-14**: It works while the file is still being indexed, for every line found so far. Lines found later do not move the log or change the selection.

Light and dark:

- **AC-15**: When the system changes between light and dark while the app runs, the window takes the colors of the gpui-kit theme for it, in both directions, without a click: the log with its line numbers, scrollbars and selection, the status bar, the window without a file, and an open dialog.
- **AC-16**: That changes nothing else: position, sideways position, selection, title, the texts of the status bar, an open dialog with its typed text, and indexing stay as they were.
- **AC-17**: A file opened after such a change has the new colors, also if no log was open before.

## Test plan

All tests are headless, in a new module of the one binary `crates/skylog/tests/suite`. Existing tests stay as they are.

How to see things, tried with a throwaway test on gpui-kit 1.0.0:

- The dialog: the element with the role `Dialog`, its `label()` is the title. The field: the role `TextInput`, with `label()` and `value()`. Type with `window.input("1200", cx)` after `render_frame`. The message: `gpui_kit::base::test_support::texts(window)`, if it is drawn with a `Label`.
- The menu item: look it up in `App::get_menus` and dispatch its action, as for `Open…`.
- The focus comes back to the log some 100 ms of test time after the dialog is gone.
- **The theme.** A window of the tests is always light, and gpui has no way to simulate another appearance. But `simulate_window_decorations_change` also makes the window report its appearance again. So: set the dark theme with `Theme::change`, call it with `Decorations::Server`, run until parked, and the theme has to be light again. This proves that the theme follows the window. That the log follows the theme is checked in both directions with `Theme::change` alone.
- Files that are being indexed: the huge sparse file and the waiting of spec M2-1. Never draw its line 300, which is a gap of 1 GiB: go only to lines up to 200.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | headless | Both ways. Type without a click |
| AC-2 | headless | Without a log, both ways. With the dialog itself open, and with the error dialog of a file that cannot be opened |
| AC-3 | headless | Both ways, for a line that exists and for one that does not |
| AC-4 | headless | Both ways, with a selection and a scrolled log |
| AC-5 | headless | After `Go`, Enter, `Cancel` and Escape. Press Down and check the position |
| AC-6 | headless | Every row |
| AC-7 | headless | Every row, and 2^64. For 601 lines the huge file. The messages for 1 line and no lines while being indexed are checked in review |
| AC-8 | headless | The message goes away on typing. Then: a file of 20 MB, opened and at once asked for its last line, Enter again and again until the dialog closes. It is at the last line |
| AC-9 | headless | A file that is being indexed. Type half of the number, wait for more lines, type the rest |
| AC-10 | headless | `MainView::open_file` and Cmd-L in the same update of the window, so that the file cannot be there yet |
| AC-11 | headless | `LogView::frame`: first, second, middle, second to last and last line, one visible already, and a log that fits the window. Also in a generated log of 1,000,000,000 lines |
| AC-12 | headless | `LogView::selection`, the clipboard, Shift-click on line numbers before and after it |
| AC-13 | headless | A log scrolled sideways |
| AC-14 | headless | The huge file, line 200 |
| AC-15 | headless | As described above. `LogView::style` against the colors of the theme, in both directions |
| AC-16 | headless | Each of them. The dialog with typed text, and the huge file for indexing |
| AC-17 | headless | With and without a log before |

No test writes more than 20 MB.

## Constraints and notes

Interface, so that tests and code agree:

```rust
// log_view.rs
impl LogView {
    /// The fonts and colors it is drawn with now.
    pub fn style(&self) -> &LogStyle;
}
```

The colors of `LogStyle` come from the same colors of the theme as today, see `log_style` in `app.rs`.

- `LogView` stays plain gpui: it knows nothing about the theme or the dialog. The dialog, its field and its buttons come from gpui-kit.
- What was typed is read without `skylog-core`, which does not change.
- The keys of today keep their meaning, in the log and in text fields.
- `--bench` works as before.

Checked in review and not by tests:

- Going to a line costs the same for line 10 and for line 64,000,000.
- The dialog adds no work per frame while it is closed, and nothing polls for the theme.

When the code is finished:

- Run `cargo bench -p skylog --bench scroll` against a baseline saved before the change (see AGENTS.md). No scroll may get more than 20 % slower.
- Look at the running app through the `driver` feature and take screenshots in light and dark mode, with its command `appearance`: a line that was gone to, the dialog, the dialog with a message, and the window without a file. Check that nothing is cut off or overlaps, and that the log has the colors of the status bar around it. Do not change the appearance of the system for this: a person checks the real change by hand before merging.
- With the 8 GB file of the benches open, go to line 64,000,000. Memory stays under 200 MB (`footprint -p PID`).

Give the numbers in the final answer, and say so if the app could not be started.

Then update README.md: Cmd-L in the keys, and that the app follows the light and dark mode of macOS.

No new dependencies.

## Open questions

None.
