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
| Up, Down | One line |
| Page Up, Page Down | One screen |
| Home, End or Cmd-Up, Cmd-Down | Start, end |
| Left, Right | Ten columns sideways |
| Option-Left, Option-Right | One screen sideways |
| Cmd-Left, Cmd-Right | Left end, end of the longest line on screen |

The wheel, the trackpad and the scrollbars work too.

## Develop

Commands and rules are in [AGENTS.md](AGENTS.md).

## License

[MIT](LICENSE)
