---
id: M9-3
title: Downloads for Linux, a .tar.gz and an AppImage, built by CI and tried in containers
status: implemented     # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: PLAN.md, milestone M9
---

## Problem

Skylog runs on Linux since spec M9-2, but only for who builds it. There is no file to download. A desktop does not know Skylog: no entry among its apps, no icon, nothing under `Open With` for a `.log`, and a window that the desktop cannot tell from any other. The licenses of the 166 crates that only the Linux build has are in no file, and neither is that of the fonts. Nothing shows that a build runs on a Linux that never had Skylog.

## Goal

One script makes a `.tar.gz` and an AppImage of Skylog for the architecture it runs on, with a `.desktop` file that offers Skylog for `.log`, icons, licenses and the libraries skylog links. A workflow builds them on a runner of each architecture and tries each in containers of five Linux systems that never had Skylog.

This is the third of four specs for milestone M9. It comes after spec M9-2 is on `main`.

## Non-goals

- A release with these files, the draft, `scripts/draft-release.sh`, the notes of a release, the AUR: spec M9-4.
- README.md: spec M9-4. What a Linux needs to run Skylog is written there, from what the trial of this spec shows.
- `.deb`, `.rpm`, Flatpak, Snap.
- Signing, and updates from within the app or the AppImage.
- AppStream metadata, as a `metainfo.xml`.
- A Linux older than Ubuntu 24.04, which is glibc 2.39. Ubuntu 22.04 and Debian 12 are out.
- Libraries that skylog loads only when it runs: a Vulkan or GL driver, and what a display needs. The system has them.
- A trial on Wayland, and one with a desktop: the user looks in the VM.
- An SVG of the icon, and sizes other than the six.
- Any change of the Mac app but its `THIRD-PARTY-LICENSES.txt`, which gets longer.
- Running Docker in the gates, or in any test.
- A workflow that runs the gates.

## Acceptance criteria

A **version** is three numbers with dots between them, such as `1.2.3`. **ARCH** is what `uname -m` tells: `x86_64` or `aarch64`. **NAME** is `Skylog-VERSION-linux-ARCH`. The **id** is `tech.skyak.skylog`. A **given binary** is the file that `SKYLOG_BINARY` names. The **folder** is the second argument of `scripts/make-linux.sh`, and `target/linux` in the repository without one. The **tool** is `appimagetool`, the first of that name in `PATH`. The **runtime** is the file that `APPIMAGE_RUNTIME` names. The **tree** is what the `.tar.gz` has in its one folder.

The files of the repository:

- **AC-1**: `assets/linux/tech.skyak.skylog.desktop` is a desktop entry with these keys in the group `Desktop Entry`, and no other group:

  | Key | Value |
  | --- | --- |
  | `Type` | `Application` |
  | `Name` | `Skylog` |
  | `GenericName` | `Log Viewer` |
  | `Comment` | `Fast viewer for huge log files` |
  | `Exec` | `skylog %F` |
  | `Icon` | `tech.skyak.skylog` |
  | `Terminal` | `false` |
  | `Categories` | `Development;Utility;` |
  | `MimeType` | `text/x-log;text/plain;` |
  | `StartupWMClass` | `tech.skyak.skylog` |

- **AC-2**: `assets/linux/icon-32.png`, `icon-48.png`, `icon-64.png`, `icon-128.png`, `icon-256.png` and `icon-512.png` are PNG images, each as wide and as high as its name says.
- **AC-3**: `app::APP_ID` is `tech.skyak.skylog`. On Linux every window of Skylog gives it to the desktop as its app id, so that the desktop finds the `.desktop` file for the window. On macOS nothing changes.
- **AC-4**: `THIRD-PARTY-LICENSES.txt` is for all three builds. The **crates of the app** are those that `cargo tree -p skylog --edges normal` names for `aarch64-apple-darwin`, for `x86_64-unknown-linux-gnu` or for `aarch64-unknown-linux-gnu`, without `skylog` and `skylog-core`. For each of them the file has a line that is its name, a space and its version, and nothing else. Every license that one of them names is one of those of spec M8-2, AC-16, or `ISC`. One crate is an exception: `self_cell`, as long as its manifest gives exactly `Apache-2.0 OR GPL-2.0-only` as its license. Skylog takes it under `Apache-2.0`, and its `GPL-2.0-only` is not looked at. With any other text for its license, `self_cell` is checked as every other crate.

The script, `scripts/make-linux.sh VERSION [FOLDER]`:

- **AC-5**: With a first argument that is no version, it ends with exit code 2 and a message on stderr that has `three numbers`, and makes nothing: `v1.2.3`, `1.2`, `1.2.3-beta`, `1.2.3.4`, `1.2.3/x`, the empty text, and no argument. With a third argument, or a second that starts with `-`, it ends with exit code 2 and tells on stderr how it is called.
- **AC-6**: With a version, a given binary, the tool and the runtime, it makes `NAME.tar.gz` and `NAME.AppImage` in the folder, which it makes if it is not there. It ends with exit code 0, and the last two lines on stdout are the full paths of the two files, the `.tar.gz` first. The given binary has the same bytes after as before.
- **AC-7**: It refuses with exit code 1 and makes neither file: if `SKYLOG_BINARY` names nothing that is there, or a folder, with a message that has the path. Without the tool in `PATH`, and without `APPIMAGE_RUNTIME` or with one that names no file, with a message that has `scripts/get-appimage-tools.sh`.
- **AC-8**: The `.tar.gz` has one folder, `NAME`, and in it these files and no others, for a given binary that links no library but those of glibc:

  ```text
  bin/skylog
  share/applications/tech.skyak.skylog.desktop
  share/icons/hicolor/32x32/apps/tech.skyak.skylog.png
  share/icons/hicolor/48x48/apps/tech.skyak.skylog.png
  share/icons/hicolor/64x64/apps/tech.skyak.skylog.png
  share/icons/hicolor/128x128/apps/tech.skyak.skylog.png
  share/icons/hicolor/256x256/apps/tech.skyak.skylog.png
  share/icons/hicolor/512x512/apps/tech.skyak.skylog.png
  share/licenses/skylog/LICENSE
  share/licenses/skylog/THIRD-PARTY-LICENSES.txt
  share/licenses/skylog/FONTS-LICENSE.txt
  ```

  The `.desktop` file, the icons, `LICENSE` and `THIRD-PARTY-LICENSES.txt` are those of the repository, and `FONTS-LICENSE.txt` is `assets/fonts/LICENSE`, each byte for byte. `bin/skylog` runs as the given binary does.
- **AC-9**: In the `.tar.gz`, every name starts with `NAME/`, the owner and the group of every entry are `root` with the number 0, folders and `bin/skylog` have the mode 755 and every other file 644. Unpacked with `tar -xzf FILE -C DIR --strip-components=1`, the tree is in `DIR`, as `DIR/bin/skylog`.
- **AC-10**: The **libraries** of a binary are those it needs to start, as `ldd` names them, but those of glibc, the loader and `libgcc_s.so.1`. The script brings only libraries of this list: `libxcb.so.1`, `libxcb-xkb.so.1`, `libxkbcommon.so.0`, `libxkbcommon-x11.so.0`, `libXau.so.6`, `libXdmcp.so.6`, `libbsd.so.0`, `libmd.so.0`. If the given binary has a library that is not on it, the script ends with exit code 1 and a message on stderr that has the name of that library, and makes neither file.
- **AC-11**: Each library of the list that the binary has is in the tree as `lib/skylog/` and its name, as `lib/skylog/libxcb.so.1`, a file and not a link. For each package of Ubuntu that one of them is from, the tree has the file `copyright` of that package as `share/licenses/skylog/libraries/` and the name of the package. The skylog that the script builds itself finds its libraries there, wherever the tree is unpacked, and not those of the system.
- **AC-12**: The script calls the tool once, with a folder, the path of `NAME.AppImage`, and `--runtime-file` with the runtime. At that time the folder has: `usr/` with the tree in it, `AppRun` as a link to `usr/bin/skylog`, `tech.skyak.skylog.desktop` as in the repository, and `tech.skyak.skylog.png` and `.DirIcon`, which are both `icon-256.png`. If the tool fails, the script ends with exit code 1 and leaves neither file.
- **AC-13**: Made a second time in the same folder, both files are made anew, and what else is in the folder stays. The script changes nothing that git sees: `git status --porcelain` of the repository is the same after as before, for a folder outside the repository and for `target/linux`.

The tool, `scripts/get-appimage-tools.sh FOLDER`:

- **AC-14**: It gets `appimagetool` of version `1.9.1` and the runtime of release `20251108` of `AppImage/type2-runtime`, each for ARCH, with `curl`, and leaves them as `FOLDER/appimagetool`, which may be run, and `FOLDER/runtime`. The script has the SHA-256 of each of the four files, two for each architecture. If what it got has another, it ends with an exit code that is not 0, a message on stderr that has `SHA-256`, and leaves neither file. Without an argument it ends with exit code 2 and tells how it is called.

The trial, `scripts/try-linux.sh IMAGE FOLDER_FOR_SCREENSHOTS FILE...`:

- **AC-15**: It refuses, with a message on stderr and without starting a container: fewer than three arguments, and a file whose name ends in neither `.tar.gz` nor `.AppImage`, with exit code 2 and how it is called. A file that is not there, with exit code 1 and its path. A machine without `docker` in `PATH`, with a message that has `docker` and an exit code that is not 0.
- **AC-16**: For each file it starts a container of the image that has never had Skylog, Rust or a font, and ends with exit code 0 only if all of this holds there. Only a run shows it:
  - A `.tar.gz` is unpacked into `~/.local` as AC-9 tells. `desktop-file-validate` passes for the `.desktop` file there. After `update-desktop-database`, `xdg-mime query default text/x-log` tells `tech.skyak.skylog.desktop`.
  - An `.AppImage` is run as it is, with `--appimage-extract-and-run`, as a container has no FUSE. What `--appimage-extract` gives has the five things of AC-12 in its folder. Its `tech.skyak.skylog.desktop` has one line more than that of the repository, `X-AppImage-Version=` and the version, which the tool writes: the script gives it the version as `VERSION`.
  - `skylog --help` prints the usage text and ends with exit code 0.
  - `ldd` of skylog tells every library of AC-10 with a path in what was unpacked, and none as not found.
  - Started with a file `hello.log` on a display of X11 that no screen shows, skylog runs, and the display has a window with the title `hello.log` whose class is `tech.skyak.skylog`.
  - A screenshot of that display is in the folder for screenshots, one for each file.

The workflow:

- **AC-17**: `.github/workflows/linux-downloads.yml` starts by `workflow_dispatch` with an input `version`, and by `pull_request` for a list of paths that has the workflow itself, the three scripts and `assets/linux/**`. Each path of the list is a file or a folder of the repository. Without a version it takes that of `Cargo.toml`.
- **AC-18**: It builds on `ubuntu-24.04` and on `ubuntu-24.04-arm`: `scripts/get-appimage-tools.sh`, then `scripts/make-linux.sh` without a given binary. It keeps the two files of each as an artifact, `linux-x86_64` and `linux-aarch64`. Then, on a runner of the same architecture, it runs `scripts/try-linux.sh` with both files for each of the images `ubuntu:24.04`, `ubuntu:26.04`, `debian:13`, `fedora:latest`, and on `x86_64` also `archlinux:latest`, and keeps the screenshots with the run.
- **AC-19**: It has no `secrets.` in it, every `uses:` names a commit of 40 hex digits, and it has `contents: read` for all jobs and no other permission. It does not run `.skymill/gates.sh`, and no `cargo test`.

## Test plan

New tests are in new modules of the one binary `crates/skylog/tests/suite`, with names that start with `linux_download`. Those that run a script have `#[cfg(target_os = "linux")]`. Those that read a file as text run on both systems.

No test builds skylog for a release, starts a container, or fetches anything. So:

- **`make-linux.sh` in a test**: the real script, always with a given binary, a `TempDir` as the folder, a stand-in for the tool first in `PATH`, and a small file as the runtime.
- **A given binary**: a small program that links only glibc, such as a copy of `/usr/bin/true`. For AC-10, one that links a library outside the list: the test looks with `ldd` among programs as `bash`, `tar` and `gzip` of the machine, and fails if none has one.
- **The stand-in for the tool**: it notes its arguments and what the folder it is given has, with what the links point to, and writes a file where the AppImage is asked for. One that fails writes none.
- **`get-appimage-tools.sh` in a test**: with a stand-in for `curl` first in `PATH` that writes a few bytes.
- **`try-linux.sh` in a test**: with a stand-in for `docker` that notes its arguments, as in `linux_look.rs`.
- **The workflow and the scripts as text**: read as files. Only a run of the workflow shows that it works.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | unit | Each key and value, and that there is one group |
| AC-2 | unit | The first eight bytes of each file, and the two sizes in its `IHDR` |
| AC-3 | unit, by hand | The constant. That a window has it: the trial of AC-16, and the user in the VM |
| AC-4 | unit | The tests `m8_2_ac14` and `m8_2_ac16` of `bundle_licenses.rs` are changed for this: the crates of three targets, `ISC` more, and the exception for `self_cell` with exactly that text. `scripts/about.toml` names the three targets |
| AC-5 | integration | Each of them: the code, the text, and a folder that stays empty |
| AC-6 | integration | A folder two levels down. The version `12.34.56`. Both names with `uname -m` |
| AC-7 | integration | Each of the five: the code, the text, no file |
| AC-8 | integration | The list of `tar -tzf`, each file against that of the repository, and `bin/skylog` run |
| AC-9 | integration | What `tar -tvzf --numeric-owner` tells, and the unpacking with `--strip-components=1` |
| AC-10 | integration | The code, the name of the library in the text, no file |
| AC-11 | by hand | No small program links these libraries, and a test machine may have no `dpkg`. The coder shows it with a build in a container of `ubuntu:24.04`, and the trial of AC-16 shows it for every run |
| AC-12 | integration | What the stand-in noted. A stand-in that fails: the code, no file, also no `.tar.gz` |
| AC-13 | integration | A file put beside the first two stays. Both folders for git. `target/linux` only in this test, with the version `12.34.57` |
| AC-14 | integration, unit | Other bytes: the code, the text, no file. As text: `1.9.1`, `20251108`, four sums of 64 hex digits, `x86_64` and `aarch64` |
| AC-15 | integration | Each refusal, and nothing noted for `docker` |
| AC-16 | by hand | The coder, on the machine of the run, for `x86_64` and all five images. The workflow, for both architectures |
| AC-17 | unit | The triggers, the input, the paths and that each is there |
| AC-18 | unit | Both labels, the three scripts, the two names of the artifacts, the five images |
| AC-19 | unit | Each of them. The tests of spec M8-3, AC-15, and of spec M9-1, AC-13, hold for the new workflow as they are |

No test has a timing limit. No test writes more than 20 MB.

## Constraints and notes

How the scripts are called, so that tests and code agree:

```text
scripts/make-linux.sh VERSION [FOLDER]

  FOLDER            where the two files are made (default: target/linux)
  SKYLOG_BINARY     a built skylog to put into them, instead of building one
  APPIMAGE_RUNTIME  the runtime of the AppImage, a file
  appimagetool      in PATH

scripts/get-appimage-tools.sh FOLDER

scripts/try-linux.sh IMAGE FOLDER_FOR_SCREENSHOTS FILE...
```

Before the run, the user does this on the Mac, and brings it to `main`. The coder cannot: only Apple's tool renders `assets/Skylog.icon`. Without these files the run stops at the first attempt.

```sh
mkdir -p assets/linux
for s in 32 48 64 128 256 512; do
  "$(xcode-select -p)/../Applications/Icon Composer.app/Contents/Executables/ictool" \
    assets/Skylog.icon --export-image --output-file assets/linux/icon-$s.png \
    --platform macOS --rendition Default --width $s --height $s --scale 1
done
```

Decisions of the user, on 2026-12-29:

- The icons are those of the Mac, in six sizes, made by the user.
- The downloads bring the libraries that skylog links, as Zed does. Their licenses come along.
- The oldest Linux is Ubuntu 24.04. The downloads are built there, so they need glibc 2.39.
- `THIRD-PARTY-LICENSES.txt` is one file for all systems. The Mac app then also has the notices of crates it does not have.

What was found for this spec, at commit 6e0b87c:

- **Crates.** The build for Linux has 166 crates that the Mac build lacks. The two architectures differ by three: `multiversion`, `multiversion-macros` and `target-features`. One license is new, `ISC`, of `inotify`, `inotify-sys` and `libloading`. It goes on the list of `scripts/about.toml`, by this spec. One crate, `self_cell` 1.3.0, lets one choose: `Apache-2.0 OR GPL-2.0-only`. It comes through `cosmic-text`, `gpui_renderer_wgpu` and `gpui_platform_linux`. `cargo-about` takes the first of its list that a crate offers, which is `Apache-2.0`, so no GPL goes on any list. The rule of spec M8-2, AC-16, that a name counts also as one of several to choose from, stays for every other crate.
- **Libraries.** skylog links `libxcb.so.1`, `libxkbcommon.so.0` and `libxkbcommon-x11.so.0`. On Ubuntu 24.04 these bring the other five of AC-10. The eight are from the packages `libxcb1`, `libxcb-xkb1`, `libxkbcommon0`, `libxkbcommon-x11-0`, `libxau6`, `libxdmcp6`, `libbsd0` and `libmd0`, each with a `/usr/share/doc/PACKAGE/copyright`. The list of AC-10 is the gate for what comes along: a new library is a decision.
- **The type.** `text/x-log` is the type of `*.log` in `shared-mime-info`. Linux has no rank as macOS has. A desktop offers Skylog for it and for plain text, and takes it for `.log` where nothing else is set.
- **The app id.** `WindowOptions` of gpui has `app_id`. gpui gives it to Wayland as the app id, and to X11 as the class of the window.
- **appimagetool.** Version 1.9.1 fetches a runtime from the network unless `--runtime-file` names one. It is an AppImage itself. The runtime is linked statically, so an AppImage needs no `libfuse2`, but FUSE to mount itself. A container has none: there `--appimage-extract-and-run`, or `APPIMAGE_EXTRACT_AND_RUN=1`, runs one. The names of the files to fetch were not seen: the coder looks them up.
- **Runners.** GitHub has `ubuntu-24.04` and `ubuntu-24.04-arm` for public repositories, free. Both have Docker.

Notes:

- What stays on the system, for AC-10: `linux-vdso.so.1`, the loader, which is a name that starts with `ld-linux`, `libc.so.6`, `libm.so.6`, `libdl.so.2`, `libpthread.so.0`, `librt.so.1`, `libresolv.so.2`, `libutil.so.1` and `libgcc_s.so.1`.
- The script builds with `cargo build --release --locked -p skylog`, or what gives the same binary with a path to its libraries, and strips the copy it puts into the tree. How skylog finds `lib/skylog` is for the coder, as long as only the build of the script is changed: `cargo build` and `cargo test` of a developer stay as they are.
- The script works on any Linux for a given binary without libraries. With libraries it needs `dpkg-query`, and says so where there is none. Downloads for people are built on Ubuntu 24.04 only, which CI does.
- `scripts/try-linux.sh` installs in the container what the display, the drawing in software and the checks need. It keeps apart, in one place, the packages that Skylog itself needs to run on each system: spec M9-4 writes the README from that.
- The actions are those of `try-download.yml`, at the same commits. No other action.
- The artifacts are kept 7 days.
- A pull request from a fork runs the workflow too: it has no secret and may only read.
- No new dependency of any crate. All scripts are bash and pass `bash -n`.
- `THIRD-PARTY-LICENSES.txt` is written by `scripts/licenses.sh`, which needs `cargo-about` 0.9.3. If the machine of the run cannot have it, or cannot fetch the tool and the runtime of AC-14, the coder says so and stops.

Checked in review and not by tests:

- Nothing in the workflow can publish, sign, or read more than the repository.
- The sums of AC-14 are those of the files that the projects publish.
- The messages tell a person what to do next.

When the code is finished, the coder does this much, and gives what was seen in the final answer:

- In a container of `ubuntu:24.04` on the machine of the run: `scripts/get-appimage-tools.sh` and `scripts/make-linux.sh 0.0.0` without a given binary. The sizes of the two files, the libraries and the files of `share/licenses/skylog/libraries` in the tree, and where `ldd` finds each library.
- `scripts/try-linux.sh` with both files for each of the five images. The screenshots go to `.skymill/runs/M9-3/try/`.

Left for the user, and the final answer says so:

1. The pull request of this spec runs the workflow. Look at its screenshots for both architectures.
2. In the VM, which is `aarch64`: get the artifact `linux-aarch64` of that run. Start the AppImage by a double click. Unpack the `.tar.gz` into `~/.local`, log in again, and start Skylog from the apps of the desktop. The dock shows the icon and the name `Skylog` for the window. `Open With` of a `.log` offers Skylog, and a second `.log` opened so gets a tab in the Skylog that runs.

Then the docs:

- CONTRIBUTING.md: the three scripts under `Where things are`, that `assets` has the `.desktop` file and the icons for Linux, and that the icons are made again when the icon changes, with the loop above.
- AGENTS.md: a section for the downloads of Linux: the three scripts, that an agent may run them, `try-linux.sh` on a machine with Docker, and that only a run of `linux-downloads.yml` shows the trial for `aarch64`.
- PLAN.md: the row `Linux downloads`: the libraries that come along, Ubuntu 24.04 as the oldest Linux, the six icons from the Mac. The row of M9: the downloads are done with this spec, and what the user still looks at in the VM.
- README.md: nothing. Users get this with spec M9-4.

## Open questions

None.
