---
id: M8-3
title: A signed download, a draft release, and a clean Mac that opens it
status: implemented     # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: PLAN.md, milestone M8
---

## Problem

`Skylog.app` of spec M8-2 is signed ad hoc: it runs on the Mac that made it. On any other Mac, macOS blocks it as the work of an unknown developer. There is no file to download, no way to make a release, and nothing shows that a download opens on a Mac that has never had Skylog.

## Goal

One command on the maintainer's Mac makes `Skylog-1.2.3.zip`, signed with the Developer ID and checked by Apple, and uploads it as a draft release. CI opens that download on a Mac that has never had Skylog, before a person publishes it.

This is the third spec for milestone M8. It comes after spec M8-2 is on `main`. It does for Skylog what step 7.2 did for Skyed, and that repository is the model, `skyaktech/skyed`, which this Mac has beside this one as `../skyed`: its `scripts/make-download.sh`, `scripts/draft-release.sh`, `scripts/try-download.sh`, `scripts/clean-mac.sh` and `.github/workflows/try-download.yml`.

## Non-goals

- Publishing a release. A person does that, after CI has passed.
- A `.dmg`. The download is a zip, as for Skyed.
- Homebrew: spec M8-5.
- Signing by CI, and any secret in a workflow: the certificate and the password for Apple stay on the maintainer's Mac.
- CI for pull requests: build, lint and tests on GitHub.
- Intel Macs.
- Updates from within the app.
- A README for users: spec M8-4.
- Entitlements. If the app does not start with the hardened runtime, stop and say what it needs: that is a decision.

## Acceptance criteria

A **version** is three numbers with dots between them, such as `1.2.3`. A **given binary** is as in spec M8-2: `SKYLOG_BINARY`. The **folder** is the second argument of `scripts/make-download.sh`, and `target/download` in the repository without one. The **profile** is the name in `NOTARY_PROFILE`, and `skyed` without it.

The download, `scripts/make-download.sh VERSION [FOLDER]`:

- **AC-1**: With a first argument that is no version, it ends with exit code 2 and a message on stderr that has `three numbers`, and makes nothing: `v1.2.3`, `1.2`, `1.2.3-beta`, `1.2.3.4`, `1.2.3/x`, the empty text, and no argument.
- **AC-2**: With a version, a given binary and no `SIGN_AS`, it makes `Skylog.app` and `Skylog-VERSION.zip` in the folder, which it makes if it is not there. It ends with exit code 0, the last line on stdout is the full path of the zip, and stderr says that the download is not signed.
- **AC-3**: Unpacked with `ditto -x -k`, and with `unzip`, the zip gives `Skylog.app` and nothing beside it, and no file whose name starts with `._`.
- **AC-4**: The app in the zip has the version of the command as `CFBundleShortVersionString` and `CFBundleVersion`, also when `Cargo.toml` has another. Everything else of spec M8-2 holds for it: its files of AC-3 there, with `Contents/CodeResources` more if Apple's answer was put into it, and its `Info.plist` of AC-8 and AC-9 there.
- **AC-5**: `codesign --verify --deep --strict` passes for the app in the zip, and `codesign -dv` tells `Identifier=tech.skyak.skylog` and flags that have `runtime`: the hardened runtime, also without `SIGN_AS`.
- **AC-6**: It changes nothing that git sees: `git status --porcelain` of the repository is the same after as before, for a folder outside the repository and for `target/download`.
- **AC-7**: With `SIGN_AS` as the name of a certificate, it signs the app with `codesign` and `--sign` with that name, `--options runtime` and `--timestamp`. Then it sends the zip to Apple with `xcrun notarytool submit`, with `--keychain-profile` and the profile, and waits for the answer.
- **AC-8**: If Apple's answer has the status `Accepted`, it runs `xcrun stapler staple` for the app, and the zip it leaves is made after that: it has what `stapler` put into the app. With any other status, such as `Invalid` and `In Progress`, it ends with exit code 1, puts Apple's answer on stderr, and does not run `stapler`.

The draft, `scripts/draft-release.sh VERSION`:

- **AC-9**: It refuses, with an exit code that is not 0, a message that has the text of the table, and without a call of `gh release create`. The first six refuse before anything is built:

  | When | The message has |
  | --- | --- |
  | Something is not committed | `commit` |
  | `HEAD` is not the newest `origin/main` | `main` |
  | The version is not that of `Cargo.toml` | `Cargo.toml` |
  | `gh auth status` fails | `gh auth login` |
  | A release `vVERSION` is on GitHub, or `origin` has a tag `vVERSION` | `already` |
  | `xcrun notarytool history` with the profile fails | `CONTRIBUTING.md` |
  | `make-download.sh` fails | anything |
  | After the build, something is not committed or `HEAD` has moved | `during the build` |

- **AC-10**: Otherwise it runs `scripts/make-download.sh VERSION` with `SIGN_AS` as `Developer ID Application`. Then it runs `gh release create` with `vVERSION`, the zip, `--draft`, `--target` and the commit of `HEAD`, `--title` and `Skylog VERSION`, `--notes-file .github/release-notes.md` and `--generate-notes`. Then it runs `gh workflow run try-download.yml` with `--ref main` and `-f tag=vVERSION`. It ends with exit code 0 and prints where the run of CI can be watched. If `gh workflow run` fails, it ends with an exit code that is not 0 and a message that has `draft`: the draft is on GitHub, and CI has to be started by hand.
- **AC-11**: The version `0.0.0` is a trial. It may come from any commit that `origin` has on a branch, with any version in `Cargo.toml`. With a commit that `origin` does not have, it refuses with a message that has `push`.
- **AC-12**: It never publishes: every call of `gh release` it makes is `view` or `create` with `--draft`.

The clean Mac:

- **AC-13**: `scripts/try-download.sh` without `GITHUB_ACTIONS` as `true` ends with exit code 1 and a message on stderr that has `GitHub Actions`, and changes nothing on the Mac.
- **AC-14**: `.github/workflows/try-download.yml` starts by `workflow_dispatch` with an input `tag`, and by `pull_request` for a list of paths that has the workflow itself and every script it runs. Each path of the list is a file of the repository. It runs `scripts/try-download.sh`, on `xcode-27`.
- **AC-15**: No workflow of the repository has `secrets.` in it. Every `uses:` names a commit of 40 hex digits. The workflow has `contents: read` for all jobs, and `contents: write` only in the job that gets the download. The download is kept with `retention-days: 1`.
- **AC-16**: `scripts/try-download.sh` asks for `Notarized Developer ID`, and has no way around a refusal of macOS: neither `xattr -d` nor `xattr -c`, and no `spctl --add` or `--master-disable`.

The notes of a release:

- **AC-17**: `.github/release-notes.md` says what Mac is needed, with `Apple silicon` and `macOS 14`, and how to open the download. Neither it nor `README.md` sends anyone to `System Settings` or to a right click to get past a warning.

## Test plan

All tests are in new modules of the one binary `crates/skylog/tests/suite`, with names that start with `release_`. Existing tests stay as they are.

No test signs with a certificate, talks to Apple or GitHub, or installs anything. So:

- **`make-download.sh` in a test**: the real script in the repository, always with a given binary, a `TempDir` as the folder, and without `SIGN_AS`, but for AC-7 and AC-8.
- **A given binary**: a small program, such as a copy of `/usr/bin/true`.
- **AC-7 and AC-8**: with stand-ins first in `PATH`. One for `codesign` notes its arguments in a file, and signs ad hoc with the real one. One for `xcrun` notes its arguments, answers `notarytool submit` with a plist that has `status` and `id`, puts a file `Contents/CodeResources` into the app for `stapler staple`, and hands everything else to `/usr/bin/xcrun`. `SIGN_AS` is `Test`.
- **`draft-release.sh` in a test**: never in the repository. In a small repository of the test, in a `TempDir`, with a bare repository as its `origin`, a `Cargo.toml` with a version, a copy of the real `scripts/draft-release.sh`, and stand-ins for `gh`, `xcrun` and `scripts/make-download.sh` that note their arguments in a file. `PATH` is the folder of the stand-ins, then `/usr/bin:/bin`. `HOME` is the `TempDir`.
- **The workflow and the scripts as text**: read as files. Only a real run shows that the workflow works. These catch changes that would break it without a sound.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | integration | Each of them: the code, the text, and a folder that stays empty |
| AC-2 | integration | A folder two levels down. The version `12.34.56`, which `Cargo.toml` never has |
| AC-3 | integration | Both ways to unpack |
| AC-4 | integration | Both keys. The list of files, and three keys of `Info.plist` beside the version |
| AC-5 | integration | Both texts in what `codesign -dv` prints on stderr |
| AC-6 | integration | Both folders. `target/download` only in this test, with the version `12.34.57` |
| AC-7 | integration | The arguments noted for `codesign` and for `notarytool`. The profile without `NOTARY_PROFILE`, and with it as `other` |
| AC-8 | integration | `Accepted`: `stapler staple` is noted, and the zip has `Contents/CodeResources`. `Invalid` and `In Progress`: the code, no `stapler` |
| AC-9 | integration | Each row, with what was noted: no `release create`, and for the first six no build |
| AC-10 | integration | The three calls in their order, with each part named. A stand-in for `gh` that fails for `workflow run`: the code, the text, and `release create` was noted |
| AC-11 | integration | A branch that is not pushed, then pushed. `Cargo.toml` with `1.2.3` |
| AC-12 | integration | All that was noted for `gh` in the tests of AC-10 and AC-11 |
| AC-13 | integration | Without the variable, and with it as `false`. `/Applications/Skylog.app` is there or not as before |
| AC-14 | unit | The triggers, the paths and that each is a file, the two texts |
| AC-15 | unit | Each of them, for every file in `.github/workflows` |
| AC-16 | unit | The text, and that none of the four is in the script or in `scripts/clean-mac.sh` |
| AC-17 | unit | The texts in the notes. Both files for the two detours |

No test has a timing limit. No test writes more than 20 MB.

## Constraints and notes

How the scripts are called, so that tests and code agree:

```text
scripts/make-download.sh VERSION [FOLDER]

  FOLDER          where Skylog.app and Skylog-VERSION.zip are made (default: target/download)
  SKYLOG_BINARY   as for scripts/make-app.sh
  SIGN_AS         the name of a certificate: sign with it, and let Apple check the download
  NOTARY_PROFILE  the keychain profile with the password for Apple (default: skyed)

scripts/draft-release.sh VERSION

scripts/try-download.sh ZIP FOLDER_FOR_SCREENSHOTS
```

Decisions of the user, on 2026-12-27:

- The download is a zip, as for Skyed. The row of M8 in PLAN.md, which says `.dmg`, is corrected.
- A clean Mac is tried by GitHub Actions, now. It is the first workflow of this repository. A run costs about a minute on a Mac of GitHub, which counts only while the repository is private: it becomes public before the first release.
- The profile is `skyed`, which this Mac has from the releases of Skyed, for the same Apple account.

What `scripts/try-download.sh` does on the Mac of CI, which only a run of the workflow proves:

1. It fails if the Mac has a Skylog.
2. It marks the zip as downloaded, has Archive Utility unpack it as a double click does, and moves the app to `/Applications`.
3. It fails unless `codesign --verify --deep --strict` passes, `spctl --assess --type execute` tells `source=Notarized Developer ID`, and `xcrun stapler validate` passes.
4. It opens the app. macOS asks once whether to open an app from the Internet: it answers `Open`, and fails if macOS asks anything else or the app does not run.
5. It quits the app, writes a file `hello.log`, and opens it with `open -a Skylog`: the app runs and its window has the title `hello.log`.
6. It keeps a screenshot of the question and one of the window, and the workflow keeps them with the run.

Notes:

- `make-download.sh` makes the app with `scripts/make-app.sh` in the folder, sets the version, and signs it anew: the signature of spec M8-2 is replaced. `make-app.sh` stays as it is.
- The zip is made with `ditto -c -k --norsrc --noextattr --noqtn --noacl --keepParent`.
- The actions are those of Skyed's workflow, at the same commits: `actions/checkout` 7.0.1 at `3d3c42e5aac5ba805825da76410c181273ba90b1`, `actions/upload-artifact` 7.0.2 at `cf430e030ddbb5b0abf93d22962f4752f3646cd9`, `actions/download-artifact` 8.0.2 at `9000827ccba6bdab643e8b6fd33ac0654aef8333`. No other action.
- Started by hand, the workflow tries the release or draft of its `tag`. Started by a pull request, it tries the newest one, and fails if there is none.
- A pull request from a fork does not run the workflow: it could not see a draft.
- No new dependency of any crate. All scripts are bash and pass `bash -n`.
- Releases are built on the maintainer's Mac, not by CI, for the reasons of Skyed's `docs/decisions/007-releases.md`.

Checked in review and not by tests:

- `draft-release.sh` asks GitHub and Apple before it builds, so that a release does not fail after minutes of building.
- Nothing in a workflow can publish, sign, or read more than the repository.
- The messages tell a person what to do next.
- `make-download.sh` does not make or change the bundle in `target/app`.

The coder does none of this: it signs with the certificate of the user, sends the app to Apple in the user's name, uploads to GitHub and starts CI. It is left for the user, and the final answer says so, with these steps:

1. The branch of this spec is pushed, and its pull request is open. The run of the workflow for that pull request fails: there is no draft yet.
2. `scripts/draft-release.sh 0.0.0`, from that branch. It uploads the draft, and then says that CI could not be started: GitHub starts a workflow by hand only once `main` has it.
3. Run the failed run of the pull request again. It now gets the draft `v0.0.0` and opens it on a clean Mac. Look at its two screenshots.
4. Delete the draft `v0.0.0`. Never publish it.

When the code is finished, the coder does this much:

- `scripts/make-download.sh 0.0.0` without `SKYLOG_BINARY` and without `SIGN_AS`: a release build, signed ad hoc with the hardened runtime. Give the size of the zip.
- Of its binary: `lipo -archs` tells `arm64`, and `otool -L` only libraries in `/usr/lib/` and `/System/Library/`.
- Look at that app, with a `HOME` of its own as in spec M8-2: it starts with the hardened runtime, shows a window, and opens `a.log` by `open -a`. A screenshot. If it does not start, stop: see the last non-goal.
- Take it out of what macOS remembers, with `lsregister -u`, as in spec M8-2.

Give what was seen in the final answer.

Then update the docs:

- CONTRIBUTING.md, new: how a release is made, step by step, what to check before publishing a draft, and what a Mac needs once to make releases: the certificate, `gh auth login`, and `xcrun notarytool store-credentials` for the profile.
- PLAN.md: the row of M8: a zip in place of `.dmg`, and that the download and the draft are done with this spec. Under "Open": the question of the Developer ID is answered. The decisions: built on the maintainer's Mac, a zip, CI only to try a download.
- AGENTS.md: a section "Releases" that points to CONTRIBUTING.md, and says that no agent runs `scripts/draft-release.sh`, or `scripts/make-download.sh` with `SIGN_AS`.
- README.md: nothing. Users get this with spec M8-4.

## Open questions

None.
