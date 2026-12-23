# skylog

Fast viewer for huge log files, built with Rust and [gpui](https://gpui.rs).

Early work: it opens a log file of any size and shows its first lines while the rest is indexed. See [PLAN.md](PLAN.md).

## Run

Needs macOS with Xcode, and Rust. The right Rust version is picked up from `rust-toolchain.toml`.

```sh
cargo run --release -- server.log
cargo run --release
cargo run --release -- --lines 5000
```

Without a file, the window offers to open one. `--lines` shows a generated log instead, `--help` tells the rest.

| Keys | Do |
|---|---|
| Cmd-O | Open a file |
| Cmd-L | Go to a line by its number, and select it |
| Cmd-Option-F | Type a filter |
| Enter, Shift-Enter | In the filter field: add a chip that includes, or excludes, the lines it matches |
| Escape | In the filter field: empty it, end changing a chip, and go back to the log |
| Cmd-Option-S | Show the lines that pass in place of the whole log, or in a pane below it again |
| Cmd-. | Stop the chips that are still looking, or let them go on |
| Cmd-Option-Up, Cmd-Option-Down | Go to the upper pane, the lower pane |
| Up, Down | One line |
| Page Up, Page Down | One screen |
| Home, End or Cmd-Up, Cmd-Down | Start, end |
| Left, Right | Ten columns sideways |
| Option-Left, Option-Right | One screen sideways |
| Cmd-Left, Cmd-Right | Left end, end of the longest line on screen |
| Cmd-A | Select all lines found so far |
| Cmd-C | Copy the selection as it is in the file, up to 100 MB |

The wheel, the trackpad and the scrollbars work too.

| Mouse | Selects |
|---|---|
| Drag over the text | Characters |
| Double-click, and drag after it | A word, then word by word |
| Triple-click, and drag after it | A line, then line by line |
| Click or drag on line numbers | Whole lines |
| Shift-click | Up to there, from the first press |

Dragging above, below or beside the text scrolls the log, faster the further away the pointer is. Copy and Select All are in the Edit menu, too, and Go to Line in the Go menu.

## Filter

The bar above the log turns a text into a chip. A chip includes the lines it matches, or excludes them. The lines that pass are those that match at least one include chip, without those that match an exclude chip. `Regex` makes the text a regular expression, `Match case` tells upper and lower case apart. A chip with `Match case` shows `Aa` after its text. Each chip shows how many lines match it, with `…` while it is still looking, and a bar along its bottom edge that tells how far it is. The status bar tells it for all of them, `Filtering 42%`, for the chip that is least far. A chip that is off does not look, and goes on from where it was when it is on again.

`Stop Filtering` in the Filter menu, or Cmd-., stops the chips that are still looking. They keep what they found, with `(stopped)` after their number, and so do the lines shown. `Continue Filtering`, the same item and key then, lets them go on from where they stopped.

While a chip is on, the window has two panes: the whole log above, the lines that pass below, each with its number in the whole file. A click on a line in one pane shows that line in the other. The border between them can be dragged. `Filter in Place` in the Filter menu, or Cmd-Option-S, shows the lines that pass in place of the whole log, in one pane.

What a chip that is on matches has the color of the chip, in every line on screen and in every pane: also in the upper pane, in lines that do not pass, and for a chip that excludes. Where two chips match the same text, the later one in the bar wins. In the upper pane, a strip at the left edge marks the lines that pass, those of the lower pane.

| On a chip | Does |
|---|---|
| Click | Switch it off or on |
| Double-click | Change it: its text goes into the field, and Enter, Shift-Enter or the buttons change it |
| × | Remove it |

The window follows the light and dark mode of macOS, also when it changes while skylog runs. It cannot get smaller than 480 by 320 pixels.

## Develop

Commands and rules are in [AGENTS.md](AGENTS.md).

## License

[MIT](LICENSE)
