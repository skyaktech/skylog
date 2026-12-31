---
id: 83
title: A search after Cmd-F starts from the selection that the find bar covers
status: approved     # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: low            # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/83
---

## Problem

The find bar makes the panes lower when it comes on screen, and so covers their last rows. A word selected there is put in the field by Cmd-F, but its line is no longer visible, so by spec M4-2 it is not the place of the pane. Enter then goes to the first hit from the top line, far above the word, and Shift-Enter to the last hit of the log. A text typed after Cmd-F is searched from the top line in the same way.

## Goal

A search after the find bar came on screen starts from the place the pane had just before, until the pane is scrolled or something else is selected in it.

## Non-goals

- `Next Mark` and `Previous Mark`: their place stays as today. Issue #80 has it.
- Scrolling a pane when the bar comes on screen, so that the selection stays visible: AC-6 of spec M4-2 stays.
- Whatever else makes a pane lower: a smaller window, a dragged border, a second row of chips.
- From which end of a selection a search starts, and the three rules of the place themselves.

## Acceptance criteria

The **place** with its three rules, the **origin**, the **search pane**, a **hit** and the **current hit** are as in spec M4-2. The **upper** and the **lower pane**, **split** and **in place** are as in spec M3-3. `4:10..15` is line 4 with the columns 10 to 14, as there.

The bar **is shown** when it comes on screen where there was none: by Cmd-F, `Find…`, Cmd-G, Cmd-Shift-G, `Find Next` or `Find Previous`. Cmd-F with the bar on screen does not show it anew.

Each pane has a **place before the bar**: the place it has, by the three rules of spec M4-2, just before the bar is shown. It **counts** from then until the first of these happens to that pane, whoever does it, the user, a search that goes to a hit, `Follow` or the other pane:

1. the pane scrolls: up, down or sideways;
2. its selection changes, or a click in it selects nothing;
3. it shows other lines, as chips or the mode changed, or the file was loaded again.

It also ends when the bar closes. A pane that comes on screen while the bar is shown has none. Lines that come at the end of the log end it only if the pane scrolls.

The rule:

- **AC-1**: While the place before the bar of the search pane counts, it is the place of that pane for AC-11 and AC-12 of spec M4-2. Once it no longer counts, the place is as in spec M4-2.

The examples use a log of 1,000 lines. Every line is `INFO request ` and a number, so `INFO` is at the columns 0 to 3 and `request` at 5 to 11 of every line. **L** is a line that a row of the search pane shows before the bar is shown, and that no row of it shows with the bar. **N** is the next line that the pane shows after L, and **P** the one before L. Unless it says otherwise, there is one pane and no chip, so N is L + 1 and P is L − 1.

Next and previous:

- **AC-2**: After a double-click on `INFO` in L and Cmd-F, the field has `INFO`. Enter then goes to `N:0..4`, and the bar has no notice. The same holds for `Next` and for Cmd-G in place of Enter, and with the bar shown by `Find…` in place of Cmd-F.
- **AC-3**: After the same start, Shift-Enter goes to `P:0..4`, and the bar has no notice. The same holds for `Previous` and for Cmd-Shift-G.
- **AC-4**: With `INFO` in the closed bar and the current hit in L, Cmd-F and then Enter go to `N:0..4`. The field keeps `INFO`.
- **AC-5**: With `INFO` in the closed bar and `INFO` selected in L by a double-click, Cmd-G goes to `N:0..4` and Cmd-Shift-G to `P:0..4`, as today.

A changed text or toggle:

- **AC-6**: After a double-click on `INFO` in L and Cmd-F, the origin is `L:0`: `r` typed goes to `L:5..6`, and `re` to `L:5..7`. Without typing, a click on `Match case` goes to `L:0..4`.
- **AC-7**: After a click that selects nothing at column 7 of L and Cmd-F, `INFO` typed goes to `N:0..4`. After a click on the number of L and Cmd-F, it goes to `L:0..4`.

The lower pane and in place:

- **AC-8**: With the include `7`, AC-2 and AC-3 hold in the lower pane, and in place. N and P are then lines with a `7`, and no line without one is gone to.

How long it counts:

- **AC-9**: A search that moves nothing leaves it: after a double-click on `INFO` in L and Cmd-F, `zzz` typed gives `Not found`, and Enter gives it again. `INFO` typed in its place then goes to `L:0..4`.
- **AC-10**: A scroll ends it. After a double-click on `INFO` in L and Cmd-F, the wheel scrolls the pane by one line towards the start of the log. Enter then goes to `T:0..4`, T being the top line then. The same holds after the wheel scrolled the pane sideways by 10 columns, in a log with lines wider than the pane.
- **AC-11**: A click ends it. After a double-click on `INFO` in L and Cmd-F, a click selects nothing at column 7 of a line V, all of which is visible. Cmd-G then goes to `0..4` of the line after V.
- **AC-12**: Each pane has its own, also the pane that is not the search pane when the bar is shown. Split, with the include `7` and `zzz` in the closed bar: after a double-click on `INFO` in L of the lower pane, F6 gives the keys to the upper pane, and Cmd-G shows the bar with `Not found`. F6 then gives the keys to the lower pane, and Cmd-F puts `INFO` in the field. Enter goes to `N:0..4` in the lower pane.

What stays:

- **AC-13**: A selection whose line no row shows before the bar is shown does not count: after a double-click on `INFO` in a line and a scroll that takes all of that line off the screen, Cmd-F and Enter go to `T:0..4`, T being the top line.
- **AC-14**: When the bar is shown, each pane keeps its position, its sideways position and its selection, as AC-6 of spec M4-2 says, also with a selection in L.

## Test plan

All tests are headless, in a new module of the one binary `crates/skylog/tests/suite`. Existing tests stay as they are. If one of them says otherwise than this spec, the test writer leaves it and says so.

How to see things:

- **The log**: `numbered("INFO request", 1_000)` of `files.rs`. For the sideways scroll of AC-10, lines wider than the pane that start the same way.
- **L**: the line of the last row of the pane before the bar, from `rows_in` of `split_ui.rs` or `LogView::frame`. Each test asserts that L has a row before the bar is shown and none after: without that it proves nothing. The bar takes about 33 pixels, and while split a pane may get less of that than a row is high. Then scroll by an offset first, as `scroll_in` does, so that only a few pixels of L show.
- **A hit that was gone to**: `wait_hit` and `hit_in` of `find_ui.rs`. In the lower pane and in place the line counts the shown lines: compare `source().number(line)`.
- **No notice**: `notice()` of `find_ui.rs` is empty once the hit is selected.
- **The keys of the system**: `secondary-`, as AGENTS.md says. F6 is `f6`.
- AC-5, AC-11, AC-13 and AC-14 are expected to hold before any code changes: their tests pin them. If one fails, the app is wrong and the coder fixes it. The others fail today.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | headless | Proven by the tests of AC-2 to AC-13 |
| AC-2 | headless | Enter, `Next`, Cmd-G. Once with the bar shown by `Find…`. L is the last row of the pane. Once more with L the last row that is visible as a whole, where no row shows it with the bar |
| AC-3 | headless | Shift-Enter, `Previous`, Cmd-Shift-G |
| AC-4 | headless | `INFO` typed, a hit, Escape, then a scroll that puts the line of the hit in the last row |
| AC-5 | headless | Both keys |
| AC-6 | headless | Key by key. The toggle in a test of its own |
| AC-7 | headless | Both clicks |
| AC-8 | headless | The lower pane while split, and in place. Both directions |
| AC-9 | headless | The notice after each step |
| AC-10 | headless | By one line: L has no row before Enter. Sideways in a test of its own |
| AC-11 | headless | V some rows above L |
| AC-12 | headless | The lower pane has no row of L once the bar is shown. Nothing moves by the search for `zzz` |
| AC-13 | headless | A scroll of 100 lines |
| AC-14 | headless | A word selected in L, in one pane and split |

No test writes more than 20 MB. No test has a timing limit.

## Constraints and notes

- Likely touched: `open_find`, `search_changed` and `search_on` in `crates/skylog/src/main_view.rs`, next to `Origin`, which already tells whether the user scrolled or selected in a pane.
- `LogView` stays plain gpui and knows nothing about the bar. `LogView::search_place` and `chosen_place` mean what they mean today: `Next Mark` and `Previous Mark` use them.
- The tests need no new public name. What is public today stays.
- A search that runs keeps the place it started from, as today: AC-30 of spec M4-2.
- Nothing is searched when the bar is shown by Cmd-F: AC-6 of spec M4-2.

Checked in review and not by tests:

- The place before the bar ends by `Follow`, by the other pane that moves the pane, by a change of the chips or of the mode, and by a file that is loaded again, as the list above says.
- Nothing is read from a file and no long computation runs on the UI thread because of this.

When the code is finished, the coder adds to README.md, where it says from where next and previous start: a selection that the bar covers when it opens still counts, until the pane is scrolled or something else is selected.

No new dependency, in any crate. No bench to run: nothing is done per frame.

## Open questions

None.
