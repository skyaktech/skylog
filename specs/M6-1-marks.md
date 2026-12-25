---
id: M6-1
title: Mark lines, and jump between the marks
status: implemented  # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: low            # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/6
---

## Problem

A line that matters is lost as soon as the user scrolls on. To come back to it they must remember its number, or search for it again.

## Goal

The user marks lines, by a click in a margin at the left of the line numbers or by Cmd-D. A marked line has a dot there, in every pane that shows it. Cmd-] and Cmd-[ go to the next and the previous mark.

This is spec 1 of 3 for milestone M6. Highlighters and the minimap follow.

## Non-goals

- Marks that change what the chips let pass: a marked line that no chip lets pass is not in the lower pane. A view of the marked lines only.
- Marks on the scrollbar: the minimap, spec 3 of M6.
- Keeping marks for the next start: M7.
- Keeping marks when the file is loaded again, or when another file is opened.
- A name, a note or a color of its own for a mark. Copying the marked lines.
- A number of marks in the status bar. Items that are grey while there are no marks.
- The three keys while a text field has the keys: gpui-kit binds Cmd-] and Cmd-[ there. The menu items work.
- Marking by a drag along the margin.

## Acceptance criteria

Lines have the numbers on screen, counted from 1. The **upper** and the **lower pane**, **split** and **in place** are as in spec M3-3. The **active pane** is the search pane of spec M4-2: the pane that has the keys, or had them last while something else has them, or the upper pane if that one is gone. Its **place** is as in spec M4-2, before AC-11 there.

A **mark** belongs to a line of the log, by its number. A log has one set of marks, for all its panes.

The **margin** of a pane is the 16 pixels at its left edge, as high as its rows.

The **lines of a selection** are, for a selection of whole lines, those lines. For any other, they are the lines of which Cmd-C would copy a character or the line ending.

The examples use the file of AC-10 of spec M3-2, `table.log`:

| Line | Text |
| --- | --- |
| 1 | `INFO start` |
| 2 | `ERROR disk a.b` |
| 3 | `DEBUG axb` |
| 4 | `WARN slow ERROR` |
| 5 | `INFO error disk` |
| 6 | `DEBUG idle` |

The margin and the dot:

- **AC-1**: Every pane has the margin, `Frame::marks`, with and without marks, for a file and for a generated log. No line number and no text reaches into it. Between the numbers and the text everything is as before this spec.
- **AC-2**: Each row of a marked line has a dot, `Row::mark`: a circle 8 pixels wide, in the middle of the margin and of the height of the row. Rows of other lines have none. A new log has no marks.
- **AC-3**: The dot is in every pane that shows the line: with line 2 marked and the include `disk`, split, the row of line 2 has it in the upper and in the lower pane, and in place the one pane has it.
- **AC-4**: The dot does not overlap the strip of spec M3-5, and neither moves the other: a line that is marked and passes has both.
- **AC-5**: The color of the dots, `Frame::mark_color`, is the color `foreground` of the theme, and follows a change between light and dark.
- **AC-6**: Marks move nothing: after any change of the marks each pane has its position, its sideways position and its selection, and the left and the right text of the status bar are as before.

Marking by the mouse:

- **AC-7**: A press of the left button in the margin, on a row, marks the line of that row, or takes its mark away if it has one. `MainView::is_marked` and `MainView::mark_count` tell so at once, and the next frame shows it in every pane.
- **AC-8**: Each press counts: a double click leaves the line as it was. Shift, and a drag after the press, change nothing about it: a drag from the margin selects nothing and marks no other line.
- **AC-9**: Such a press does nothing else, but that its pane has the keys afterwards: no selection changes, no pane scrolls, in the lower pane it does not move the upper pane, and it does not switch `Follow` off. A Shift-click on the text after it selects from where it would without the press. The press is no click for AC-14, and none for the place.
- **AC-10**: A press in the margin below the last row, and a press of another button, do nothing.
- **AC-11**: A press on a line number is as before this spec: it selects the line.

Marking by the key:

- **AC-12**: The window has a menu `Marks`, after `Go`, with the items `Toggle Mark`, `Next Mark`, `Previous Mark` and `Clear All Marks`, in this order. Cmd-D, Cmd-] and Cmd-[ do what the first three do while a pane has the keys. The items work also while the filter field or the find field has the keys, which stay there with their text. Without a log, or while a dialog of the app is open, keys and items do nothing.
- **AC-13**: `Toggle Mark` marks the lines of the selection of the active pane. If each of them is marked already, it takes their marks away instead. With lines 2 to 4 selected and line 3 marked, it marks 2 and 4. Once more, and none of the three is marked.
- **AC-14**: With nothing selected there, it does the same for the line where the last click in the active pane selected nothing, if that line is at least partly visible. Otherwise it does nothing.
- **AC-15**: In the lower pane and in place, only the lines shown count: with the include `disk` and a selection from line 2 to line 5 in the lower pane, lines 2 and 5 get a mark, and 3 and 4 none.
- **AC-16**: It works for any number of lines: in a generated log of 1,000,000,000 lines, Cmd-A and Cmd-D mark every line, `mark_count` is 1,000,000,000, the rows on screen have dots at the start, in the middle and at the end of the log, and Cmd-D once more leaves no mark.
- **AC-17**: `Clear All Marks` takes every mark away, whatever is selected.

Going to a mark:

- **AC-18**: `Next Mark` goes, in the active pane, to the first marked line shown there after the line of its place. If the place is the start of the top line, as nothing is selected and no click counts, that line counts too. With the marks 2 and 5, nothing selected and the log at its start: line 2, then 5.
- **AC-19**: `Previous Mark` goes to the last marked line shown there before the line of the place: from line 5 to 2.
- **AC-20**: Past the last mark, `Next Mark` goes on from the start of the log, and `Previous Mark` before the first from its end: from 5 to 2, and from 2 to 5. With one mark, both go to it each time.
- **AC-21**: Going there is as `Go to Line`, AC-11 to AC-13 of spec M2-4: the line is in the middle of the rows, or as near as scrolling goes, selected as a whole line in place of any selection, and the pane does not move sideways. While split, the other pane follows as in AC-19 of spec M4-2. The keys stay where they are.
- **AC-22**: Marks in lines the active pane does not show are skipped: with the marks 2, 3 and 5 and the include `disk`, `Next Mark` in the lower pane goes from 2 to 5, and in the upper pane from 2 to 3. If the pane shows no marked line, nothing changes.
- **AC-23**: `Next Mark` and `Previous Mark` switch `Follow` off when they take a pane away from its end, as `Go to Line` does in AC-19 of spec M5-3. Marking never does.

What keeps the marks, and what does not:

- **AC-24**: Marks stay when chips are added, switched, changed or removed, when the mode is switched, when the find bar comes or goes, and when the window is resized.
- **AC-25**: Marks stay when lines are appended to a watched file, also the mark of a last line without a line ending whose text changes.
- **AC-26**: When a watched file is loaded again, after it was cut, rewritten or replaced, and when another file is opened, no line is marked: `mark_count` is 0 and no row has a dot.
- **AC-27**: A second window has marks of its own, also on the same file.
- **AC-28**: After a change of the marks the window comes to rest: it draws no more frames until something changes.

## Test plan

All tests are headless, in new modules of the one binary `crates/skylog/tests/suite`, with names that start with `marks_`. Use the helpers of `filter_ui.rs`, `split_ui.rs`, `find_ui.rs` and the `follow_*` modules.

- **A press in the margin**: at the middle of `Row::mark` if the row has a dot, and else at the same place of its row: the middle of `Frame::marks` sideways, the middle of the row in height.
- **Dots**: by line number, from `Frame::rows` of each pane.
- **Watched files**: as the `follow_*` modules do, with `app::watch_files`.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | headless | Width and place of `Frame::marks` in both panes and in place. The left edge of the widest number is not left of its right edge. `Frame::text` minus the number and 10 pixels of padding, as `on_number` of `filter_ui.rs` has it. A generated log |
| AC-2 | headless | Size and place of the dot against the margin and the row. A row that is partly hidden at the top |
| AC-3 | headless | The example, split and in place |
| AC-4 | headless | The bounds of strip and dot of the same row. The strips with and without marks |
| AC-5 | headless | In light and in dark, and after a change between them |
| AC-6 | headless | Scrolled down and sideways with a selection, in both panes. After a press in the margin, Cmd-D and `Clear All Marks` |
| AC-7 | headless | In the upper pane, the lower pane and in place. Mark, then take it away |
| AC-8 | headless | A double click. Shift. A drag from the margin over three rows and into the text |
| AC-9 | headless | Each of them. `Follow` on, at the end of the log |
| AC-10 | headless | A log of 3 lines in a high window. The right button |
| AC-11 | headless | `click_number`, the selection, no mark |
| AC-12 | headless | `menu_items`. Each key in each pane. Each item with the keys in each field. Without a log. With `Go to Line` open |
| AC-13 | headless | The example. A selection of some characters in one line, of words over two lines, of whole lines |
| AC-14 | headless | A click on the text, then Cmd-D. The same after scrolling the line away. A new log without a click |
| AC-15 | headless | The example, and in place |
| AC-16 | headless | The example. `is_marked` for the first, a middle and the last line |
| AC-17 | headless | Marks made in both ways, a selection, then the item |
| AC-18 | headless | The example. From a selection, from a click, and from the top line that is marked itself |
| AC-19 | headless | The example. With the log at its start and nothing selected: AC-20 holds |
| AC-20 | headless | Both ways, and one mark |
| AC-21 | headless | A log of 10,000 lines with marks far apart. The selection, the place of the line, the sideways position. Split: the other pane, from each pane. The keys in the filter field, by the item |
| AC-22 | headless | The example. A chip that lets no marked line pass |
| AC-23 | headless | A log of 10,000 lines, `Follow` on, a mark in the middle. A mark made at the end |
| AC-24 | headless | Each of them, with three marks |
| AC-25 | headless | A watched table file: marks, then appends. Line 7 `WARN ha` marked, then `lf\n` |
| AC-26 | headless | A cut to 0, another file renamed over the path, and Cmd-O on another file |
| AC-27 | headless | Two windows on the table file |
| AC-28 | headless | `Ui::settle` after each way to change marks, then 30 frames that change nothing |

No test has a timing limit.

## Constraints and notes

Interface, so that tests and code agree:

```rust
// app.rs
actions!(skylog, [/* ... */ ToggleMark, NextMark, PreviousMark, ClearMarks]);

// main_view.rs
impl MainView {
    /// How many lines of the log are marked. 0 without a log.
    pub fn mark_count(&self) -> u64;
    /// Whether the line is marked. Counted from 0, in the log, not in what
    /// a pane shows.
    pub fn is_marked(&self, line: u64) -> bool;
}

// log_view.rs
pub struct Frame {
    /// The margin for marks, at the left edge of the pane.
    pub marks: Bounds<Pixels>,
    pub mark_color: Hsla,
    // ...
}

pub struct Row {
    /// The dot, if the line is marked.
    pub mark: Option<Bounds<Pixels>>,
    // ...
}
```

- The keys: `cmd-d`, `cmd-]`, `cmd-[`, in the key context of the pane.
- The margin takes the place of the 10 pixels of padding at the left of the line numbers. So numbers and text start 6 pixels further right than today: `Frame::text` begins 16 pixels, the width of the widest number and 10 pixels from the left edge of the pane.
- Tests of earlier specs stay as they are. One that fails only because of those 6 pixels, as it has a sum of pixels of its own, may be corrected by that shift and nothing else. Name each in the final answer.
- The menus `Edit` and `Go` keep their items: tests of earlier specs compare them.
- `LogView` stays plain gpui and knows nothing about files or chips. It is told which lines have a mark, and tells of a press in its margin.
- Over the margin the pointer is an arrow, as over the line numbers.
- No new dependency. `roaring` is in `skylog-core` already. `skylog-core` may get what the marks need, with tests of its own kind in `crates/skylog-core/tests/`, if its public names of today stay.

Checked in review and not by tests:

- The UI thread never goes through the lines or the marks one by one: marking a selection of a billion lines, asking whether all of them are marked, and a jump among a million marks of which the pane shows none all take about no time. Marks of a billion lines take little memory.
- A frame asks only for the rows on screen whether they are marked.
- Nothing is drawn or computed for marks while there are none.

When the code is finished:

- Run `cargo bench -p skylog --bench scroll` against a baseline saved before the change. No bench may get more than 20 % slower.
- Look at the running app through the `driver` feature. Screenshots in light and dark mode: marks in a split window with two chips, a marked line that is selected, a marked line with a strip, and the smallest window. Say so if the app could not be started.

Then update the docs:

- README.md: a section about marks, with the margin, the keys, what `Next Mark` skips, and that a file that is loaded again loses them. The keys in the list of keys.
- PLAN.md: the row of M6: that marks are done with this spec.

## Open questions

None.
