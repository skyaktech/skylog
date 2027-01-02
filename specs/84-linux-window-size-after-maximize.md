---
id: 84
title: Linux restores the window size from before maximization
status: implemented
ui: false
risk: low
source: https://github.com/skyaktech/skylog/issues/84
---

## Problem

On Linux, quitting Skylog with a maximized window loses its previous size. On Openbox and Weston the next start opened an ordinary window of 1400 × 881 or 1400 × 900. Unmaximizing could no longer bring the smaller window back.

## Goal

After quitting while maximized on Linux, Skylog opens a window at its last normal size.

## Non-goals

- Remembering maximization or asking the desktop to maximize on startup.
- Changing full-screen behavior, macOS, window placement, monitor choice (#79), or how the title bar works.
- Recovering a size already overwritten by an older Skylog. An ordinary window can legitimately be as large as the screen.

## Acceptance criteria

These apply to the window whose session Skylog keeps on Linux, on both X11 and Wayland. **Normal** means neither maximized nor full screen. Sizes are viewport width × height in logical pixels, as in M9-2 AC-18. The examples assume the sizes fit and the desktop honors the requested size and state.

- **AC-1**: Resize a normal window to 900 × 600, then maximize it. The saved session keeps 900 × 600 while maximized, including after another resize by the desktop and a session save. This also holds if maximization follows the normal resize before that resize has been written to disk.
- **AC-2**: Changes made while maximized still reach the session. With two file tabs, bring the first to the front while maximized. The saved session and the next start have the first tab in front.
- **AC-3**: After closing the window or quitting Skylog while maximized in AC-1, the next start opens a normal 900 × 600 window. Close and start again without resizing: it still opens at 900 × 600.
- **AC-4**: Unmaximize, resize the normal window to 1000 × 650, then maximize again and quit. The next start opens a normal 1000 × 650 window.
- **AC-5**: If the desktop reports the window as maximized from the outset and it stays maximized until quit, the next normal start uses the previous session's valid size (900 × 600). Without a previous size it uses Skylog's usual default (1100 × 760).
- **AC-6**: An ordinary resize to 1400 × 881 is saved and restored even if the same dimensions were reported while maximized earlier.

## Test plan

Use a Linux-only module of `crates/skylog/tests/suite`. Use real files and a temporary session, `init_kept`, `open`, `end` and `start` from `session_ui.rs`, as in `session_keep.rs` and `session_back.rs`. Check the session file after a save and the viewport of a new app on restart. Leave existing tests unchanged.

gpui 0.3.0's test window always returns `false` for `is_maximized()` and panics on `zoom()`. For headless tests the coder provides this Linux test input in `skylog::app`:

```rust
pub fn set_maximized_for_test(maximized: bool, cx: &mut App);
```

It supplies only the maximized flag for session observations in that app, until set again. Set it before opening or before `ui.resize` as appropriate. Without the override Skylog uses the actual window state. Tests exercise normal session saving and reopening. A full-screen toggle or a resize alone cannot simulate maximization.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | Headless | Start from a saved 800 × 500. Resize to 900 × 600, then report maximized at 1400 × 881 and 1400 × 900. Try with and without waiting for the 900 × 600 save. Force a fresh save by changing tabs and check both dimensions. |
| AC-2 | Headless | Start with the second tab in front. Check both file paths and the active tab on disk and after restart. |
| AC-3 | Headless and by hand | Exercise both close and quit, including a final save with a pending change. Check two restarts. Confirm the real window state by hand below. |
| AC-4 | Headless | Report normal again before resizing. Check the saved size and the next start. |
| AC-5 | Headless | Set the flag before `open`, report 1400 × 900, change tabs to force a save, then restart without the override. Test with and without a saved size. |
| AC-6 | Headless | Report 1400 × 881 first maximized, then normal after returning to 900 × 600. Check the normal size survives restart. |

**Required during implementation (AC-3):** On Openbox under X11 and Weston under Wayland, use an isolated home per desktop, shared across starts. Resize to 900 × 600, verify the viewport, actually maximize, confirm the maximized state, then quit. Check that the next two starts are windowed at 900 × 600. Record the observed sizes and states for each desktop. `scripts/look-linux.sh --home DIR` runs Weston by default. Its `--display x11` starts bare Xvfb; run Openbox in that display for the X11 check. A screen-sized resize alone does not count.

**Maintainer follow-up, outside acceptance:** Repeat this check on GNOME/X11, GNOME/Wayland, KDE Plasma/X11 and KDE Plasma/Wayland. Track results in #84.

## Constraints and notes

- This clarifies M9-2 AC-18 and M7-2 AC-6 and AC-12 on Linux. Keep the session format, size validation, minimum size and default size unchanged.
- `MainView::bring_back` observes the initial window and later bounds changes. `place_of` currently excludes only full screen. `app::open` already requests a windowed start.
- Keep gpui and gpui-kit pinned. No new dependencies, including test dependencies.
- The coder updates README.md where it describes session restore: on Linux, quitting while maximized brings back a normal window at its previous size.

## Open questions

None.
