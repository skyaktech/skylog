---
id: M8-1
title: Files that macOS hands to skylog get tabs
status: implemented     # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: low            # low | medium | high (informs who merges, and how carefully)
source: PLAN.md, milestone M8
---

## Problem

M8 makes skylog an app that Finder opens `.log` files with. macOS does not name such a file on the command line. It starts the app without arguments and then tells it which files to open, as URLs, and it tells an app that runs already the same way. skylog does not listen to that: after a double click it would start and show nothing of the file.

## Goal

Files that macOS asks skylog to open get tabs, whether skylog runs already or is being started for them, as if a second `skylog` had handed them over (spec M7-4).

This is the first spec for milestone M8.

## Non-goals

- The app bundle, its `Info.plist`, the icon and the association with `.log`: spec M8-2. Until then only a bundle made by hand gets files this way.
- A click on the icon in the Dock. It needs nothing: skylog quits with its last window, and macOS brings back a minimized window by itself.
- Files that macOS gives to a start that hands over and ends (AC-23 of spec M7-4): that start ends before it hears of them. This can only be when the skylog that runs is not this app to macOS, such as one that was built outside the bundle, or after `open -n`.
- URLs of anything but files, and a scheme of skylog's own, such as `skylog://`.
- `Open Recent`, and telling macOS which files were opened.
- `About skylog` and the other usual items of the app menu.
- Any change to the command line and its usage text.
- Windows and Linux.

## Acceptance criteria

Tabs and the **tab in front** are as in spec M7-1, the **session** as in spec M7-2. A **request** and `app::take` are as in spec M7-4.

A **URL** is a text as macOS gives it for a file, such as `file:///var/log/app.log`. An **escape** is a `%` with two hex digits after it, in any case of letters.

The file of a URL, in `skylog-core`:

- **AC-1**: `url::file_of_url` gives the path of a URL that is made of the scheme `file` in any case of letters, then `://`, then nothing or `localhost`, then a path that starts with `/`:

  | URL | Path |
  | --- | --- |
  | `file:///var/log/app.log` | `/var/log/app.log` |
  | `file://localhost/var/log/app.log` | `/var/log/app.log` |
  | `FILE:///var/log/app.log` | `/var/log/app.log` |
  | `file:///var/log/` | `/var/log/` |

- **AC-2**: An escape in the path is the byte it names. Everything else in the path stays as it is, also characters outside ASCII, `+`, `?` and `#`:

  | URL | Path |
  | --- | --- |
  | `file:///tmp/a%20b.log` | `/tmp/a b.log` |
  | `file:///tmp/caf%C3%A9.log` and `file:///tmp/caf%c3%a9.log` | `/tmp/café.log` |
  | `file:///tmp/café.log` | `/tmp/café.log` |
  | `file:///tmp/100%25.log` | `/tmp/100%.log` |
  | `file:///tmp/a%0Ab.log` | `/tmp/a`, a line break, `b.log` |
  | `file:///tmp/a+b.log` | `/tmp/a+b.log` |
  | `file:///tmp/%FF.log` | `/tmp/`, the byte `FF`, `.log`: a path that is no text |

- **AC-3**: It gives `None` for everything else, and never panics:

  | URL | Why |
  | --- | --- |
  | `https://example.com/app.log`, `skylog://open` | Another scheme |
  | `/var/log/app.log`, `app.log`, the empty text | No scheme |
  | `file:/var/log/app.log`, `file:app.log`, `file://`, `file://%2Ftmp/app.log` | Not `://` and then a `/`, with nothing or `localhost` between them |
  | `file://server/share/app.log` | Another machine |
  | `file:///tmp/a%2`, `file:///tmp/a%zz.log`, `file:///tmp/a%` | A `%` that starts no escape |
  | `file:///tmp/a%00b.log` | No path has a zero byte |

- **AC-4**: For every path from the root that has no zero byte, also one that is no text, two URLs give that path again: `file://` and then the path with each of its bytes but `/` as an escape, and `file://` and then the path with only those bytes as escapes that are not ASCII letters, digits or one of `/`, `-`, `.`, `_` and `~`.

The app:

- **AC-5**: `app::take_urls(urls, cx)` does what `app::take` does with a request of the files of these URLs, in their order. So AC-11 to AC-18 and AC-21 of spec M7-4 hold for URLs as for requests: the oldest window that is open gets the tabs, the last file is in front, a file that a tab already has brings that tab to the front, files that cannot be opened are told in one dialog, and URLs that come while a dialog of the app is open wait until it is closed.
- **AC-6**: A URL that `file_of_url` gives no path for is passed over, and the others get their tabs. Without any that names a file, also with no URL at all, `take_urls` changes what a request without files changes: nothing (AC-13 of spec M7-4).
- **AC-7**: URLs that come before the app has a window get their tabs in the first window that opens, after the files of the start and the tabs of the session, with the last of them in front. One of them that the session has gets no second tab. In an app that keeps no session, a start with `Start::Empty` after one URL has one tab: that file.

The way to the app:

- **AC-8**: `app::UrlQueue::put(urls)` needs no `App`. After `app::take_urls_from(queue, cx)`, the app does `take_urls` with what was put before that call, and with what is put after it, each list once and in the order they were put, without any input to a window. A clone of a queue is the same queue.
- **AC-9**: AC-7 holds for URLs that were put before `take_urls_from`, with a window that opens after that call.
- **AC-10**: Waiting for URLs costs no frames: with `take_urls_from` and nothing put, the window comes to rest, and 30 more frames change nothing.
- **AC-11**: A `put` while the last window closes, and one after it: nothing panics.

## Test plan

Tests of AC-1 to AC-4 are in `crates/skylog-core/tests/url.rs`, without a window. All others are headless, in new modules of the one binary `crates/skylog/tests/suite`, with names that start with `urls_`. Existing tests stay as they are.

- **The URL of a file in a test**: a helper of the tests makes it from the path, as the second way of AC-4. Where a criterion names escapes, the test writes the URL out.
- **Files**: in a `TempDir`. Among them one with a space in its name, one with `é`, and one with `%`.
- **A window and what it shows**: as the `instance_*` modules do, with their helpers for tabs and dialogs.
- **Before a window**: `take_urls`, or `put` and `take_urls_from`, before `app::open`. `app::keep_session` only where a criterion names a session.
- **The queue**: `put` on the thread of the test, which is that of the app. Then `Ui::settle`, and no key, click or other event to the window.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | unit | Each row |
| AC-2 | unit | Each row. `?` and `#` in a name stay |
| AC-3 | unit | Each URL named |
| AC-4 | unit | A property test for both ways, over paths of random bytes without zero. A failure it finds becomes a plain test |
| AC-5 | headless | One URL on an empty window. Three on a window with a tab that has chips: those stay. The URL of a file that a tab has, scrolled before, written with escapes for letters that need none. The second of three is not there: the dialog. The URL of a folder: the dialog `Cannot open`. `Go to Line` open: `tab_count` while it is open, the tabs after it is closed. `app::keep_session`: the file after `Ui::settle` |
| AC-6 | headless | `https://example.com/a.log` between two files: two tabs in their order. Only that one, and an empty list: a window with three tabs, the second in front, the keys in the filter field with a text in it, all as before |
| AC-7 | headless | `take_urls` before `app::open` with `Start::File`: the tab of the start, then that of the URL in front. With a session of two files and a URL for the first of them and for a third file: three tabs, the third in front. The last example of the criterion: `tab_count` is 1 |
| AC-8 | headless | Two lists put before the call and one after: the tabs in the order put. A `put` on a clone. Each file has one tab |
| AC-9 | headless | The session example of AC-7, through `put` and `take_urls_from` before `app::open` |
| AC-10 | headless | `Ui::settle` comes back, then 30 frames that change nothing |
| AC-11 | headless | `put` in the update that removes the window, and one after it |

No test has a timing limit. No test writes more than 20 MB.

## Constraints and notes

Interface, so that tests and code agree:

```rust
// skylog-core: url.rs
/// The file a URL names, if it names one on this machine.
pub fn file_of_url(url: &str) -> Option<PathBuf>;

// skylog: app.rs
/// URLs that macOS asked skylog to open, on their way to the app.
#[derive(Clone, Default)]
pub struct UrlQueue { /* ... */ }

impl UrlQueue {
    /// On the thread of the app, with no `App` at hand. Also before the app runs.
    pub fn put(&self, urls: Vec<String>);
}

/// The app takes what is in the queue, and what comes to it from now on.
pub fn take_urls_from(queue: UrlQueue, cx: &mut App);
/// What URLs from macOS do.
pub fn take_urls(urls: Vec<String>, cx: &mut App);
```

What `run` does, which no headless test can prove:

- It gives a queue to `Application::on_open_urls` before the app runs, and to `take_urls_from` once it does, before it opens the window. At a start for a file, macOS gives the URLs before the app has finished launching.
- It does so in every start that becomes an app: also with `--no-session`, with a generated log, and after `Claim::Busy` and `Claim::Alone`.
- A start that hands over ends as today, without an app.

Notes:

- No new dependency: escapes are few lines of `std`. `unsafe` stays forbidden.
- gpui gives each URL as the `absoluteString` of an `NSURL`, on the main thread, to a callback that has no `App`.
- The files of URLs go through `app::take`, so that everything spec M7-4 holds for requests is held by the same code, and what was fixed after it: files that come while the app quits are opened by the next start.
- The URL of a folder is a file that cannot be opened, as a folder is today.
- `LogView` and `MainView` know nothing of URLs.
- The menus keep their items, and the usage text stays: a test of spec M7-3 compares all of it.

Checked in review and not by tests:

- `put` comes back at once, and the UI thread never waits for a file: URLs cost it no more than `Open…` with the same files.
- URLs with a file bring the window to the front, and the app before other apps, as a request does.

When the code is finished, look at the running app. It takes a bundle made by hand, in `target/tmp/`: `Skylog.app/Contents/MacOS/skylog`, a build with the `driver` feature, and `Contents/Info.plist` with `CFBundleExecutable`, `CFBundleName`, `CFBundlePackageType` as `APPL`, and `CFBundleIdentifier` as `tech.skyak.skylog.try`. Nothing of it is committed, and it is removed after.

The session of the user must not be read or written: the app gets a `HOME` of its own with a short path, such as one in `/tmp`. `open` has `--env`, `--stdin` and `--stdout` for that and for the driver. Check that `~/Library/Application Support/skylog` of the user is as it was.

- skylog does not run: `open -a` the bundle with `a.log`. One window, one tab, `a.log`. A screenshot.
- It runs: `open -a` the bundle with `b.log` and a file with a space and an `é` in its name. Their tabs come in the same window, the last in front, and `pgrep` finds one skylog. A screenshot.
- Quit, then `open -a` the bundle with `c.log`: the tabs of the session and `c.log` in front.
- `open -a` the bundle with a folder: the dialog `Cannot open`.
- The binary of the bundle started from a terminal with `a.log`, then `open -a` the bundle with `b.log`: say whether `b.log` came to the one that runs, or macOS started a second one. The third non-goal counts on the first of the two.
- A double click in Finder and a drop on the icon in the Dock need a hand and a screen: say so if they could not be done, they are then left for the user.

Give what was seen in the final answer.

Then update the docs:

- PLAN.md: the row of M8: that files which macOS hands over get tabs with this spec, and that the bundle is left for spec M8-2.
- AGENTS.md, "Tests": that a test gives URLs of macOS with `app::take_urls`, and through a queue with `UrlQueue::put` after `app::take_urls_from`.
- README.md: nothing. Users get this with the bundle of spec M8-2.

## Open questions

None.
