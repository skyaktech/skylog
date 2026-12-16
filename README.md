# skylog

Fast viewer for huge log files, built with Rust and [gpui](https://gpui.rs).

Early work: it scrolls a generated log of a billion lines and cannot open real files yet. See [PLAN.md](PLAN.md).

## Run

Needs macOS with Xcode, and Rust. The right Rust version is picked up from `rust-toolchain.toml`.

```sh
cargo run --release
cargo run --release -- --lines 5000
```

| Keys | Move |
|---|---|
| Up, Down | One line |
| Page Up, Page Down | One screen |
| Home, End or Cmd-Up, Cmd-Down | Start, end |

The wheel and the scrollbar work too.

## Develop

Commands and rules are in [AGENTS.md](AGENTS.md).

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your choice.
