---
id: 81
title: Tab goes through the panes of the log, and Escape on the tab bar goes back to the log
status: implemented  # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: low            # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/81
---

## Problem

Tab, while a pane of the log has the keys, gives them to the find field, the tabs or the filter bar. No Tab or Shift-Tab after that gives them back to a pane: a pane is no stop of Tab. Down and Page Down are dead then until a click, a switch of tabs, or Escape in the filter bar or the find bar. On the tab bar not even Escape helps.

## Goal

Each pane of the log is a stop of Tab, at its place in the window from top to bottom, and Escape on the tab bar gives the keys back to the log.

## Non-goals

- The stops within the tab bar, the filter bar and the find bar, and their order within each bar.
- A pane does not show that it has the keys, as today.
- The window without a log, and Tab in a dialog.
- Ctrl-Tab and Ctrl-Shift-Tab, which go to the next and the previous tab.
- Left, Right, Home, End, Enter and Space on the tab bar.
- The menus in the window on Linux: whether they are a stop, and what the keys do there.
- Cmd-Option-Up, Cmd-Option-Down and F6.

## Acceptance criteria

The **upper** and the **lower pane**, **split** and **in place** are as in spec M3-3. The **search pane** is as in spec M4-2: the pane that had the keys last. An element **has the keys** when the keys that are pressed go to it.

A **stop** is what Tab and Shift-Tab give the keys to. The stops of the tab bar, of the filter bar and of the find bar are as today, in the order they have today within each bar:

- the tab bar: the tab in front and the × of each tab, from left to right;
- the filter bar: the field, `Regex`, `Match case`, `Include`, `Exclude`, then the switch and the × of each chip;
- the find bar: the field, `Regex`, `Match case`, `Previous`, `Next`, the button that closes it.

The **order** of the window, while the tab in front has a log and no dialog is shown:

1. the stops of the tab bar, while the window has more than one tab;
2. the stops of the filter bar;
3. the upper pane, or the only one;
4. the lower pane, while split;
5. the stops of the find bar, while it is on screen.

Tab gives the keys to the next stop of the order, Shift-Tab to the one before. After the last comes the first, and before the first the last. Only the panes of the tab in front are stops. On Linux the menus of the window may be stops of their own, before the tab bar, as today.

The examples use a log of 1,000 lines. A pane **gets the keys by a click** on the text of a line it shows.

Through the panes:

- **AC-1**: Split, with the find bar on screen and the keys in the upper pane: Tab gives them to the lower pane. Tab once more gives them to the find field.
- **AC-2**: Split, with the keys in the find field: Shift-Tab gives them to the lower pane. Shift-Tab once more gives them to the upper pane.
- **AC-3**: With one pane, the find bar on screen and the keys in the pane: Tab gives them to the find field, and Shift-Tab there gives them back to the pane. The same holds in place with a chip that is on.
- **AC-4**: Shift-Tab in the upper pane, or in the only one, gives the keys to the last stop of the filter bar: `Exclude` without a chip, the × of the last chip with chips. Tab there gives them back to that pane.
- **AC-5**: Tab pressed again and again, from a pane that has the keys, gives them back to that pane. On the way these get them, once each and in this order, counted from the pane: the other pane if it comes after it, the find field if the bar is on screen, the tab in front if the window has more than one tab, the filter field, the other pane if it comes before it. Shift-Tab does the same in the other order.
- **AC-6**: A pane that shows `No matching lines` is a stop like any other: split, with one include chip that no line matches and the keys in the upper pane, Tab gives them to the lower pane.

The pane that got the keys:

- **AC-7**: A pane that got the keys by Tab or by Shift-Tab takes the keys of a pane: Down scrolls it by one line, and Page Down by one screen.
- **AC-8**: Getting the keys by Tab or by Shift-Tab changes nothing else. Both panes keep their position, their sideways position and their selection, and `Follow` stays on if it was.
- **AC-9**: The pane that got the keys by Tab or by Shift-Tab is the search pane from then on. Split, with the find bar on screen, after a click in the upper pane: Tab gives the keys to the lower pane, and Tab once more to the find field. A text typed there is searched in the lower pane, and Escape gives the keys to the lower pane.
- **AC-10**: The same the other way. Split, with the find bar closed, after a click in the lower pane and Cmd-Option-F: Tab, pressed until a pane has the keys, gives them to the upper pane. Shift-Tab then gives them to the filter bar, and Escape there gives them to the upper pane.

Escape on the tab bar:

- **AC-11**: In a window with three tabs, with the keys on the tab in front of the tab bar: Escape gives them to the search pane of the tab in front. The same holds with the keys on another tab of the bar, after Right, and with the keys on the × of a tab.
- **AC-12**: That Escape does nothing else: the same tab is in front, no tab is closed, the find bar stays on screen if it was, and the filter field keeps its text.

What stays:

- **AC-13**: While the dialog of `Go to Line` or of the highlighters is shown, Tab and Shift-Tab never give the keys to a pane.

## Test plan

All tests are headless, in a new module of the one binary `crates/skylog/tests/suite`. Existing tests stay as they are. If one of them says otherwise than this spec, the test writer leaves it and says so.

How to see things:

- **The log**: `kept` of `split_ui.rs` for two panes, with an include chip that some lines match. A log without a chip, or with `Filter in Place`, for one pane.
- **A pane has the keys**: `focused(pane)` of `split_ui.rs`. Each test that says a pane has them also asserts that the other pane does not.
- **Another stop has the keys**: `window.find(id).focused()`, and within a chip or a tab `window.within((CHIP, n)).find(id)` and `window.within((TAB, n)).find(TAB_CLOSE)`, as `split_keys.rs` and `filter_bar.rs` do.
- **A click in a pane**: `press_in` of `chip_ui.rs`.
- **The keys**: `tab`, `shift-tab`, `escape`, `right`, `down`, `pagedown`. Those of the system with `secondary-`, as AGENTS.md says.
- **Tab again and again**: a test presses at most 100 times, and fails if the pane has no keys by then. It looks only at the stops AC-5 names, and does not count the presses between them: the buttons of the bars, and on Linux the menus, lie between.
- **The tabs**: `tabs` of `tabs_ui.rs`. The keys get to a stop of the tab bar by Shift-Tab from the filter field, pressed until that stop has them.
- **Follow**: the status bar has `STATUS_FOLLOW`.
- AC-13 is expected to hold before any code changes: its test pins it. If it fails after the change, the app is wrong and the coder fixes it. The others fail today.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | headless | Both steps |
| AC-2 | headless | Both steps |
| AC-3 | headless | Without a chip, and in place with an include chip |
| AC-4 | headless | Without a chip, and with two chips. With one pane and split |
| AC-5 | headless | Split, two tabs, one chip, the find bar on screen: from the upper pane and from the lower one, Tab and Shift-Tab. Once with one pane, one tab and the find bar closed |
| AC-6 | headless | The lower pane shows `No matching lines` before Tab |
| AC-7 | headless | After Tab and after Shift-Tab, in the upper and in the lower pane. The position of the pane before and after each key |
| AC-8 | headless | A word selected in each pane, both scrolled down and sideways in a log with wide lines. Once with `Follow` on |
| AC-9 | headless | The hit is in the lower pane: `wait_hit` of `find_ui.rs` |
| AC-10 | headless | At most 30 presses of Tab |
| AC-11 | headless | Split, the lower pane is the search pane. The three places of the keys, each in a test or a loop of its own |
| AC-12 | headless | With the find bar on screen and a text in the filter field. The titles of the tabs and the one in front before and after |
| AC-13 | headless | 30 presses of Tab and 30 of Shift-Tab in each dialog. After each press no pane has the keys |

No test writes more than 20 MB. No test has a timing limit.

## Constraints and notes

- Likely touched: the element of `LogView` in `crates/skylog/src/log_view.rs`, which is tracked for the keys but is no stop, and in `crates/skylog/src/main_view.rs` `note_focus`, which tells which pane had the keys last, and `render_tabs`.
- `LogView` stays plain gpui.
- The tests need no new public name. What is public today stays.
- A press of the mouse on the tab bar still gives the keys to a pane, not to the bar.
- Tab in the filter field and in the find field leaves the field, as today, and types nothing.

Checked in review and not by tests:

- Tab and Shift-Tab in a pane select nothing and scroll nothing in it.
- On Linux the menus of the window work as before.

When the code is finished, the coder adds to the table of keys in README.md: Tab and Shift-Tab go to the next and the previous of the tabs, the filter bar, each pane and the find bar, and Escape on the tab bar goes back to the log.

No new dependency, in any crate. No bench to run: nothing new is done per frame.

## Open questions

None.
