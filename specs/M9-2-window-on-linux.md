---
id: M9-2
title: The window on Linux has menus, a title bar and fonts, and can be looked at in Docker
status: approved      # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: PLAN.md, milestone M9
---

## Problem

Skylog builds and passes its gates on Linux, but its window is not usable there. gpui keeps the menus on Linux and shows none. Where the desktop draws no title bar, as GNOME on Wayland, the window has a border and no title bar, no buttons and nothing to move it by. Without `xdg-desktop-portal`, `Open…` does nothing and says nothing. gpui panics at the start unless one font family of a fixed list is installed, which a desktop with other fonts lacks as much as a container. Started without a display, skylog runs unseen and never ends. Ctrl-Alt-Up and Ctrl-Alt-Down are taken by GNOME. And nobody can look at the app on the Linux machine of this project, which has no screen: the `screenshot` of the driver does not work in a window on Linux.

## Goal

On Linux a person can use every menu item, move and close the window on any desktop, and open files or learn why not. Skylog starts with whatever fonts the system has. An agent can look at the window on Wayland and on X11 through one script that needs only Docker.

This is the second of four specs for milestone M9.

## Non-goals

- Any change on macOS: its menus, its window, its keys, its smallest window, its binary.
- Opening the menus by keyboard: no Alt, no F10, no letters. Once a menu is open, the keys of the component work. It is a limit of 0.2.0.
- Menus outside the window, as the global menu of KDE.
- An app id for the window, a `.desktop` file, icons, and the license of the fonts in the downloads: spec M9-3. `THIRD-PARTY-LICENSES.txt` stays as it is.
- README.md: spec M9-4.
- A message for a display that is named but cannot be reached. gpui panics there, and its message tells the cause.
- Keeping whether a window was maximized. Where a window comes back on Wayland: the compositor decides.
- Any other key than F6. What else a desktop takes is written down by the user after a look in the VM, and is no part of this spec.
- Drops of more files than gpui reads on X11 (a list of 4 KiB), and a drop on Wayland that is let go before gpui has read the list.
- Fonts for scripts that DejaVu lacks, where it is the last resort.
- Running Docker in the gates, or in any test.

## Acceptance criteria

**Linux** and **macOS** are the systems a build is for. **The desktop draws the title bar** where `window.window_decorations()` gives `Decorations::Server`. **Skylog draws it** where that gives `Decorations::Client`. A window of a test starts with the first. **The row** is what a window on Linux has at its top, above the tabs and everything else. **As before** is as at commit 1b1846c.

The menus:

- **AC-1**: On Linux the app has seven menus, as `cx.get_menus()` gives them, in this order, with these items:

  | Menu | Items |
  | --- | --- |
  | `File` | `Open…`, `Open in This Tab…`, `Close Tab`, a separator, `Quit` |
  | `Edit` | `Copy`, `Select All`, `Find…`, `Find Next`, `Find Previous` |
  | `Filter` | `Add Filter`, `Filter in Place`, `Stop Filtering` or `Continue Filtering` |
  | `Go` | `Go to Line…`, `Follow` |
  | `Marks` | `Toggle Mark`, `Next Mark`, `Previous Mark`, `Clear All Marks` |
  | `View` | `Highlighters…` |
  | `Window` | `Show Next Tab`, `Show Previous Tab` |

  There is no menu `Skylog`. `Quit` has the action that `Quit Skylog` has on macOS. Every other item has the action, the check mark and the grey state it has on macOS. On macOS the menus are as before: eight, with `Skylog` first.
- **AC-2**: On Linux every window draws the seven titles in the row, in that order, from its left end: with no file, with one tab and with several. Where the desktop draws the title bar, the row is the menu bar alone: 34 px high, as wide as the window. On macOS a window draws no such row, and everything in it is where it was before.
- **AC-3**: A click on a title opens its menu, with its items in the order of AC-1. A click on an item does what its key does, and the menu is gone. So `File` → `Open…` asks for files, `Go` → `Go to Line…` shows its dialog, `Go` → `Follow` turns Follow on and off, `Filter` → `Add Filter` puts the keys into the filter field, and `Window` → `Show Next Tab` shows the next tab.
- **AC-4**: An open menu shows the tab in front as it is now: `Filter in Place` and `Follow` have a check mark while they are on, `Stop Filtering` is grey and does nothing while no chip scans, and the item is named `Continue Filtering` while a chip that is on is stopped. After a change, by a key or by another tab coming to the front, the menu opened next shows the new state.
- **AC-5**: Escape closes an open menu, and so does a click on its title. Nothing is done. After a menu is closed, in any way, the keys go where they went before it was opened: with the keys in the log pane before, `down` moves it by a line after.
- **AC-6**: An item shows the key that does the same on Linux, as `File` → `Open…` shows Ctrl and O.

The title bar:

- **AC-7**: Where Skylog draws the title bar, the row is the title bar: 34 px high, with the seven titles at its left end, after them the title of the window, and the buttons to minimize, to maximize and to close where the desktop has them. There is no second row for the menus. Where the desktop draws the title bar, the window has no title and no such buttons of its own. When the desktop changes which of the two it is, the next frame has the other.
- **AC-8**: The title in the row is the text the window gives the desktop as its title, as macOS shows it in its title bar. It follows the tab in front.
- **AC-9**: A click on the button to close closes the window as the desktop's own does: the session is kept as at a quit, and Skylog quits when it was the last window.
- **AC-10**: Where Skylog draws the title bar: the button to minimize hides the window, the button to maximize makes it fill the screen and makes it small again. A drag in the free part of the row moves the window, a double click there maximizes it and makes it small again, and a right click there shows the window menu of the desktop. The edges resize the window.
- **AC-11**: On Linux the smallest window is 480 by 354 px: the 320 px of macOS and the row. On macOS it is 480 by 320 px as before. `app::MIN_WINDOW_HEIGHT` is that number for the system here.

Files:

- **AC-12**: On Linux, when the dialog to choose files cannot be shown, the window shows a dialog of the app with the title `No file dialog`, the text `This desktop gave Skylog no dialog to choose files. It comes from xdg-desktop-portal. Without it, drop the files on the window, or name them when you start skylog.` and the button `OK`. No tab is opened. After `OK`, `Open…` asks again. A dialog that the person closes without a choice shows nothing, as before. On macOS nothing changes.
- **AC-13**: On Linux, files dropped on the window from the file manager of the desktop are opened as on macOS: one file, several files, and a file with a space and a letter outside ASCII in its name. On Wayland and on X11.

The start:

- **AC-14**: On Linux, `skylog` that would open a window while neither `WAYLAND_DISPLAY` nor `DISPLAY` is set prints one line to stderr that has `WAYLAND_DISPLAY` and `DISPLAY` in it, and ends with exit code 1. It does not run on. `--help`, and a start that hands its files to a skylog that runs, are as before, also without a display. A variable that is there and empty counts as not set.
- **AC-15**: On Linux, Skylog starts with any fonts, and with none. The families are those of Constraints and notes: the **ten** that gpui falls back to, and the **four** with a fixed width. Two fonts come with Skylog: `DejaVu Sans`, which is one of the ten, and `DejaVu Sans Mono`, which is the first of the four. Where the system has none of the ten, Skylog loads its `DejaVu Sans`, and everything but the log is drawn in it. Where the system has none of the four, Skylog loads its `DejaVu Sans Mono`, and the log is drawn in it. Each goes by itself. A system with one of the ten and one of the four gets neither, and is drawn as before. `app::own_ui_font_needed` and `app::own_log_font_needed` tell which is loaded.
- **AC-16**: The fonts are `assets/fonts/DejaVuSans.ttf` and `assets/fonts/DejaVuSansMono.ttf`, TrueType files of version 2.37, each under 1 MB, with their license beside them as `assets/fonts/LICENSE`, which has `Bitstream Vera` and `DejaVu` in it. Only the build for Linux has the fonts in it.

Keys:

- **AC-17**: On Linux, F6 in a pane, while the lower pane is shown, moves the keys to the other pane: from the log pane to the matches pane, and from there back. With one pane it does nothing. Ctrl-Alt-Up and Ctrl-Alt-Down are as before. On macOS F6 does nothing, as before.

The session:

- **AC-18**: On Linux a window that is closed and started again has the size it had, also the third time: where Skylog draws the title bar and where the desktop does. The tabs, filters, marks and places of a session come back as on macOS.

Looking at it, with `scripts/look-linux.sh` (see Constraints and notes):

- **AC-19**: On a Linux machine that has Docker and no screen, `printf 'screenshot FILE.png\nquit\n' | scripts/look-linux.sh` ends with exit code 0 and leaves a PNG at `FILE.png` on the host that shows the window of Skylog with its own title bar: the titles, the title and the three buttons. With `--display x11` the PNG shows the window with the menu bar as its row, and no title bar of its own. Every other line of stdin goes to the driver of gpui-kit as it is, so that `key`, `click`, `type`, `resize` and `wait` work as AGENTS.md tells for macOS. With `--no-fonts` Skylog finds no font of the system in the container, and the PNG shows its texts in DejaVu Sans, and the log in DejaVu Sans Mono. With `--home DIR`, two runs after each other share the session and the highlighters in `DIR` on the host. Without it a run starts with none, and never reads or writes the files of the person on the host.
- **AC-20**: The script refuses, with a message on stderr and without starting a container: an option it does not know and a `--display` that is neither `wayland` nor `x11`, with exit code 2 and its usage, and a machine without `docker` in `PATH`, with a message that has `docker` in it and an exit code that is not 0.

The words:

- **AC-21**: `Look at the running app` of AGENTS.md tells of Linux: `scripts/look-linux.sh`, `--display`, `--no-fonts`, `--home`, that it needs Docker and no screen, and that the `screenshot` of the driver works in a window on Linux only through this script. `Tests` of AGENTS.md says that a test sets who draws the title bar with `simulate_window_decorations_change`, and that no test presses a mouse button in the free part of the title bar.

## Test plan

New tests are in new modules of the one binary `crates/skylog/tests/suite`, with names that start with `linux_`. Their tests have `m9_2_ac` and the number in the name. A test of what only Linux has is `#[cfg(target_os = "linux")]`, one of what macOS keeps is `#[cfg(target_os = "macos")]`. The run of skymill is on Arch Linux, where the gates pass on `main`.

Tests that are there stay, with what they assert. Two kinds change, and nothing else in them:

- A test that has the smallest height of a window as the number 320 takes `MIN_WINDOW_HEIGHT`.
- A test that holds on Linux only without the row, by a number of pixels or of lines that it has as a literal, takes that number from the window. Whoever changes one names it in the report, with the number before and after.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | integration | Linux: the names of the menus and of their items in order, the separator, and that `Quit` has the action of the key `secondary-q`. macOS: the eight names, `Skylog` first with `Quit Skylog` |
| AC-2 | integration | Linux, with no file, one tab and three tabs: the seven titles in order, the bounds of the row at the top with 34 px and the width of the window, and the tab bar and the panes below it. macOS: no element `app-menu-bar` |
| AC-3 | integration | The five items of the criterion, each by a click on its title and then on the item, and no menu open after it |
| AC-4 | integration | `Follow` and `Filter in Place`: opened before and after the key that turns them on. `Stop Filtering` grey with no chip, and a click on it does nothing. Two tabs, one that follows: the check mark after `secondary-shift-]` and back |
| AC-5 | integration | Escape, and a second click on the title: no menu, nothing changed. Then `down` in the log pane moves a line, with the keys there before |
| AC-6 | by hand | The coder, in a screenshot of an open `File` menu, with the script |
| AC-7 | integration | With `Decorations::Client`: the element `title-bar` with 34 px at the top, the titles in it, the three buttons, and no other row above the tabs. With `Decorations::Server`: none of them, as AC-2. Changed there and back in one test |
| AC-8 | integration | The text in the row with one file, and after another tab comes to the front |
| AC-9 | integration | With `Decorations::Client` and a session kept: a click on the button to close. The window is gone, and a new app brings back its tabs |
| AC-10 | by hand | The user, in the VM. A window of a test panics on a move and on the window menu, so no test presses there. The coder shows the buttons and the edges in a screenshot |
| AC-11 | integration | The constant for the system here. Linux: a session whose window was 480 by 320 comes back with a window of 480 by 354 |
| AC-12 | integration, by hand | `MainView::file_dialog_failed` shows the dialog with the three texts. After `OK`, `secondary-o` asks the platform for files again. An answer of the platform without a choice: no dialog. The platform of a test cannot answer with an error, so that `Open…` ends there is shown by hand: the image has no `xdg-desktop-portal`, and a screenshot after `key secondary-o` shows the dialog. The reviewer checks that both kinds of error of `prompt_for_paths` lead there |
| AC-13 | by hand | The user, in the VM. No code is expected: the tests of drops of spec M7-3 run on Linux already |
| AC-14 | e2e | In `cli.rs`, `#[cfg(target_os = "linux")]`, with the real `skylog`, a `HOME` of its own and a file to open: both variables taken out, and both empty. The line, the code, and that it ends. `--help` without them: code 0 |
| AC-15 | unit, by hand | Both functions for: all families, only `Noto Sans` and `Noto Sans Mono` (neither), only `Adwaita Sans` (the log font), only `Liberation Mono` (the other one), only `Lilex` (the log font), only a family of neither list (both), and none (both). By hand: the screenshot of `--no-fonts` |
| AC-16 | unit | The three files, the first four bytes of each font (`00 01 00 00`), their sizes, and the two texts of the license |
| AC-17 | integration | Linux: F6 in each pane with the lower pane shown, where the keys go after it, and with one pane. macOS: F6 in the log pane leaves the keys there |
| AC-18 | by hand | The coder, with the script and `--home`, on both displays: `resize 900 600`, `quit`, then three starts, each with the size that `windows` of the driver gives. The user, in the VM |
| AC-19 | by hand | The coder runs it on the machine of the run, and leaves the PNGs in `.skymill/runs/M9-2/look/`: `wayland.png`, `x11.png`, `no-fonts.png`, `menu-open.png`, `no-dialog.png`. The reviewer looks at them |
| AC-20 | integration | With a stand-in `docker` first in `PATH` that notes its arguments, as the stand-ins of `linux_confirm.rs`: the three refusals, and nothing noted. On Linux and macOS |
| AC-21 | unit | AGENTS.md, in the two sections: `scripts/look-linux.sh`, `--display`, `--no-fonts`, `--home`, `Docker`, `simulate_window_decorations_change` |

How the tests find things. The menu bar and the title bar are those of gpui-component, so the ids are its own: `app-menu-bar` with a child for each menu by its number, counted from 0, and in it the button `menu`; an open menu is `popup-menu` with `items`, and in it an item by its number; the title bar is `title-bar`. `within` of `gpui_kit::test` reaches them. The test writer tries these in a window with an `AppMenuBar` of its own, before the app has one, and writes the tests against what it finds.

No test has a timing limit. No test starts Docker. No new test writes more than 1 MB.

What the user looks at in the Linux VM of Parallels, before the merge. The pull request lists it:

- That the window is drawn at all, on the virtual GPU. This is the open point of PLAN.md.
- AC-10 and AC-13, on GNOME on Wayland, and on X11 if the VM has such a session.
- AC-18 there.
- Which keys of Skylog the desktop takes.

## Constraints and notes

Interface, so that tests and code agree. In `skylog::app`:

```rust
/// The smallest height of a window, for the system this was built for.
pub const MIN_WINDOW_HEIGHT: f32;

/// The families that come with Skylog on Linux.
pub const OWN_UI_FONT: &str = "DejaVu Sans";
pub const OWN_LOG_FONT: &str = "DejaVu Sans Mono";

/// `has` tells whether the system has a family of that name.
/// Whether Skylog loads its `DejaVu Sans`: the system has none of the ten.
pub fn own_ui_font_needed(has: &dyn Fn(&str) -> bool) -> bool;
/// Whether Skylog loads its `DejaVu Sans Mono`: the system has none of the
/// four.
pub fn own_log_font_needed(has: &dyn Fn(&str) -> bool) -> bool;
```

The two functions are there on both systems, and the app calls them on Linux only. The same holds for this one, in `MainView`:

```rust
/// What the window does when the dialog to choose files cannot be shown.
pub fn file_dialog_failed(&mut self, window: &mut Window, cx: &mut Context<Self>);
```

The families. The ten: `IBM Plex Sans`, `Lilex`, `Helvetica`, `Segoe UI`, `Ubuntu`, `Adwaita Sans`, `Cantarell`, `Noto Sans`, `DejaVu Sans`, `Arial`. The four, in the order of gpui-kit: `DejaVu Sans Mono`, `Noto Sans Mono`, `Liberation Mono`, `Ubuntu Mono`. Skylog does not choose among the families of a system: gpui and gpui-kit do, as before. It only loads what is missing.

What was found for this spec, in the sources of gpui 0.3.0, gpui-kit 1.0.0 and gpui-component 1.0.0, at commit 1b1846c. None of it was run:

- **Menus.** On Linux `cx.set_menus` only keeps the menus. `gpui_kit::component::menu::AppMenuBar` draws a bar, but not from them: it reads `GlobalState::global(cx).app_menus()`, which nothing sets. The app sets them with `GlobalState::global_mut(cx).set_app_menus(..)` and then calls `reload` of the bar, each time its menus change. `reload` closes an open menu. An item is grey only by its own `disabled`. The bar opens by a mouse button only. The menu bar of this spec is this component, not one of the app's own.
- **Title bar.** A window asks for the title bar of the desktop, as it does today by default. On Wayland without a decoration manager, as on GNOME, gpui then reports `Client` and draws nothing itself. `gpui_kit::open_window` wraps the view in a root that draws a border, a shadow of 20 px and the edges to resize by there, and no title bar. `gpui_kit::component::TitleBar` is 34 px high, draws the three buttons only under `Client`, has them where the desktop has them, moves the window by a drag, maximizes by a double click and shows the window menu by a right click. Its button to close removes the window, which is how a window of Skylog closes today. Its icons need the assets of gpui-kit. On X11 gpui reports `Client` only with a compositor that knows `_GTK_FRAME_EXTENTS`. The title bar of this spec is this component.
- **A window of a test.** `simulate_window_decorations_change` of `TestAppContext` sets who draws the title bar. `start_window_move` and `show_window_menu` are `unimplemented!()` there: a test that presses a mouse button in the free part of the title bar panics.
- **The file dialog.** It is `xdg-desktop-portal` through `ashpd`, with nothing else behind it. Without a portal `prompt_for_paths` gives an error. The app drops it today, in `choose` of `main_view.rs`. A dialog that is closed without a choice gives `Ok(None)`, and so do some failures of the portal, which then look the same.
- **Fonts.** gpui finds fonts by the exact name of a family. `gpui_kit::init` looks for the fixed-width family of the theme, `DejaVu Sans Mono` first and then the other three, and in doing so for a family that no system has, which ends in the ten. If none of them is there, gpui panics with `failed to resolve font`, before any window. Where none of the four is there, the theme takes the family of everything else for the log too, which has no fixed width: `LogView` counts on one. `cx.text_system().add_fonts` takes a font as bytes, and must run before `gpui_kit::init`. `cx.text_system().all_font_names()` tells what a system has.
- **No display.** gpui goes to Wayland if `WAYLAND_DISPLAY` is not empty, else to X11 if `DISPLAY` is not empty, else it starts without a window and says nothing.
- **Size.** Where Skylog draws the title bar, the size of a window has the shadow in it, 20 px at each side. The session keeps `window.viewport_size()` and opens a window with it. Whether a window grows or shrinks by that from start to start is what AC-18 looks at. On Wayland no window can be placed.
- **Drawing without a GPU.** gpui asks wgpu for Vulkan or GL, and takes an adapter that draws in software, as lavapipe and llvmpipe, at the start.
- **The driver.** All its commands but `screenshot` and `record` have no code for macOS only. `screenshot` asks the window for an image, which no window of Linux gives. On Linux the window is not hidden, and `GPUI_KIT_DRIVER_FOREGROUND` does nothing.

The script:

```text
scripts/look-linux.sh [--display wayland|x11] [--no-fonts] [--home DIR] [--] [ARGUMENTS OF SKYLOG]

  Starts skylog in a container, with a display that no screen shows, and
  gives it the lines of stdin as commands of the driver. Needs Docker.

  --display   wayland (as without it): a compositor that draws no title bar.
              x11: an X server, where skylog gets none of its own.
  --no-fonts  skylog finds no font of the system.
  --home DIR  the home of skylog, kept in DIR on the host.

  screenshot FILE.png   writes what the display shows to FILE.png on the host.
```

- The image is built from a file of the repository, `scripts/look/Dockerfile`, at the first run and when that file changes. The coder chooses its base, its compositor, its X server and the tool that takes the picture. It has fonts of the ten and of the four, and no `xdg-desktop-portal`.
- skylog is built in the container, with the feature `driver`, into `target/look`, which stays between runs.
- A file that skylog is to open is named by a path under the repository, as one of `target/tmp`.
- If gpui draws nothing in a container, on either display, the coder says so, with what it tried, and stops. That is a finding for the user, not something to work around with pictures made another way.
- The script is for an agent and a developer. No user of Skylog needs it, and no test runs it but with a stand-in for `docker`.

The fonts:

- DejaVu is under its own free license, that of Bitstream Vera with additions. The two files and `LICENSE` are those of release 2.37 of `github.com/dejavu-fonts/dejavu-fonts`, unchanged. PLAN.md gets the version and the SHA-256 of each file. If the machine of the run cannot fetch them, the coder says so and stops.
- Why these two: a font that comes with Skylog must have a name that gpui or gpui-kit asks for, or it is never used. Both names are on their lists, and one license covers both. Together they are about 1.1 MB.
- This turns a decision of PLAN.md: `Linux font` said that no font comes with the app. The user decided it for this spec: a desktop with fonts, but none of the ten, would not start, and one with none of the four would show the log without a fixed width.

No new dependency, in any `Cargo.toml`.

When the code is finished, the coder updates the docs:

- AGENTS.md: as AC-21 tells.
- PLAN.md: the row `Linux menus`: seven menus, `Quit` in `File`, opened by the mouse only. The row `Linux font`: that of the system, and DejaVu Sans and DejaVu Sans Mono where it has none that will do, with the version and the SHA-256 of each file. The row of M9: that the window is done with this spec, and what the user still looks at in the VM. `Open`: what the container showed of drawing without a GPU; the point of Parallels stays until the user has looked. `Limits`: no key opens the menus on Linux.

## Open questions

