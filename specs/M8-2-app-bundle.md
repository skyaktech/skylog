---
id: M8-2
title: Skylog.app, with its icon, its file types and the licenses
status: implemented     # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: low            # low | medium | high (informs who merges, and how carefully)
source: PLAN.md, milestone M8
---

## Problem

skylog is a bare binary that is started from a terminal. It has no icon and no place in Finder or the Dock, and Finder cannot open a log with it, though the app takes such files since spec M8-1. It is built from about 390 crates of others, whose licenses ask to be given with the binary, and nothing lists them.

## Goal

One script makes `Skylog.app`: the binary with the approved icon, an `Info.plist` that offers Skylog for `.log` and for any other file, and the licenses of all it is built from. It is signed ad hoc, so it runs on the Mac that made it.

This is the second spec for milestone M8. It comes after spec M8-1 is on `main`.

## Non-goals

- Signing with a Developer ID, the hardened runtime, the check by Apple, the download and a release: spec M8-3.
- Intel Macs, and a binary for both kinds of Mac.
- Proving that it runs on a macOS older than the one of this Mac. The bundle says 14.0, which is the decision, and is tested on 27.
- Making Skylog the default app for `.log`. The user does that in Finder.
- A `skylog` command on the `PATH` of someone who has only the app.
- The title of the window and of an empty tab: they stay `skylog`.
- `About Skylog` and the other usual items of the app menu.
- A README for users: spec M8-4.
- Any change to the icon. `assets/Skylog.icon` is approved and is compiled as it is.
- CI.

## Acceptance criteria

**The script** is `scripts/make-app.sh`. **The bundle** is the folder `Skylog.app` that it makes. **A given binary** is a built `skylog` that the variable `SKYLOG_BINARY` names. **The folder** is the first argument of the script, and `target/app` in the repository without one.

The script:

- **AC-1**: With a given binary, the script makes the bundle in the folder, which it makes if it is not there. It ends with exit code 0, and the last line it prints on stdout is the full path of the bundle.
- **AC-2**: It needs no Rust for that: with `PATH` as `/usr/bin:/bin` it does the same. The given binary has the same bytes after as before.
- **AC-3**: The bundle has these files and no others:

  ```text
  Contents/Info.plist
  Contents/MacOS/skylog
  Contents/Resources/Assets.car
  Contents/Resources/Skylog.icns
  Contents/Resources/LICENSE
  Contents/Resources/THIRD-PARTY-LICENSES.txt
  Contents/_CodeSignature/CodeResources
  ```

- **AC-4**: `Contents/MacOS/skylog` is the given binary, as far as it can be told: with `--help` it prints the usage text and ends with exit code 0.
- **AC-5**: Made a second time in the same folder, the bundle is made anew: a file that was put into the first one is gone, and what else is in the folder stays.
- **AC-6**: If `SKYLOG_BINARY` names nothing that is there, or a folder, the script ends with exit code 1 and a message on stderr that has the path. A folder that had no bundle has none after. With a second argument, or an argument that starts with `-`, it ends with exit code 2 and tells on stderr how it is called.
- **AC-7**: The script changes nothing that git sees: `git status --porcelain` of the repository is the same after as before, for a folder outside the repository and for `target/app`.

`Info.plist`:

- **AC-8**: `plutil -lint` passes for it, and it has:

  | Key | Value |
  | --- | --- |
  | `CFBundleExecutable` | `skylog` |
  | `CFBundleIdentifier` | `tech.skyak.skylog` |
  | `CFBundleName` | `Skylog` |
  | `CFBundlePackageType` | `APPL` |
  | `CFBundleInfoDictionaryVersion` | `6.0` |
  | `CFBundleShortVersionString` | The version of the workspace, `0.1.0` today |
  | `CFBundleVersion` | The same |
  | `CFBundleIconFile` | `Skylog` |
  | `CFBundleIconName` | `Skylog` |
  | `LSMinimumSystemVersion` | `14.0` |
  | `LSApplicationCategoryType` | `public.app-category.developer-tools` |
  | `NSHighResolutionCapable` | true |
  | `NSPrincipalClass` | `NSApplication` |
  | `NSHumanReadableCopyright` | `Copyright (c) 2026 Skyak Tech. MIT License.` |

- **AC-9**: `CFBundleDocumentTypes` has these three, in this order, each with `CFBundleTypeName`, `CFBundleTypeRole`, `LSHandlerRank` and one type in `LSItemContentTypes`:

  | Name | Role | Rank | Type |
  | --- | --- | --- | --- |
  | `Log File` | `Viewer` | `Default` | `com.apple.log` |
  | `Text` | `Viewer` | `Alternate` | `public.text` |
  | `File` | `Viewer` | `Alternate` | `public.data` |

The icon and the licenses:

- **AC-10**: `Contents/Resources/Skylog.icns` is an image that `sips` reads, at least 256 pixels wide. `xcrun assetutil --info` of `Contents/Resources/Assets.car` names `Skylog_Assets/mark` and `Skylog_Assets/lines`: the two layers of the icon. The files of `assets/Skylog.icon` are as they were.
- **AC-11**: `Contents/Resources/LICENSE` and `Contents/Resources/THIRD-PARTY-LICENSES.txt` are the files `LICENSE` and `THIRD-PARTY-LICENSES.txt` of the repository, byte for byte.

The signature:

- **AC-12**: `codesign --verify --deep --strict` passes for the bundle. `codesign -dv` tells `Identifier=tech.skyak.skylog` and `Signature=adhoc`.

The menu:

- **AC-13**: The first menu of the app is named `Skylog`, and its one item is `Quit Skylog`, which quits. All other menus and their items are as before.

`THIRD-PARTY-LICENSES.txt`, in the repository:

- **AC-14**: The **crates of the app** are those that `cargo tree -p skylog --edges normal --target aarch64-apple-darwin` names, without `skylog` and `skylog-core`. For each of them the file has a line that is its name, a space and its version, such as `roaring 0.11.5`, and nothing else.
- **AC-15**: The file has the text of the licenses. At least these are in it: `Permission is hereby granted, free of charge, to any` of MIT, `Version 2.0, January 2004` of Apache-2.0, and `Mozilla Public License Version 2.0` of MPL-2.0.
- **AC-16**: Every license that a crate of the app names, in what its manifest gives as its license, is one of these: `0BSD`, `Apache-2.0`, `BSD-2-Clause`, `BSD-3-Clause`, `BSL-1.0`, `CC0-1.0`, `LLVM-exception`, `MIT`, `MPL-2.0`, `Unicode-3.0`, `Unlicense`, `Zlib`. A name counts wherever it stands in an expression, also as one of several to choose from.

## Test plan

All tests are in new modules of the one binary `crates/skylog/tests/suite`, with names that start with `bundle_`. Existing tests stay as they are.

- **A given binary**: only the test of AC-4 gives `env!("CARGO_BIN_EXE_skylog")`, the debug build of about 120 MB. All others give a small program, such as a copy of `/usr/bin/true`: the script puts in what it is given. No test builds a release, and no test runs the script without `SKYLOG_BINARY`.
- **The folder**: a `TempDir`, but for one test of AC-7 that uses `target/app`. Tests that make a bundle do not share a folder.
- **Reading a plist**: `plutil -extract KEY raw`, and `plutil -convert json -o -` for the document types.
- **The files of the bundle**: every file under it, with its path from the bundle.
- **The menus**: `menu_names`, `menu_items` and `menu_item` of the suite.
- **The crates of the app**: the command of AC-14 with `--prefix none --format "{p}|{l}" --locked --offline`, run by the test with the `cargo` that runs the tests.
- **The tools**: `plutil`, `codesign`, `sips`, `xcrun` and `git` are on every Mac with Xcode, which building skylog needs already.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | integration | A folder two levels down that is not there. The last line of stdout is a path that is a folder named `Skylog.app` |
| AC-2 | integration | `env_clear`, then only `PATH`, `HOME` and `SKYLOG_BINARY`. The bytes of the given binary before and after |
| AC-3 | integration | The list, sorted, against the files found |
| AC-4 | integration | The output against `args::USAGE` |
| AC-5 | integration | A file `Contents/Resources/old.txt` put into the first, and a file `keep.txt` beside the bundle |
| AC-6 | integration | A path that is not there, and a folder: the code, the path in stderr, no `Skylog.app`. Two folders as arguments, and `--fast`: the code, stderr not empty, no bundle |
| AC-7 | integration | Both folders. `target/app` only in this test |
| AC-8 | integration | Each row. The version against `env!("CARGO_PKG_VERSION")` |
| AC-9 | integration | The three, with their four values each, and that there are three |
| AC-10 | integration | `sips -g pixelWidth`. Both names in what `assetutil` prints. The bytes of the three files of the icon before and after |
| AC-11 | integration | Both files |
| AC-12 | integration | The exit code of the first, and both texts in what the second prints on stderr |
| AC-13 | headless | `menu_names` is `Skylog`, `File`, `Edit`, `Filter`, `Go`, `Marks`, `View`, `Window`. The item of `Skylog`. One item of each other menu still gives its action |
| AC-14 | integration | Every crate the command gives, with ` (proc-macro)` and ` (*)` cut off and the `v` before the version taken away |
| AC-15 | integration | The three texts |
| AC-16 | integration | Each expression split at spaces, `/`, `(` and `)`, without `OR`, `AND` and `WITH`. The test names the crate and the license that is not on the list |

No test has a timing limit. The test of AC-4 writes about 120 MB, and no other test more than 10 MB.

## Constraints and notes

How the script is called, so that tests and code agree:

```text
scripts/make-app.sh [FOLDER]

  FOLDER          where Skylog.app is made (default: target/app)
  SKYLOG_BINARY   a built skylog to put into it, instead of building one
```

What the script does without `SKYLOG_BINARY`, which no test proves, as a release build takes minutes:

- It builds `skylog` with `cargo build --release --locked -p skylog`, without the `driver` feature, and puts that binary into the bundle.

Decisions of the user, on 2026-12-27:

- The name is `Skylog` in what macOS shows: the bundle, the Dock, the app menu. The command stays `skylog`.
- Skylog offers itself for `.log`, for any text and for any other file, so that `app.log.1` and `server.out` have it under `Open With`. macOS sees those two as plain data.
- The bundle says macOS 14.0, for Apple Silicon only.

Notes:

- `Info.plist` is kept in `assets/` as a file that `plutil -lint` passes, and the script fills in the version from `Cargo.toml`.
- The icon is compiled by `xcrun actool` with `--app-icon Skylog --platform macosx --minimum-deployment-target 14.0`. It gives both files of AC-3: `Assets.car` for macOS 26 and newer, `Skylog.icns` for older ones.
- The copy of the binary in the bundle may be stripped with `strip -x`.
- The whole bundle is signed after everything is in it, with `codesign --force --sign -`.
- `THIRD-PARTY-LICENSES.txt` is written by a second script, `scripts/licenses.sh`, with `cargo-about` 0.9.3, and is committed. `cargo-about` is a tool, not a dependency of a crate: the coder may install it with `cargo install --locked cargo-about@0.9.3`. Its settings and its template are in the repository. The script says how to install the tool if it is missing. No gate and no test runs it.
- When a dependency changes, the test of AC-14 fails until `scripts/licenses.sh` was run again. That is wanted.
- If a crate comes with a license that is not on the list of AC-16, the test fails. A person then looks at the license, and the list grows in a spec. GPL and its kin never get on it.
- No new dependency of any crate. `unsafe` stays forbidden. Both scripts are bash and pass `bash -n`.
- Tests of earlier specs do not name the app menu, so none changes.

Checked in review and not by tests:

- The script without `SKYLOG_BINARY` builds with `--locked` and without features.
- Nothing of the user's is in the bundle: no path of this Mac in `Info.plist`, and no extended attribute on a file.

When the code is finished:

- Run `scripts/make-app.sh` without `SKYLOG_BINARY`. Give the size of the bundle, and what `lipo -archs` and `otool -l` tell of its binary: `arm64`, and a `minos` that is not above 14.0.
- Run `scripts/licenses.sh` again: the file does not change.
- Look at the app. It gets a `HOME` of its own with a short path, such as one in `/tmp`, by `open --env`: the session of the user must not be read or written. Check that `~/Library/Application Support/skylog` of the user is as it was.
  - `open` the bundle: a window. The Dock has the icon and the name `Skylog`, and the menu bar `Skylog` with `Quit Skylog`. A screenshot of the screen, if it can be taken.
  - `open -a` the bundle with `a.log`: a tab with it, as in spec M8-1.
  - The icon as Finder shows it: `qlmanage -t -s 256` of the bundle, and the image in the final answer.
  - `Open With` of a `.log` and of a file named `app.log.1`, a double click, and a drop on the icon in the Dock need a hand and a screen: say so if they could not be done, they are then left for the user.
- macOS remembers a bundle it has opened. Take it out again with `lsregister -u` and the path of the bundle, so that an app in `/Applications` is not mixed up with it later. `lsregister` is in `/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/`.

Give what was seen in the final answer.

Then update the docs:

- AGENTS.md: a section "The app": how the bundle is made, where the icon and `Info.plist` are, and that `scripts/licenses.sh` is run when the test of AC-14 fails.
- PLAN.md: the row of M8: that the bundle is done with this spec, and that signing and the download are left for spec M8-3. The decisions: `tech.skyak.skylog`, macOS 14.0, Apple Silicon, the three file types.
- README.md: under "Run", how to make the app: `scripts/make-app.sh`, then `open target/app/Skylog.app`.

## Open questions

None.
