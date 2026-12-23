---
id: M4-2
title: Find text in the log, with a find bar and highlighted hits
status: approved     # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/4
---

## Problem

`skylog-core` can search forward and back since spec M4-1, but the app does not use it. A person who wants to jump from one place of a text to the next has to add a chip, which changes what is on screen, and then click from line to line.

## Goal

Cmd-F opens a bar with a text field. The log jumps to the first hit while the text is typed, and Enter, Shift-Enter, Cmd-G and Cmd-Shift-G go to the next and the previous hit, in either pane. All hits on screen are highlighted, and the window never waits for a search.

This is spec 2 of 2 for milestone M4, and ends it.

## Non-goals

- How many hits there are, which one of them is shown, and a list of hits.
- Replacing text, whole words, smart case, and a history of texts.
- Hits in the scrollbar: the minimap is M6.
- Going on with a search when more lines were indexed or passed the chips: it covers the lines there are when it starts.
- Making a chip from the text of the find bar, or the other way round.
- Keeping the text for the next start: M7.
- Hits after the first 4 MiB of a line, and in a very long line a highlight that differs from the hits: see spec M4-1.
- A tab in the field: the field of gpui-kit drops tabs. The regex `\t` finds them.

## Acceptance criteria

Lines have the numbers on screen, counted from 1, and columns count from 0. `4:10..15` is line 4 with the columns 10 to 14. A **hit** is as in spec M4-1. The **upper** and the **lower pane**, **split** and **in place** are as in spec M3-3. The only pane is an upper pane. The **search pane** is the pane that has the keys, or had them last while something else has them, or the upper pane if that one is gone. The **current hit** is the hit a search went to last, while it is still the selection of its pane.

The examples use the file of AC-10 of spec M3-2:

| Line | Text |
| --- | --- |
| 1 | `INFO start` |
| 2 | `ERROR disk a.b` |
| 3 | `DEBUG axb` |
| 4 | `WARN slow ERROR` |
| 5 | `INFO error disk` |
| 6 | `DEBUG idle` |

The bar:

- **AC-1**: With a log on screen, Cmd-F and the item `Find…` show a bar between the panes and the status bar, with a text field with the label `Find`, the toggles `Regex` and `Match case`, and buttons with the accessible labels `Previous`, `Next` and `Close`. The field has the keys. At first it is empty and both toggles are off. Before that there is no bar.
- **AC-2**: The menu `Edit` has the items `Copy`, `Select All`, `Find…`, `Find Next`, `Find Previous`, in this order. `Find Next` does what Cmd-G does, `Find Previous` what Cmd-Shift-G does.
- **AC-3**: Cmd-F, Cmd-G and Cmd-Shift-G work while a pane, the filter field or the find field has the keys. Without a log, or while a dialog of the app is open, they and the three items do nothing.
- **AC-4**: If characters or words within one line are selected in the search pane, are not the current hit, have no control character such as a tab, and are at most 1,000 bytes long, Cmd-F puts them in the field and switches `Regex` off. Otherwise the field keeps the text it had, and the toggles stay. A whole line that is selected, as after a click on its number or Cmd-L, is never put in the field.
- **AC-5**: After Cmd-F the whole text of the field is selected: what is typed next replaces it. This holds while the bar is open already, too.
- **AC-6**: Opening the bar moves nothing: each pane keeps its position, its sideways position and its selection. The same holds for closing it, but a pane that was at the end of the log stays at its end.
- **AC-7**: Escape in the find field and the button `Close` close the bar. The keys are then in the search pane, or stay where they are if they were not in the bar. The current hit stays selected, and Cmd-C copies it.
- **AC-8**: The bar is equally high whatever notice it shows. In a window of 480 pixels, with any notice, all of its controls are inside the window, none overlap, and the field is at least 100 pixels wide.
- **AC-9**: A click on a toggle, on `Previous` or on `Next` leaves the keys where they are.
- **AC-10**: Line breaks at the end of a pasted text are left out, as in the filter field.

Where a search starts. The **place** of the search pane is, in this order:

1. its selection, if the first line of it is at least partly visible. Its start is the start of the selection, its end the end of it. For whole lines, both are the start of the first line;
2. where the last click selected nothing, if that line is at least partly visible;
3. the start of the top line.

- **AC-11**: When the text or a toggle changes, the first hit at or after the **origin** is searched. The origin is the start of the place at the first such change. It stays for the changes after it, until the next or the previous hit is searched, the bar is closed, the search pane is another one, or the user scrolls or selects in it. With nothing selected and the log at its start: `d` goes to `2:6..7`, `disk` to `2:6..10`, `disk a` to `2:6..12`. With all but the `d` deleted, it is `2:6..7` again. `de` then goes to `3:0..2`, and with the `e` deleted back to `2:6..7`.
- **AC-12**: Enter in the field, Cmd-G and `Next` go to the first hit at or after the end of the place. Shift-Enter in the field, Cmd-Shift-G and `Previous` go to the last hit that ends at or before the start of the place. With `error` typed as in AC-11, which is at `2:0..5`, Enter goes to `4:10..15`, then to `5:5..10`, then to `2:0..5`. From there Shift-Enter goes to `5:5..10`, then to `4:10..15`.
- **AC-13**: So the place counts, and not the hit before: after a click on the number of line 3, Cmd-G goes to `4:10..15`. After a click on the number of line 4, too. In a log of 100,000 lines that was scrolled to its middle after a hit near its start, Cmd-G goes to the first hit at or after the top line.
- **AC-14**: `Regex` and `Match case` mean what they mean for a chip. `ERROR` with `Match case` has the hits `2:0..5` and `4:10..15`. `a.b` with `Regex` has `2:11..14` and `3:6..9`, without it only `2:11..14`.
- **AC-15**: With an empty field nothing is searched or highlighted. Emptying it leaves the log where it is. Enter, Shift-Enter and the two buttons then do nothing, and Cmd-G and Cmd-Shift-G do what Cmd-F does.
- **AC-16**: With the bar closed and a text in it, Cmd-G and Cmd-Shift-G open the bar with that text and go to the next or the previous hit. The keys stay where they are.

Going to a hit:

- **AC-17**: The columns of the hit are selected in the search pane, as after a drag over them. If its line was completely visible, the pane does not scroll up or down. Otherwise it goes to the line as in AC-11 of spec M2-4: to the middle of the rows, or as near as scrolling goes.
- **AC-18**: If all of the hit is visible sideways, the pane does not move sideways. Otherwise it goes to column 0 if all of the hit is visible there, or else to where all of it is visible. If the hit is wider than the text area, its first column is visible. This holds for a hit at column 1,000,000 of a line among short lines.
- **AC-19**: While split, the other pane follows as after a press on that line: AC-16 and AC-18 of spec M3-3. It does not get the keys.
- **AC-20**: In the lower pane and in place, only hits in the shown lines count, those found by the chips when the search starts. With the chip include `disk`, `error` in the lower pane has the hits `2:0..5` and `5:5..10`, and the one in line 4 is skipped. In the upper pane, while split, it is not.

Highlights:

- **AC-21**: While the bar is open and its text can be used, every hit on screen is highlighted in every pane, in the frame after the text or a toggle changed, without waiting for a search. All of them have the color `MainView::find_color`, but the current hit has `MainView::current_hit_color` in its pane. When the bar closes, no highlight of it is left.
- **AC-22**: These two colors differ from each other, and from the color of every chip in the log. Where a chip and a hit meet, the hit wins. Everywhere else the colors of chips and the strips are as without the bar.
- **AC-23**: When a selection of the user or of another search takes the place of the current hit, the columns of that hit have `find_color` again.

Notices. The bar has room for one, `find_bar::NOTICE`:

- **AC-24**: It shows one of these, and otherwise nothing:

  | When | Notice |
  | --- | --- |
  | a search runs | `Searching 42%`: the lines searched, of the lines of the log, rounded down |
  | a search went on from the start of the log to get to its hit | `Continued from the start` |
  | the same from its end, going back | `Continued from the end` |
  | there is no hit | `Not found` |
  | there is no hit, and the log is still being indexed, or the search was among shown lines and a chip that is on has not looked at every line | `Not found so far` |
  | a line before the hit cannot be read | `Some lines can no longer be read` |
  | the regex cannot be used | `Invalid regex: unclosed group`, as in the filter bar |

- **AC-25**: `Not found`, `Not found so far` and `Some lines can no longer be read` move nothing and leave the selection as it is.
- **AC-26**: With a regex that cannot be used, nothing is searched or highlighted, and Enter changes nothing. As soon as the text or a toggle makes it usable, it is searched as in AC-11.
- **AC-27**: A notice goes when the next search ends, when the text or a toggle changes, when the bar closes, and when another log comes on screen.

While a search runs:

- **AC-28**: The window works during a search that never ends: the panes scroll and take clicks, chips can be added and removed, and the text can be changed.
- **AC-29**: A change of the text or of a toggle, Escape and `Close` stop the running search. What it would have found is never shown.
- **AC-30**: Going on in the direction of a running search does nothing, so that holding the key cannot start it again and again. Going the other way stops it, and searches from the same place.
- **AC-31**: A search also stops, and its notice goes, when another log comes on screen, when the mode is switched, and when the lower pane or the pane in place is searched and other chips are on than before. Lines that a scan finds meanwhile do not stop it, and its hit is selected in the right line.
- **AC-32**: A search works while the file is still being indexed and while chips scan, among the lines found by its start.

Other logs and the rest:

- **AC-33**: When another file is opened, the bar stays open or closed, with its text and toggles, and hits in the new log are highlighted. Nothing is searched until the next key, and the new log is at its first line with the keys, as today. The earlier file is closed soon, also while a search in it runs.
- **AC-34**: A generated log (`--lines`) can be searched too.
- **AC-35**: The place of the border between the panes is, after the bar was opened and closed, as before, to 1 pixel.
- **AC-36**: When the system changes between light and dark, the bar takes the colors of the theme, and its text, toggles and notice, the running search and the current hit stay as they are.

## Test plan

All tests are headless, in new modules of the one binary `crates/skylog/tests/suite`. Existing tests stay as they are. The one for `status::searching` is a unit test in a new module, too.

How to see things:

- **The bar**: `window.find(find_bar::FIELD)` has role, label, value and focus, as the filter field. Notices: `texts(window)` with `NOTICE` in the path, as for `COUNT`.
- **The current hit**: `LogView::selection` of the search pane. In the lower pane and in place its line counts the shown lines from 0: compare `source().number(line)`.
- **Highlights**: `row.highlights`, column by column, with the helpers of `match_ui.rs`. Compare whole colors with `find_color` and `current_hit_color`, opacity included.
- **Waiting**: searches run on real threads. Wait for the selection or the notice, with the helpers of `filter_ui.rs`.
- **A search that never ends**: the generated log of `u64::MAX` lines and the text `no such text`. Its notice is `Searching 0%`. Never use `Ui::settle` during it, and close the window or the bar at the end of the test.
- Never assert that a search of a file still runs.
- **The huge file** is as in spec M3-2.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | headless | By key and by item. The bounds of the bar against those of the panes and of the status bar |
| AC-2 | headless | Names and order. Each of the two items after a text was typed |
| AC-3 | headless | Each key from a pane, from the filter field and from the find field. Without a log. With `Go to Line` open |
| AC-4 | headless | A word by double-click, in each pane. With `Regex` on before. The current hit of the regex `disk.*`: the field keeps it. A whole line, two lines, a selection with a tab, one of 1,001 bytes |
| AC-5 | headless | Type after Cmd-F, with the bar closed before and open before |
| AC-6 | headless | A scrolled log with a selection, scrolled sideways, split and not. The log at its end |
| AC-7 | headless | Escape from each search pane. `Close` with the keys in the bar, and in a pane. Cmd-C |
| AC-8 | headless | The smallest window, with every notice of AC-24 that a small file gives, and with the longest message found for a regex |
| AC-9 | headless | With the keys in the field, and in a pane |
| AC-10 | headless | `\n` and `\r\n` |
| AC-11 | headless | The examples, typed and deleted key by key. A word selected in line 4: `error` goes there. After a scroll and after a click between two changes |
| AC-12 | headless | The example, by each of the three ways in both directions |
| AC-13 | headless | The examples. A click that selects nothing, in the middle of a hit |
| AC-14 | headless | The examples, and `Match case` switched with the text there |
| AC-15 | headless | Each way with an empty field |
| AC-16 | headless | Both keys, with the keys in a pane |
| AC-17 | headless | A log of 100,000 lines: a hit on screen, one far away, one near each end, one in a line partly above the rows |
| AC-18 | headless | A file with lines of 10 and of 2,000,000 columns: hits at columns 5, 500 and 1,000,000, and back. A hit of 5,000 columns by a regex |
| AC-19 | headless | From each pane. From the upper pane a hit in a line that is shown below, and in one that is not |
| AC-20 | headless | The example in each pane and in place. A chip that matches nothing: `Not found` |
| AC-21 | headless | The first frame after typing, during a search that never ends. Both panes. After closing |
| AC-22 | headless | Eight chips. The chip `error` and the text `or d` |
| AC-23 | headless | A click elsewhere, and Enter |
| AC-24 | headless, and unit for `status::searching` | Every row. The huge file for `Not found so far` while it is indexed, the endless scan for the same in the lower pane. A file cut to 0 bytes. Unit: as for `status::filtering` |
| AC-25 | headless | Position, sideways position and selection of both panes |
| AC-26 | headless | `(`, then `(a)`, and then `(` with `Regex` switched off |
| AC-27 | headless | Each of them |
| AC-28 | headless | Each action |
| AC-29 | headless | A search that never ends, then `INFO`: its hit. After Escape and after `Close`, 30 frames have no new selection, and after Cmd-F there is no notice. That the work itself stops is checked in review |
| AC-30 | headless | A search that never ends: Enter 20 times, the notice stays. Then Shift-Enter: still `Searching` |
| AC-31 | headless | Each of them on a search that never ends. The endless scan with the chip `INFO`: search `ERROR` in the upper pane and `INFO` in the lower while lines come |
| AC-32 | headless | The huge file, within its first 250 lines, and with the chip `first` |
| AC-33 | headless | The bar open and closed. Closed file: as for AC-11 of spec M2-1, with the huge file |
| AC-34 | headless | 1,000 lines, ten hits in a row in both directions against `SyntheticLog::line` |
| AC-35 | headless | The border at its first place and dragged |
| AC-36 | headless | `Theme::change` in both directions, with a hit, and during a search that never ends |

No test writes more than 20 MB. No test has a timing limit.

## Constraints and notes

Interface, so that tests and code agree:

```rust
// find_bar.rs, new: element ids
pub const BAR: &str = "find-bar";
pub const FIELD: &str = "find-field";
pub const REGEX: &str = "find-regex";
pub const MATCH_CASE: &str = "find-match-case";
pub const PREVIOUS: &str = "find-previous";
pub const NEXT: &str = "find-next";
pub const CLOSE: &str = "find-close";
/// The element around the notice. Always there with the bar.
pub const NOTICE: &str = "find-notice";

// main_view.rs
impl MainView {
    /// The color of the hits in the log, as it is in `Highlighted::color`.
    pub fn find_color(&self, cx: &App) -> Hsla;
    /// The color of the current hit.
    pub fn current_hit_color(&self, cx: &App) -> Hsla;
}

// status.rs
/// How far a search is, rounded down: `Searching 42%`. As `filtering`.
pub fn searching(done: u64, total: u64) -> String;
```

- The keys: `cmd-f`, `cmd-g`, `cmd-shift-g`. The text fields of gpui-kit bind Cmd-F themselves, and a field that is not `searchable` passes it on to the window. Read in the source of gpui-base 1.0.0, not tried.
- `LogView` stays plain gpui and knows nothing about the bar: it gets a pattern with a color, and the columns of one hit with another. `Row::highlights` stays without overlaps. `LogStyle` keeps its fields.
- A hit counts as a move of the pane (`LogView::moves`), as Cmd-L does. The line of a hit is turned into a row with `rank`.
- The longest line on screen, which limits scrolling sideways, is that of the last frame. A hit in a line that was not on screen then must still be reached.
- The bar is made of the same parts of gpui-kit as the filter bar. What both need may be shared.
- `skylog-core` may change where this needs it. What is public there today stays, and its tests stay as they are.
- The keys of today keep their meaning, in the log and in text fields. `--bench` works as before.

Checked in review and not by tests:

- The UI thread never waits for a search, a file or a long computation. A search that is stopped or replaced is dropped at once.
- `Searching` is shown only once a search has run for 0.2 s, by the clock of the executor, and until then the notice before it stays, so that nothing flickers while typing.
- When no search runs, nothing goes on redrawing because of the bar.
- Highlighting looks only at the lines on screen, in the one `matched_each` per row that the chips use, and costs nothing while the bar is closed.
- The search among shown lines gets the set that is on screen, not a new one made on the UI thread.

When the code is finished:

- Run `cargo bench -p skylog --bench scroll` against a baseline saved before the change (see AGENTS.md). No bench may get more than 20 % slower.
- Look at the running app through the `driver` feature, with the 8 GB file of the benches, and take screenshots in light and dark mode (its command `appearance`): the bar empty, with a hit and other hits on screen, with each notice that file gives, with an invalid regex, split with two chips and a hit in each pane, and the smallest window. Check that text can be read on both colors, that the current hit catches the eye before the other hits, that both can be told from the eight colors of chips and from a selection, and that nothing overlaps.
- With that file: how long it takes from Enter to the frame with the next `INFO`, and `draw_time` with the bar open while a text that no line has is searched. No frame may take more than 8.3 ms because of it.

Give the numbers in the final answer, and say so if the app could not be started.

Then update the docs:

- README.md: the keys, and a section about finding, with the search pane, the shown lines, and going on over the ends of the log.
- PLAN.md: in the row of M4, that it is done with this spec.

No new dependencies.

## Open questions

None.
