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

The window follows the light and dark mode of macOS, also when it changes while skylog runs.

## Develop

Commands and rules are in [AGENTS.md](AGENTS.md).

## License

[MIT](LICENSE)
