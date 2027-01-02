<img src="docs/icon.png" width="128" height="128" alt="">

# Skylog

Skylog is a fast viewer for huge log files on the Mac and on Linux.

- **Opens files of any size**, and you can use them while they are still being read
- **Filters** with chips that include or exclude lines, and shows the lines that pass in a pane of their own
- **Finds** text and regular expressions, and shows every hit on screen
- **Follows** a file that grows, like `tail -f`
- **Marks** lines, colors them with highlighters, and shows beside the text where in the log the marks and the lines that pass are
- **Has tabs**, which come back at the next start, with their filters and marks
- **Never changes a file** that you open with it

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshot-dark.png">
  <img src="docs/screenshot-light.png" alt="A log in Skylog: the whole log above, and below it the lines that pass two filters">
</picture>

## How fast it is

Measured on 27 December 2026 with an M4 Max and macOS 27.0.1:

| What | Skylog | Limit |
|---|---|---|
| Open a log of 8 GB with 64 million lines, until its first 100 lines are read | 4.8 ms | 100 ms |
| The same, until all of its lines are found | 0.094 s | 0.5 s |
| Filter it for a word that 24 million lines have | 0.47 s | 1 s |
| Filter it with a regular expression | 0.28 s | 1 s |
| Find the next match from any place in it | 0.032 ms | 8 ms |
| Search all of it for what no line has | 0.11 s | 1 s |
| Draw one frame while scrolling, in a window of 2560 by 1440 | 1.1 ms | 8.3 ms |
| Take in 100 lines that were added to a file of a million lines | 0.026 ms | 5 ms |

Measured on 30 December 2026 with an Intel Core Ultra 7 265, its Intel Graphics and Arch Linux, in a container:

| What | Skylog | Limit |
|---|---|---|
| Open a log of 8 GB with 64 million lines, until its first 100 lines are read | 6.4 ms | 100 ms |
| The same, until all of its lines are found | 0.24 s | 0.5 s |
| Filter it for a word that 24 million lines have | 0.68 s | 1 s |
| Filter it with a regular expression | 0.32 s | 1 s |
| Find the next match from any place in it | 0.036 ms | 8 ms |
| Search all of it for what no line has | 0.18 s | 1 s |
| Draw one frame while scrolling, in a window of 2560 by 1440 | 3.2 ms | 8.3 ms |
| Take in 100 lines that were added to a file of a million lines | 0.012 ms | 5 ms |

The limits are Skylog's own. Each number is the median of many runs of a benchmark, without a window on screen. The frame is one of a generated log that scrolls by a page, with the time of the processor and that of the graphics added.

The files were in the cache of the system, that is, in memory. The first time a file is read, the speed of the disk decides.

## Download it

### On a Mac

You need a Mac with Apple silicon and macOS 14 or newer. Get Skylog with [Homebrew](https://brew.sh), or as a zip from [Releases](https://github.com/skyaktech/skylog/releases).

**With Homebrew**, this installs the app and the `skylog` command:

```sh
brew install skyaktech/tap/skylog
```

The `skylog` command opens Skylog without a question. Opened in another way, macOS may ask once whether you are sure, so click Open. If you installed Skylog in another way before, first quit it and move it from Applications to the Trash.

`brew upgrade` gets new versions. If Skylog runs, an update restarts it, with its tabs. macOS may ask its question then, and `brew upgrade` waits until you click Open.

**Without Homebrew:**

1. Download the `Skylog-` zip of the newest version from [Releases](https://github.com/skyaktech/skylog/releases). Open it, and move Skylog to Applications.
2. Open Skylog. macOS asks once whether you are sure, so click Open. Apple has checked every release for malware.
3. For the `skylog` command, run this in Terminal. `sudo` asks for your password.

   ```sh
   sudo mkdir -p /usr/local/bin
   sudo ln -sf /Applications/Skylog.app/Contents/MacOS/skylog /usr/local/bin/skylog
   ```

### On Linux

You need:

- A processor of the kind `x86_64` or `aarch64`. `uname -m` tells which one you have.
- glibc 2.39 or newer, as Ubuntu 24.04 has it. `ldd --version` tells yours.
- Vulkan: a driver for your graphics, and the loader, which is the package `libvulkan1` on Ubuntu and Debian, `vulkan-loader` on Fedora and `vulkan-icd-loader` on Arch Linux. A desktop mostly has both.

Get Skylog from [Releases](https://github.com/skyaktech/skylog/releases) in one of two ways. The commands are for version 0.2.0 on `x86_64`, so put in the name of your file.

**The `.tar.gz`** puts Skylog among your apps and gives you the `skylog` command:

```sh
mkdir -p ~/.local
tar -xzf Skylog-0.2.0-linux-x86_64.tar.gz -C ~/.local --strip-components=1
```

Skylog is among the apps after your next login: the desktop finds it only if `~/.local/bin` is in `PATH`, and Ubuntu, for one, puts it there at a login, once the folder exists. If your system does not, add it to `PATH` yourself.

**The AppImage** is one file that runs from any folder:

```sh
chmod +x Skylog-0.2.0-linux-x86_64.AppImage
./Skylog-0.2.0-linux-x86_64.AppImage
```

A desktop shows no icon of Skylog for it, unless a tool installs the AppImage. On a system without FUSE, start it with `--appimage-extract-and-run` after its name.

## Open your logs

**From Finder:** select a log, and choose `Open With` and then Skylog in the File menu. To open every `.log` with Skylog from then on, select one, choose `Get Info` in the File menu, pick Skylog under `Open with`, and click `Change All`. A double click then does it.

**From the Dock:** drop logs on the icon of Skylog.

**From the file manager on Linux:** select a log, and choose Skylog under `Open With`. That takes the [`.tar.gz`](#on-linux), or a tool that installs the AppImage.

**From a terminal**, on both systems, with the [command](#download-it):

```sh
skylog a.log b.log
```

The terminal is busy until you quit Skylog. With ` &` at the end of the line it is free at once. If Skylog runs already, it takes the files, and the command ends.

The window has the [tabs of last time](#session), and the files you open, [each in a tab](#tabs), with the last one in front. Without either, it offers to open one. `skylog --lines 5000` shows a generated log instead, to try things out, and `skylog --help` tells the rest.

## Use it

| Keys | Do |
|---|---|
| Cmd-O | Open files, each in a new [tab](#tabs) |
| Cmd-Shift-O | Open a file in this tab, in place of its log |
| Cmd-W | Close the tab, and the window with the last one |
| Cmd-Shift-], Cmd-Shift-[ | Go to the next tab, the previous one. Ctrl-Tab and Ctrl-Shift-Tab do the same |
| Cmd-1 to Cmd-8, Cmd-9 | Go to the tab at that place, to the last one |
| Tab, Shift-Tab | Go to the next, the previous of these: the tabs, the filter bar with its buttons and chips, each pane, the find bar with its buttons |
| Escape | On the bar of tabs: go back to the log |
| Cmd-L | Go to a line by its number, and select it |
| Cmd-Option-F | Type a filter |
| Enter, Shift-Enter | In the filter field: add a chip that includes, or excludes, the lines it matches |
| Escape | In the filter bar: empty its field, end changing a chip, and go back to the log |
| Cmd-Option-S | Show the lines that pass in place of the whole log, or in a pane below it again |
| Cmd-. | Stop the chips that are still looking, or let them go on |
| Cmd-Option-Up, Cmd-Option-Down | Go to the upper pane, the lower pane |
| Cmd-F | Find: show the bar, with the selected text in it |
| Cmd-G, Cmd-Shift-G | Go to the next hit, the previous one |
| Enter, Shift-Enter | In the find field: the same |
| Escape | In the find bar: close it, and go back to the log |
| Cmd-Shift-F | Follow: keep the newest lines on screen, or stop that |
| Cmd-Shift-H | Edit the [highlighters](#highlighters) |
| Cmd-D | Mark the selected lines, or the line clicked last. If all of them are marked, take the marks away |
| Cmd-], Cmd-[ | Go to the next mark, the previous one |
| Up, Down | One line |
| Page Up, Page Down | One screen |
| Home, End or Cmd-Up, Cmd-Down | Start, end |
| Left, Right | Ten columns sideways |
| Option-Left, Option-Right | One screen sideways |
| Cmd-Left, Cmd-Right | Left end, end of the longest line on screen |
| Cmd-A | Select all lines found so far |
| Cmd-C | Copy the selection as it is in the file, up to 100 MB, or 16 MB on Linux with X11 |

On Linux, `Ctrl` is where the table has `Cmd`, and `Alt` where it has `Option`. `F6` also goes to the other pane. The menus are in the window, at its top, and are opened by the mouse.

The wheel, the trackpad and the scrollbars work too.

| Mouse | Selects |
|---|---|
| Drag over the text | Characters |
| Double-click, and drag after it | A word, then word by word |
| Triple-click, and drag after it | A line, then line by line |
| Click or drag on line numbers | Whole lines |
| Shift-click | Up to there, from the first press |

A click in the margin, left of the line numbers, selects nothing: it [marks the line](#marks).

Dragging above, below or beside the text scrolls the log, faster the further away the pointer is. Copy, Select All and the items to find are in the Edit menu, too, and Go to Line and Follow in the Go menu.

Copying many lines can take some seconds. It gives way to what is copied after it: in Skylog, and on macOS in any other app. Pressing Cmd-X with nothing selected in a field lets the copy finish. On Linux, what another app copies meanwhile is replaced when the copy is done.

## Tabs

A window has tabs, one file in each. With more than one, a bar at the top of the window shows them. A press on a tab brings it to the front, and its × closes it.

Each tab has chips, marks, a find bar, `Filter in Place`, `Follow`, places, selections and a border between the panes of its own, and is as it was when it comes back to the front. The highlighters are the same in all of them.

`Open…` in the File menu, or Cmd-O, opens each chosen file in a new tab. If a tab of the window already has a file, that tab comes to the front instead. If the status bar of that tab says `File can no longer be read`, as after a disk was gone for a moment, the file is read anew there: the chips stay, the marks go. `Open in This Tab…`, or Cmd-Shift-O, opens one file in place of the log in the tab, and keeps the chips.

Files that are dropped on the window, anywhere in it, are opened as with `Open…`. While a dialog is open, a drop does nothing.

The command line takes any number of files, and opens each in a tab, in this order. After `--` every argument is a file, also one that starts with `-`:

```sh
skylog server.log worker.log
skylog -- -odd-name.log
```

A tab that is not in front goes on: its file is indexed and watched, its chips look on, and `Follow` holds.

## Session

Skylog starts with what the window had last time: its size, on a Mac also its place, the tabs with their files, in their order, and the one that was in front. On Linux, if you quit with the window maximized, Skylog opens a normal window at the size it had before you maximized it. Each tab has its chips again, which look at the whole file anew, `Filter in Place`, `Follow`, the marks and the top line of each pane. A pane goes there once that line is read, unless it was scrolled before. Files on the command line that the session does not have get tabs after those, and the last one given comes to the front.

Not kept are selections, the sideways place, the find bar, what is typed in the filter field and the border between the panes. Marks of more than 10,000 separate ranges are not kept either, nor are generated logs.

- A file that is gone, or cannot be opened, is left out, and a dialog names it. It does not come back by itself later.
- A file that only got more lines is as it was. One that was cut, written anew or replaced comes back with its chips, but without marks and from its first line. Skylog tells by the size and the first 1,024 bytes.

The session is in `~/Library/Application Support/skylog/session.json` on a Mac. On Linux it is in `~/.local/state/skylog/session.json`, or in the folder `skylog` of `XDG_STATE_HOME` if that is set. It is saved a moment after each change. It has the paths of the files and the texts of the chips, but no text of a log. One Skylog runs for it, see below. A file that Skylog cannot read counts as none. `--no-session` starts without the tabs of last time, and keeps none:

```sh
skylog --no-session server.log
```

One Skylog runs for a session. A second start hands its files to it and ends at once: they get tabs in the window that is open, as with `Open…`, and that window comes to the front. While a dialog is open there, they wait until it is closed. A second start without files only brings the window to the front.

`--no-session` stands outside of this: it always opens a window of its own, and no other start hands files to it. If the Skylog that runs does not answer within 3 seconds, the second one opens its files itself, as with `--no-session`, and leaves the session alone.

## Filter

The bar above the log turns a text into a chip. A chip includes the lines it matches, or excludes them. The lines that pass are those that match at least one include chip, or all if no include chip is on, without those that match an exclude chip. `Regex` makes the text a regular expression, `Match case` tells upper and lower case apart. A pasted text with a tab in it goes into the field as a regular expression that matches just this text, with `\t` for the tab, and `Regex` is switched on. A chip with `Match case` shows `Aa` after its text. Each chip shows how many lines match it, with `…` while it is still looking, and a bar along its bottom edge that tells how far it is. The status bar tells it for all of them, `Filtering 42%`, for the chip that is least far. A chip that is off does not look, and goes on from where it was when it is on again.

`Stop Filtering` in the Filter menu, or Cmd-., stops the chips that are still looking. They keep what they found, with `(stopped)` after their number, and so do the lines shown. `Continue Filtering`, the same item and key then, lets them go on from where they stopped.

While a chip is on, the window has two panes: the whole log above, the lines that pass below, each with its number in the whole file. A click on a line in one pane shows that line in the other. The border between them can be dragged. `Filter in Place` in the Filter menu, or Cmd-Option-S, shows the lines that pass in place of the whole log, in one pane.

What a chip that is on matches has the color of the chip, in every line on screen and in every pane: also in the upper pane, in lines that do not pass, and for a chip that excludes. Where two chips match the same text, the later one in the bar wins. In the upper pane, a strip at the left edge marks the lines that pass, those of the lower pane.

In the upper pane, the scrollbar at the right also shows where the lines that pass are in the whole log: small ticks in its right half, in the color of the strips. A press on a tick, or up to 3 pixels above or below it, goes to its line, or to the nearest one if the tick stands for many. The thumb wins over the ticks under it.

| On a chip | Does |
|---|---|
| Click | Switch it off or on |
| Double-click | Change it: its text goes into the field, and Enter, Shift-Enter or the buttons change it |
| × | Remove it |

## Find

Cmd-F shows a bar below the log. What is typed there is searched at once, from where the log is, and every hit on screen gets a color, in both panes. The hit that the search went to is selected and has a color of its own. `Regex` and `Match case` do the same as for a filter, and so does a pasted text with a tab. Characters or words that are selected within one line go into the field, whole lines do not.

With two panes, the one that had the keys last is searched. Only the lines it shows are: all of them in the upper pane, those that pass in the lower one, or in the only one with `Filter in Place`. The other pane shows the line of the hit, too, as after a click.

Next and previous start from the selection if it is on screen, or else from the top line. A selection that the bar covers when it opens still counts, until the pane is scrolled or something else is selected. After the last hit it goes on from the start of the log, and before the first one from its end. The bar tells so: `Continued from the start`, `Continued from the end`. It also tells when there is no hit, `Not found`, or `Not found so far` while the file is still being read or a chip is still looking, and how far a search is that takes longer, `Searching 42%`.

## Marks

A click in the margin at the left of the line numbers marks a line, and a click on its dot takes the mark away. Cmd-D does the same for all selected lines, any number of them. A marked line has its dot in every pane that shows it.

Cmd-] and Cmd-[ go to the next and the previous mark, in the pane that had the keys last, and go on from the other end of the log after the last one. They skip marks in lines that this pane does not show, as in the lower pane or with `Filter in Place`. The Marks menu has these, too, and `Clear All Marks`.

The scrollbar at the right of every pane shows where the marked lines are among the lines of that pane: small ticks in its left half. A press on a tick goes to its line and selects nothing. In a pane that shows all its lines at once there are no ticks.

Marks stay when the chips or the mode change and when lines are appended. A file that is loaded again, because it was cut, written anew or replaced, loses them, and so does one that is opened again by hand. They come back with the [session](#session).

## Highlighters

Highlighters are rules that color lines in every log and every window. They filter nothing. `Highlighters…` in the View menu, or Cmd-Shift-H, shows the dialog where they are edited. The log behind it shows each change at once, and Done or Escape closes it.

A rule has a text and one of eight colors, and colors what it matches. `Regex`, `Match case` and a pasted text with a tab do the same as for a filter, and with `Whole line` the rule colors the whole line instead. The switch turns a rule off and on. There can be 32 rules.

Where two rules match the same text, or the same line with `Whole line`, the one higher up in the list wins. The arrows move a rule. Matches show on the color of a whole line, and the colors of chips and of the find bar win over those of rules.

The rules are saved after each change, and read when Skylog starts. They are in `~/Library/Application Support/skylog/highlighters.json` on a Mac. On Linux they are in `~/.config/skylog/highlighters.json`, or in the folder `skylog` of `XDG_CONFIG_HOME` if that is set:

```json
{
  "version": 1,
  "rules": [
    { "text": "ERROR", "regex": false, "match_case": true, "whole_line": true, "color": "red", "on": true },
    { "text": "user=\\d+", "regex": true, "color": "teal" }
  ]
}
```

`regex`, `match_case` and `whole_line` are `false` if they are left out, and `on` is `true`. The colors are `red`, `orange`, `yellow`, `green`, `teal`, `blue`, `purple` and `pink`. A file that Skylog cannot read stays as it is until the rules are changed in the dialog.

## Follow

Skylog watches the file it shows. Lines that a program appends appear by themselves, and the chips take them in. They move nothing: the log stays where it is, with its selection.

`Follow` in the Go menu, or Cmd-Shift-F, keeps every pane at its end, like `tail -f`. The status bar shows `Following` meanwhile. It goes off when a pane is taken away from its end: by scrolling up, by Go to Line, by a hit of the find bar, or by a click in one pane that moves the other. Scrolling sideways, selecting at the end and typing in a field leave it on, and so does opening another file in the tab.

When the file is cut, written anew or replaced, as when logs are rotated, the new content is shown from its first line, or at its end with `Follow`. The chips, the find bar and the mode stay. While no file is at the path, the status bar shows `File is gone`, and the lines stay on screen. It also tells when what came there cannot be shown: a folder, a file in UTF-16, or one without permission to read.

The window follows the light and dark mode of macOS, also when it changes while Skylog runs. It cannot get smaller than 480 by 320 pixels, or 480 by 354 on Linux.

## Limits

- Skylog reads UTF-8, and shows what is not valid as replacement characters. For a file in UTF-16 it says that it cannot read it yet. On Linux it also refuses a file that has text but a size of 0, as `/proc/cpuinfo`.
- Regular expressions have no lookaround.
- Filters, the find bar and highlighters look only at the first 4 MiB of a line. They take a text or regular expression of at most 10,000 bytes: a longer one stays in the field, but it is not looked for, and a message says so.
- There can be 32 highlighter rules, in eight colors.
- Watching a file cannot be switched off, and how often it is checked cannot be set.
- A followed file that is rewritten in place is loaded again only if it gets shorter, or if its first 1,024 bytes or the last 1,024 of what was read change.
- No key opens the menus on Linux. The mouse does.
- On Linux the window comes back with its size, but not at its place.

## Build it

### On a Mac

You need:

- A Mac with Apple silicon
- [Xcode 26](https://apps.apple.com/app/xcode/id497799835) or newer, from the App Store, which needs a newer macOS than Skylog itself. The Command Line Tools alone aren't enough.
- Rust, with [rustup](https://rustup.rs), which gets the right version of it by itself

Open Xcode once and accept its license. If you had the Command Line Tools before Xcode, also run `sudo xcode-select -s /Applications/Xcode.app`.

Then, in Terminal:

```sh
git clone https://github.com/skyaktech/skylog.git
cd skylog
scripts/make-app.sh
```

This gets the libraries with `cargo` and makes `target/app/Skylog.app`. The first time takes some minutes.

To put the app into Applications, stay in the same folder:

```sh
cp -R target/app/Skylog.app /Applications/
```

The `skylog` command is made as for the [download](#download-it).

To update later, quit Skylog and move it from Applications to the Trash. Then run `git pull`, `scripts/make-app.sh` and the `cp` line again.

### On Linux

You need:

- A C compiler and the packages `pkg-config`, `libfontconfig-dev`, `libxcb1-dev`, `libxkbcommon-dev` and `libxkbcommon-x11-dev`. These are their names on Ubuntu, and other systems have them under names of their own.
- Rust, with [rustup](https://rustup.rs), which gets the right version of it by itself

On Ubuntu, this gets all but Rust:

```sh
sudo apt-get install build-essential git pkg-config libfontconfig-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev
```

Then:

```sh
git clone https://github.com/skyaktech/skylog.git
cd skylog
cargo build --release
```

This makes `target/release/skylog`, which you can start from there. The first time takes some minutes.

## Contributing

[CONTRIBUTING.md](CONTRIBUTING.md) explains how to report a bug, build and check a change, and open a pull request.

## License

[MIT](LICENSE). Skylog includes the work of others, see [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).
