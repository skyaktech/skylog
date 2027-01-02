---
id: 92
title: Cut with nothing selected leaves a pending log copy alone
status: implemented
ui: false
risk: low
source: https://github.com/skyaktech/skylog/issues/92
---

## Problem

Press Cmd-C on many lines, then Cmd-F and Cmd-X in the empty find field. Nothing is cut, yet Skylog drops the pending copy. Pasting later gives the old clipboard contents. If the selection was too large to copy, the error is lost too.

## Goal

Cmd-X in a Skylog text field cancels a pending log copy only when it cuts text.

## Non-goals

- Changes to Copy, other shortcuts, menu availability or clipboard tracking across apps.
- Changes to copy limits, error messages or how a field edits text.

## Acceptance criteria

Cmd means Ctrl on Linux. Start each case with `on the clipboard before` on the clipboard, then Cmd-A and Cmd-C in a generated log of 200,000 lines unless stated otherwise. Press the keys below before that copy has finished. Nothing else writes to the clipboard.

- **AC-1**: Cmd-F, then Cmd-X in the empty find field leaves the field empty and the clipboard unchanged until the selected log lines reach it.
- **AC-2**: With the caret at the end of `typed` and nothing selected, Cmd-X leaves the text and clipboard unchanged until the log lines reach the clipboard. This holds in the find field, the filter field, a Highlighters pattern and the Go to Line field (use `123` there).
- **AC-3**: With all of `typed` selected in the find field, Cmd-X empties the field and puts `typed` on the clipboard. Once the log copy has finished, the clipboard still holds `typed`.
- **AC-4**: With 2,000,000 lines, Cmd-F then Cmd-X in the empty find field still results in `Cannot copy` with `The selection is larger than 100 MB.` The clipboard keeps `on the clipboard before`.

## Test plan

Headless app tests in `crates/skylog/tests/suite`, using `copy_ui.rs` and the field setup in `copy_fields.rs`. Use the test clipboard without `app::watch_clipboard`. Verify focus and field text, then `assert_still_runs` immediately before pressing `secondary-x`. Exercise the key itself: the field menu disables Cut without a selection.

From `start_copy` through the immediate field and clipboard checks, do not run the executor. Use `act` for dialog frames, as in `copy_fields.rs`. Then let the copy finish with `settle` or the helpers below. No sleeps or timing limits.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | Headless | `large_copy`, `open_find`, Cut. Check empty text and `BEFORE`, then `assert_lands`. |
| AC-2 | Headless | One case per field. Type the text without Select All. Check text and `BEFORE` after Cut, then `assert_lands`. |
| AC-3 | Headless | Select with `secondary-a`. Check empty text and `typed` on the clipboard immediately, then `assert_dropped("typed")`. |
| AC-4 | Headless | `log_of(2_000_000, cx)` and `start_copy` with that size. After Cut and `settle`, check `alert()` and `BEFORE` as in `copy_count.rs`. |

## Constraints and notes

- The issue's 2,000,000 generated lines exceed 100 MB. AC-4 covers that example; AC-1 uses the successful copy fixture from spec 85.
- In gpui-base 1.0.0, with nothing selected, `Copy` propagates and `Cut` returns without propagating or writing. This corrects the note in spec 85. Check both the field action and the keystroke observer; correct the misleading comments in `filter_bar.rs` and `log_view.rs`.
- Keep the existing tests of menu actions and of keys in a separate window containing only a field. Keep `LogView` on plain gpui. No new dependencies, dependency upgrades or clipboard reads to detect a cut.
- Clarify the copying paragraph in README.md: pressing Cmd-X with nothing selected in a field lets a pending copy finish.

## Open questions

None.
