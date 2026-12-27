---
id: M8-5
title: Skylog by Homebrew, from the tap of Skyak Tech
status: approved     # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: PLAN.md, milestone M8
---

## Problem

To get Skylog, a person downloads a zip, unpacks it, moves the app, and makes the `skylog` command by hand. A new version means all of that again. Skyed, the other app of Skyak Tech, comes with one command of Homebrew, and Skylog does not.

## Goal

`brew install skyaktech/tap/skylog` installs the app and the `skylog` command, and `brew upgrade` brings a new version. One command of the maintainer puts a published version into the tap, and CI installs it on a Mac that has never had Skylog.

This is the fifth and last spec for milestone M8. It comes after spec M8-4 is on `main`. It does for Skylog what step 7.3 did for Skyed, and that repository is the model, `skyaktech/skyed`, which this Mac has beside this one as `../skyed`: its `scripts/make-cask.sh`, `scripts/update-tap.sh`, `scripts/try-homebrew.sh`, `.github/workflows/try-homebrew.yml`, and the two jobs `cask` and `homebrew` of its `try-download.yml`.

## Non-goals

- Homebrew's own list of casks. The tap `skyaktech/homebrew-tap` is there already, and has the cask of Skyed.
- Anything in the tap but `Casks/skylog.rb`. The cask of Skyed is never touched.
- A formula that builds Skylog from its source.
- Any change to the app or to its bundle.
- Making the repository public, publishing a release, and running `scripts/update-tap.sh`: the user does that.
- Forcing Skylog to quit for an update.

## Acceptance criteria

A **version** is as in spec M8-3. The **cask** is what `scripts/make-cask.sh` prints on stdout. The **tap** is the repository `skyaktech/homebrew-tap`.

The cask, `scripts/make-cask.sh VERSION ZIP [ADDRESS]`:

- **AC-1**: With a first argument that is no version, it ends with exit code 2 and a message on stderr that has `three numbers`. With a second argument that names no file, it ends with exit code 1 and a message that has that name. Both print nothing on stdout.
- **AC-2**: The cask is valid Ruby, as `ruby -c` tells. It is the cask `skylog`, with `version` as the version, `sha256` as that of the bytes of the zip, `name "Skylog"`, `desc "Fast viewer for huge log files"` and `homepage "https://github.com/skyaktech/skylog"`.
- **AC-3**: Its `url` is `https://github.com/skyaktech/skylog/releases/download/v#{version}/Skylog-#{version}.zip`, which is where `scripts/draft-release.sh` of spec M8-3 puts the zip. With a third argument, its `url` is that argument.
- **AC-4**: It has `depends_on arch: :arm64`, `depends_on macos: :sonoma` and `app "Skylog.app"`.
- **AC-5**: It gives the command `skylog` with `command_wrapper "skylog", content:`, a script that Homebrew writes when it installs. The content is two lines: `#!/bin/sh`, then `exec '#{appdir}/Skylog.app/Contents/MacOS/skylog' "$@"`, which starts the app by its full path with all arguments. No line of the cask starts with `binary`, `preflight` or `postflight`.
- **AC-6**: It has `uninstall quit: "tech.skyak.skylog"`, and nothing else in `uninstall`: Homebrew asks Skylog to quit and never forces it. It has `zap trash: "~/Library/Application Support/skylog"`, and nothing else in `zap`.

The tap, `scripts/update-tap.sh VERSION`:

- **AC-7**: It refuses, with an exit code that is not 0, a message that has the text of the table, a tap that is as it was, and without a call of `gh workflow run`:

  | When | The message has |
  | --- | --- |
  | The argument is no version | `three numbers` |
  | The version is `0.0.0` | `0.0.0` |
  | `gh auth status` fails | `gh auth login` |
  | The zip of that version cannot be downloaded without logging in | `published` |
  | The tap cannot be cloned | `CONTRIBUTING.md` |

- **AC-8**: Otherwise the tap gets `Casks/skylog.rb`, which is the cask for that version and the zip it downloaded, in one commit with the message `skylog VERSION`, pushed to `main` of the tap. Every other file of the tap is as it was, `Casks/skyed.rb` among them. Then it runs `gh workflow run try-homebrew.yml` with `--ref main`, `--repo skyaktech/skylog` and `-f version=VERSION`, ends with exit code 0, and prints where the run of CI can be watched.
- **AC-9**: A later version replaces the file: the tap has one cask of Skylog. Run a second time with the same version, it makes no commit, says that the tap has this version already, starts CI again, and ends with exit code 0.
- **AC-10**: If `gh workflow run` fails, it ends with an exit code that is not 0 and a message that has `tap`: the tap has the version, and CI has to be started by hand.

The clean Mac:

- **AC-11**: `scripts/try-homebrew.sh` without `GITHUB_ACTIONS` as `true` ends with exit code 1 and a message on stderr that has `GitHub Actions`, and runs no `brew`.
- **AC-12**: `.github/workflows/try-homebrew.yml` starts by `workflow_dispatch` with an input `version`, and runs `scripts/try-homebrew.sh` on `xcode-27`. `.github/workflows/try-download.yml` has two jobs more: one runs `brew style` on a cask of `scripts/make-cask.sh`, and one runs `scripts/try-homebrew.sh` with the zip of the draft. The paths of its `pull_request` have `scripts/make-cask.sh` and `scripts/try-homebrew.sh`. AC-15 of spec M8-3 holds for both workflows.
- **AC-13**: `scripts/try-homebrew.sh` installs with the line of README.md that starts with `brew install `, so that CI runs what a person reads. It has no way around a refusal of macOS, as AC-16 of spec M8-3 tells.

The words:

- **AC-14**: The section `Download it` of README.md has the command `brew install skyaktech/tap/skylog` in a block of commands, before the way without Homebrew, and says that `brew upgrade` gets new versions. `.github/release-notes.md` has the same command. `Make a release` of CONTRIBUTING.md names `scripts/update-tap.sh`, after the step that publishes.

## Test plan

All tests are in new modules of the one binary `crates/skylog/tests/suite`, with names that start with `brew_`. Existing tests stay as they are, but for two of spec M8-4 that the last two lines of this list name.

No test installs anything, runs `brew`, or talks to GitHub. So:

- **A zip in a test**: any small file with that name. `make-cask.sh` only reads its bytes.
- **Valid Ruby**: `/usr/bin/ruby -c`, which every Mac has.
- **`update-tap.sh` in a test**: never against GitHub. With stand-ins first in `PATH` that note their arguments in a file: one for `gh`, whose `repo clone` clones a bare repository of the test, and one for `curl`, which writes a small file as the zip or fails. The bare repository starts with a `Casks/skyed.rb`. `PATH` is the folder of the stand-ins, then `/usr/bin:/bin`, and `HOME` is a `TempDir` with a `.gitconfig` that has a name and an address, as in `release_draft.rs` of spec M8-3: `update-tap.sh` commits as whoever git knows.
- **The workflows and scripts as text**: read as files, as in spec M8-3.
- **A test of spec M8-4**: `m8_4_ac8_the_commands_of_the_download_give_skylog` runs the commands of `Download it`, with the `PATH` of the gate after its stand-ins. As it is, it would run `brew install` on this Mac once the README has that command. So this change is made with the tests, before the README changes: the test leaves out the block that has `brew install` and runs the others, and it has a stand-in `brew` first in its `PATH` that fails when it is called. Change that and nothing else in it.
- **Another test of spec M8-4**: `m8_4_ac15_how_a_release_is_made_stays` holds `Make a release` of CONTRIBUTING.md to the file `readme_make_a_release.md`, which is that section as spec M8-3 left it. AC-14 changes the section. That test and that file are removed, and nothing else of `readme_contributing.rs`.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | integration | `v1.2.3`, `1.2`, and no argument. A path that is not there |
| AC-2 | integration | `ruby -c`. Each of the six texts, the `sha256` against one the test computes |
| AC-3 | integration | The default. With `file:///tmp/Skylog-1.2.3.zip` as the third argument |
| AC-4 | integration | The three texts |
| AC-5 | integration | The line that starts with `command_wrapper "skylog", content:`. After it the two lines of the content, in that order, with nothing between. No line that starts with `binary`, `preflight` or `postflight` |
| AC-6 | integration | Both texts. No `signal`, `kill`, `script`, `delete` or `launchctl` in the cask |
| AC-7 | integration | Each row: the code, the text, the tap's newest commit, what was noted for `gh` |
| AC-8 | integration | The file against `make-cask.sh` run by the test. The message of the commit. `Casks/skyed.rb` has its bytes. The arguments noted |
| AC-9 | integration | `1.2.3` then `1.2.4`: one file, two commits more. `1.2.4` again: no commit, the text, a second `workflow run` |
| AC-10 | integration | A `gh` that fails for `workflow run`: the code, the text, and the tap has the commit |
| AC-11 | integration | Without the variable, with a stand-in `brew` first in `PATH` that notes its calls: none |
| AC-12 | unit | The trigger and its input. The two jobs by what they run. The two paths. The checks of AC-15 of spec M8-3 for both files |
| AC-13 | unit | The script reads the line from README.md and does not have the command written out. None of the four ways around |
| AC-14 | unit | The command in a block, and its place before the commands that have `/usr/local/bin`. `brew upgrade`. The notes. The place of `update-tap.sh` after `publish` |

No test has a timing limit. No test writes more than 1 MB.

## Constraints and notes

How the scripts are called, so that tests and code agree:

```text
scripts/make-cask.sh VERSION ZIP [ADDRESS]

  ZIP       the download, for its checksum
  ADDRESS   where Homebrew gets the zip, for a trial (default: the release on GitHub)

scripts/update-tap.sh VERSION

scripts/try-homebrew.sh FOLDER_FOR_SCREENSHOTS VERSION_OR_ZIP
```

Why the command is a script and not a link: a script starts the app by its full path, and spec M8-1 saw that macOS then takes it as the app that runs. Spec M8-4 then saw by hand that a link does the same, and the README gives a link for the way without Homebrew. The cask keeps the script. It is a `command_wrapper`, which Homebrew writes and links as the command: `brew style` refuses a `preflight` that would write the script for a `binary`.

What `scripts/try-homebrew.sh` does on the Mac of CI, which only a run of the workflow proves:

1. It fails if the Mac has a Skylog or a `skylog` command.
2. With a zip, it makes a tap on that Mac whose cask has the address of that file, because nobody can download a draft. With a version, it uses the tap on GitHub.
3. It runs the `brew install` line of the README. The app is in `/Applications` with that version, its signature holds, and `skylog` is the command of Homebrew.
4. `skylog ~/hello.log`: macOS asks once whether to open the app, it answers `Open`, and the window has the title `hello.log`.
5. With a zip, it offers a version `1000.0.0` in the tap of that Mac and runs `brew upgrade`: the Skylog that ran has quit, a new one runs, and its window has `hello.log` again, from the session.
6. `brew uninstall`: the app and the command are gone, and no Skylog runs.
7. It keeps screenshots of the question, of the window and of the window after the update.

Notes:

- AC-7 of spec M8-4 holds on, and its test stays: `Download it` names the address of the releases before its first commands, which are now those of Homebrew. So the section names both ways in a sentence before them: Homebrew, or the zip from Releases.
- `update-tap.sh` downloads the zip with `curl` and without a login, as Homebrew does. So it fails for a draft, and for a repository that is private: the tap never has a version that nobody can get.
- `scripts/clean-mac.sh` of spec M8-3 is shared by both scripts for the clean Mac.
- `sonoma` is macOS 14, the oldest that `Info.plist` allows. `depends_on macos: :sonoma` means that version or a newer one, and `brew style` refuses the form `">= :sonoma"`.
- The cask of AC-2 to AC-6 gave no offense to `brew style` of Homebrew 7.0.22 on 2026-12-27. Homebrew will call `:sonoma` redundant once that is the oldest macOS it knows, and the job `cask` then tells.
- `zap` runs only when a person asks for it with `brew uninstall --zap`. It removes the session and the rules of the highlighters.
- The same three actions at the same commits as in spec M8-3. No other action. No new dependency of any crate. All scripts are bash and pass `bash -n`.
- The name is free in Homebrew: the lists of casks and formulae that this Mac had from it on 2026-12-27 have no `skylog`.

Checked in review and not by tests:

- `update-tap.sh` checks GitHub and the download before it changes the tap.
- No workflow can write to the tap: only a person can, from their Mac.
- The messages tell a person what to do next.

The coder does none of this: it pushes to another repository in the name of the user, and installs an app. It is left for the user, and the final answer says so. The day of the first release goes like this:

1. Make the repository `skyaktech/skylog` public. Homebrew downloads without a login.
2. `scripts/draft-release.sh 0.1.0`. Wait until CI has opened the draft on a clean Mac, and has installed it with Homebrew from a tap on another.
3. Publish the draft.
4. `scripts/update-tap.sh 0.1.0`. Wait until CI has installed it from the tap on GitHub.

When the code is finished, the coder does this much:

- `scripts/make-cask.sh 1.2.3` with a zip of `scripts/make-download.sh`, into a folder named `Casks`. If this Mac has Homebrew, `brew style` on that file: no offense. Give what it printed.
- Never `brew install` Skylog on this Mac, and never run `scripts/update-tap.sh`.

Give what was seen in the final answer.

Then update the docs:

- README.md, `.github/release-notes.md` and CONTRIBUTING.md: as AC-14 tells. The README also says that macOS asks once whether to open the app, that a Skylog installed another way goes to the Trash first, and that an update restarts Skylog with its tabs.
- PLAN.md: the row of M8: that Homebrew is done with this spec, and with it the specs of M8. What is left is for the user: the four steps above. The decision: the tap of Skyak Tech, not Homebrew's own list.
- AGENTS.md, "Releases": that no agent runs `scripts/update-tap.sh`, or `brew install` of Skylog.

## Open questions

None.
