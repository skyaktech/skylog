# Contributing

Bug reports and small fixes are welcome. For anything bigger, open an issue first, so that you don't do work that can't be merged.

## Report a bug

[Open an issue](https://github.com/skyaktech/skylog/issues). Say what you did, what you saw and what you expected, with the version of Skylog, which `Get Info` in Finder tells on a Mac and the name of the download on Linux, and that of macOS, or your Linux and its desktop. Add the log that shows it if you can share it, or a few lines like those in it. Look through it first for names, addresses and keys that are not for everyone.

## Build and check

The [README](README.md#build-it) says what you need and how to make the app. The right Rust version is picked up from `rust-toolchain.toml`. While you work, start Skylog without a bundle:

```sh
cargo run --release -- server.log
cargo run --release
cargo run --release -- --lines 5000
```

Every change has to pass these:

```sh
cargo build --workspace --locked
cargo fmt --all --check
cargo clippy --workspace --locked -- -D warnings
cargo test --workspace --locked
```

`.skymill/gates.sh` runs all four, one after the other, and stops at the first that fails. Run it before you open a pull request: CI does not. The tests open no window.

On Linux, building takes a C compiler and a few packages. On Ubuntu:

```sh
sudo apt-get install pkg-config libfontconfig-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev
```

The tests on Linux need `TMPDIR` on a file system that holds a file of 16 TiB, as tmpfs does and ext4 does not. Run them as a user that is not root: root may read and write files that tests expect to be closed to them.

[AGENTS.md](AGENTS.md) has the rest: how tests are written, the benches with their limits, and how to look at the running app without a hand on it.

## How a change is made

1. Make a branch, with one change in it.
2. Write the test first. A fix gets a test that fails without it.
3. Make the change, and run `.skymill/gates.sh`.
4. If a user sees the change, bring [README.md](README.md) up to date. It has the command as `skylog` and the app as `Skylog`.
5. Open a pull request that says what changed and why. Changes reach `main` only through pull requests.

Before a merge, maintainers confirm that the gates pass on macOS and on Linux. Run this on a Mac and on a Linux machine, in a clone with nothing changed:

```sh
git fetch && git switch --detach origin/BRANCH && scripts/confirm-gates.sh
```

It runs `.skymill/gates.sh` for the newest commit of the branch and tells GitHub the result, in the name of whoever is logged in with [gh](https://cli.github.com). The pull request then shows the check `gates/macos` from the Mac and `gates/linux` from the Linux machine. A new commit needs both again. Nothing on GitHub asks for them: whoever merges looks whether they are there.

Without a Linux machine, a machine with Docker does it, as a Mac:

```sh
scripts/confirm-gates-in-docker.sh BRANCH
```

It runs `scripts/confirm-gates.sh` in a container of Ubuntu 24.04, in a clone of its own, and gives the container your login of `gh`. The first run builds the image and all of Skylog. What is built stays in the Docker volume `skylog-confirm-gates`.

Bigger changes start from a spec in the folder `specs`, which says what is wanted and how it is tested. Maintainers build them with [skymill](https://github.com/skyaktech/skymill). You don't need it for a pull request.

By contributing, you agree that your work is under the [MIT license](LICENSE).

## Rules

- **Never copy code from klogg or glogg.** They are GPL, and Skylog is MIT.
- **Never change a log.** Skylog only reads the files it opens.
- **`skylog-core` has no UI code** and never depends on gpui.
- **Stay within the limits** for speed in [AGENTS.md](AGENTS.md#speed). Run the bench of what you change.
- **gpui, gpui_platform and gpui-kit are pinned** to exact versions. They are upgraded together, in a change of its own.
- **A new dependency needs a good reason.** After any change to them, run `scripts/licenses.sh`, which writes [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).

## Where things are

| Folder or file | What is in it |
|---|---|
| `crates/skylog-core` | Reading, following, filtering and searching files, marks, rules and the session: all that needs no window |
| `crates/skylog` | The app: the window, tabs, the log view, the bars and the dialogs |
| `crates/*/tests`, `crates/*/benches` | The tests and the benches |
| `assets` | The icon, `Skylog.icon`, which opens in Icon Composer, and `Info.plist`. In `linux` the `.desktop` file and the icons for Linux |
| `docs` | The pictures of the README |
| `scripts` | Making the app, the licenses and a release, and confirming the gates |
| `scripts/get-appimage-tools.sh` | Gets the tools that make an AppImage |
| `scripts/make-linux.sh` | Makes the downloads for Linux, a `.tar.gz` and an AppImage |
| `scripts/try-linux.sh` | Tries them in a container of a Linux that has never had Skylog |
| `scripts/get-linux-downloads.sh` | Has CI make and try them for a release, and gets them |
| `scripts/bench-linux.sh` | Runs the benches in a container, with the GPU of a machine with Linux |
| `specs` | What was built, change by change |
| [PLAN.md](PLAN.md) | The decisions, the milestones, and what was measured |
| [AGENTS.md](AGENTS.md) | The commands and rules in full, for people and for coding agents |

If you change the icon, make `docs/icon.png` and the icons for Linux again. The `ictool` it takes is the one within Icon Composer, which comes with Xcode:

```sh
"$(xcode-select -p)/../Applications/Icon Composer.app/Contents/Executables/ictool" \
  assets/Skylog.icon --export-image --output-file docs/icon.png \
  --platform macOS --rendition Default --width 256 --height 256 --scale 1
for s in 32 48 64 128 256 512; do
  "$(xcode-select -p)/../Applications/Icon Composer.app/Contents/Executables/ictool" \
    assets/Skylog.icon --export-image --output-file assets/linux/icon-$s.png \
    --platform macOS --rendition Default --width $s --height $s --scale 1
done
```

## Make a release

For maintainers. A version is three numbers, such as 1.2.3.

1. Set the version in `Cargo.toml`, under `[workspace.package]`, run `cargo build --workspace` so that `Cargo.lock` has it too, and bring both to `main` with a pull request.
2. On an up-to-date `main` with nothing uncommitted, run all gates: `.skymill/gates.sh`.
3. Run `scripts/draft-release.sh 1.2.3`. It builds and signs the app, waits until Apple has checked it, which mostly takes a few minutes, and then waits for CI to build the files for Linux from the same commit and to try them, which takes longer. It uploads `Skylog-1.2.3.zip` and the four files for Linux, a `.tar.gz` and an AppImage for each architecture, as a draft to the [releases](https://github.com/skyaktech/skylog/releases). Only maintainers see a draft.
4. The script then starts CI, which opens the download on a Mac that has never had Skylog, and installs it with Homebrew on another. Wait until that [passes](https://github.com/skyaktech/skylog/actions/workflows/try-download.yml).
5. Check the draft, see below, and publish it on GitHub, which then makes the tag `v1.2.3`. If something is wrong, delete the draft and start again.
6. Right after that, run `scripts/update-tap.sh 1.2.3`. It puts the version into the [tap](https://github.com/skyaktech/homebrew-tap), where Homebrew finds it, and starts CI, which installs it with the command of the README. Wait until that [passes](https://github.com/skyaktech/skylog/actions/workflows/try-homebrew.yml) too.

If a script stops, it says why and what to do. If `draft-release.sh` stops because CI did not start, the draft is there: start the workflow by hand, with the tag of the draft. If `update-tap.sh` does, the tap has the version: start its workflow by hand, with the version, or run the script again.

`update-tap.sh` refuses a version older than the one in the tap, since `brew upgrade` would put everybody back to it. If that is what you want, because a release is bad, run `scripts/update-tap.sh --back 1.2.2` with the version to go back to.

### Before publishing a draft

- The run of CI for this tag has passed. Its screenshots, kept with the run, show a window with `hello.log`: for the download after the usual question of macOS, whether to open an app from the Internet, and for Homebrew, there also after an update.
- Download the zip from the draft with a browser, open it, and move Skylog to Applications. macOS asks only once, and `Get Info` in Finder tells the right version.
- Open a log of your own with it, scroll, filter and find.
- Download a file for Linux from the draft, and try it on a Linux in the same way, as the README tells.
- The notes say what is new. GitHub writes the list of pull requests, which may need a hand.

### Try it out

The version `0.0.0` is a trial: `scripts/draft-release.sh 0.0.0` takes any commit that is pushed, on any branch, whatever version `Cargo.toml` has. CI builds the files for Linux from that commit, with the workflow as `main` has it. Delete its draft afterwards. Never publish it.

`scripts/make-download.sh 0.0.0` makes only the zip, in `target/download`. Without `SIGN_AS` it is not signed with a certificate and needs nothing of the list below, but macOS blocks it on other Macs.

### Once on each Mac that makes releases

1. Install a `Developer ID Application` certificate with its private key. `security find-identity -v -p codesigning` has to list it.
2. Install [gh](https://cli.github.com), and run `gh auth login`, with an account that may push to this repository and to [skyaktech/homebrew-tap](https://github.com/skyaktech/homebrew-tap). For HTTPS, let it set up git too.
3. Make an app-specific password for the Apple Account at [account.apple.com](https://account.apple.com), and save it in the keychain, as the profile `skyed`. This asks for the password:

   ```sh
   xcrun notarytool store-credentials skyed --apple-id <account> --team-id <team ID>
   ```

   The name is that of [Skyed](https://github.com/skyaktech/skyed), which has the same Apple account: a Mac that makes its releases has the profile already. For a profile with another name, set `NOTARY_PROFILE`.

The certificate and the password stay on that Mac. CI has neither, and only tries a download.
