---
id: M7-4
title: A second skylog hands its files to the one that runs
status: implemented  # draft | approved | implemented
ui: false            # true = user-facing change, QA step runs
risk: medium         # low | medium | high (informs who merges, and how carefully)
source: https://github.com/skyaktech/skylog/issues/7
---

## Problem

`skylog b.log` in a terminal while skylog runs starts a second app. It shows all tabs of last time again, beside the window that has them already, and whichever of the two saves last decides what the session is.

## Goal

One skylog runs for a session. A second start hands its files to it and ends at once: they get tabs in the window that is open, and that window comes to the front. `--no-session` stands outside of this and is the way to a second window. If the one that runs does not answer, the second opens its files itself and leaves the session alone.

## Non-goals

- A double click on a file in Finder: M8. It will use `app::take` of this spec.
- An option that waits until the tab is closed, and one for a new window with the session.
- Telling in the terminal that a file cannot be opened: the window tells, as at a start.
- Windows and Linux: v0.1 is for macOS, and this spec may use what Unix has.
- A skylog of another user, or on another machine.
- Starts with a generated log, which are for measuring: they never hand over.
- Any change to the usage text.

## Acceptance criteria

Tabs and the **tab in front** are as in spec M7-1, the **session** as in spec M7-2.

A **request** is a list of files, which may be empty. The **folder** is where a skylog keeps its session. A skylog **has the folder** from when `claim` gave it `Claim::First` until its `Listener`, or the `Listening` made from it, is dropped.

Claiming, in `skylog-core`:

- **AC-1**: `instance::claim(folder, request, patience)` gives `Claim::First` if no other has the folder, and makes folders that are missing on the way. It then has made a socket at `instance::SOCKET` in the folder, which only its user can read and write.
- **AC-2**: If another has the folder and listens, `claim` gives `Claim::Sent`, and the function given to `Listener::listen` is called once with the same request: the same paths in the same order, also none, also a path twice, and paths with spaces, quotes, line breaks and characters outside ASCII.
- **AC-3**: Requests are taken one at a time, in the order they came: the function is never called while it still runs for another.
- **AC-4**: If another has the folder and gives no answer within `patience`, `claim` gives `Claim::Busy`. So it does if the answer is not the one of AC-7, and if the request has a path that is not text, which cannot be sent. If no other has the folder, such a request gets `Claim::First` as any other.
- **AC-5**: What an earlier skylog left behind is no other: a socket file that nothing listens on, and a plain file at its place. `claim` gives `Claim::First` then, and replaces it. After a `Listener` or a `Listening` was dropped the socket file is gone, and the next `claim` gives `Claim::First`.
- **AC-6**: If the folder cannot be had, `claim` gives `Claim::Alone` with a text for a person, and never panics: a plain file where the folder should be, a folder that cannot be written to, a folder at the place of the socket, and a path too long for a socket.
- **AC-7**: A request is one line on the socket, and the answer one line:

  ```text
  {"version":1,"files":["/var/log/app.log","/var/log/web.log"]}
  {"ok":true}
  ```

  A listener answers `{"ok":false,"error":"…"}`, with a text for a person, and does not call its function, for a line that is not JSON, a `version` other than 1 or none, and `files` that is no list of texts. Names it does not know are passed over.
- **AC-8**: Nothing that connects can stop a listener: one that connects and sends nothing, one that sends a megabyte without a line break, and one that closes in the middle of a line. A `claim` by another, started while each of these is still connected, gives `Claim::Sent`.
- **AC-9**: Of 8 threads that call `claim` at once for a folder that no one has, exactly one gets `Claim::First`. Once it listens, each of the others gets `Claim::Sent`, with a patience of a minute, and the function is called 7 times.

The app:

- **AC-10**: An app in which `app::take_requests` was not called listens to nothing, and a new window is as before this spec: every test of today passes as it is.
- **AC-11**: `app::take(request, cx)` opens the files of the request in the oldest window of the app that is open, as if they were chosen there with `Open…`, in their order: AC-6 to AC-8 of spec M7-1 hold for them. So each gets a new clean tab at the end, the first one the tab in front if that is empty, the last one is in front, and a file that a tab already has brings that tab to the front.
- **AC-12**: Files of a request that cannot be opened get no tab, and the others get theirs. The tab in front is that of the last file that could be opened. The window tells of them in one dialog, as in AC-7 of spec M7-3: `Cannot open` for one, and `Cannot open 3 files` with a line for each for more.
- **AC-13**: A request without files changes nothing in the window: its tabs, the tab in front, what each shows, and where the keys are.
- **AC-14**: A request that comes while a dialog of the app is open waits: nothing changes in the dialog or behind it. Its files get their tabs once the dialog is closed, without any other input. Several that wait keep their order.
- **AC-15**: A request that comes before the app has a window gets its tabs in the first window that opens, after the files of the start and the tabs of the session.
- **AC-16**: AC-17 to AC-19 of spec M7-3 hold with requests: files of a request come after those that are still being opened, in the order of the asking, and no file gets two tabs. Two requests with the same file in the same frame give one tab.
- **AC-17**: After a request with files the keys are where they are after `Open…` with the same files: in the upper pane of the tab in front, if a file was opened or a tab came to the front.
- **AC-18**: The tabs of a request are in the session as any other tab.
- **AC-19**: After `app::take_requests(listener, cx)`, a `claim` for the same folder from another thread gives `Claim::Sent`, and the window gets what `app::take` gives for that request, without any input to the window.
- **AC-20**: Listening costs no frames: with `app::take_requests` and no request, the window comes to rest, and 30 more frames change nothing.
- **AC-21**: A request that comes while the last window closes, or after it: nothing panics.

A start:

- **AC-22**: `app::instance_folder(&options, home)` gives the folder a start claims: the folder of `app::session_path`, whenever that gives a path. It gives `None` with `--no-session`, with a generated log, with `--bench` and without a home folder, and such a start claims nothing and listens to nothing.
- **AC-23**: While another skylog has the folder and listens, the real `skylog` hands over and ends: exit code 0, nothing on stdout or stderr, and no window. The request has its files in the order given, each as a full path from the root: one that was given from the folder it was started in is that folder with the path after it. `skylog` without a file gives a request without files. A file that is not there is in the request as any other.
- **AC-24**: `--help`, and a mistake in the arguments, send no request.

## Test plan

Tests of AC-1 to AC-9 are in `crates/skylog-core/tests/instance.rs`, without a window. Those of AC-22 are with the tests of the arguments, those of AC-23 and AC-24 in `cli.rs` of the suite. All others are headless, in new modules of the one binary `crates/skylog/tests/suite`, with names that start with `instance_`. Existing tests stay as they are: they never call `app::take_requests`.

- **The folder**: in a `TempDir`. A path too long for a socket: a folder in it with a name of 200 characters.
- **Another that has the folder**: a `Listener` from `claim` in the same test, which listens on a thread of its own and sends what it takes through a channel.
- **One that does not answer**: a `UnixListener` of `std` bound at `SOCKET` by the test, which accepts and stays silent. `patience` of 200 ms there: it is a wait that the criterion names, not a limit on speed.
- **What an earlier skylog left**: a `UnixListener` of `std` bound at `SOCKET` and dropped, which leaves its file.
- **A raw client**: a `UnixStream` of `std` that writes the bytes of the criterion.
- **Requests in the app**: `app::take`, in an `update`. Through the socket only for AC-19, which allows a wake from another thread first, as `init` in `follow_ui.rs`.
- **The real binary**: as `cli.rs` does, with `HOME` set to a `TempDir` made in `/tmp`, as the usual place for them is too long for a socket under `Library`. The test has the folder in it, `Library/Application Support/skylog`, and with a folder of its own to start in. Give each run the guard of `files::GUARD`, and kill it if it has not ended by then: it would have opened a window.

| Criterion | Level | Notes |
| --- | --- | --- |
| AC-1 | unit | A folder two levels down that is not there. The mode of the socket file: nothing for group and others |
| AC-2 | unit | Each kind of path named. A request with 1,000 files |
| AC-3 | unit | A function that sleeps 50 ms and counts how many run at once, 4 claims from 4 threads: never 2. The order of two claims made one after the other |
| AC-4 | unit | The silent one. One that answers `{"ok":false}`, and one that answers `hello`. A path of bytes that are no UTF-8: `Busy` with a listener, `First` without |
| AC-5 | unit | Each of them. Drop of `Listener` before `listen`, and of `Listening` after a request |
| AC-6 | unit | Each of them. The text is not empty |
| AC-7 | unit | A raw client with the line of the criterion: the answer, and what the function got. Each bad line: the answer starts with `{"ok":false`. An unknown name beside `files` |
| AC-8 | unit | Each of them, with a `claim` after it while it is still connected |
| AC-9 | unit | The example, 20 times over, each in a folder of its own |
| AC-10 | headless | A window, things done in it, a `TempDir` that stays empty |
| AC-11 | headless | One file on an empty window. Three files on a window with a tab that has chips: those stay. A file that a tab has, scrolled before. Two windows: only the older gets tabs |
| AC-12 | headless | The second of three is not there. Two of three: the title and the lines. All three: the tabs and the tab in front stay |
| AC-13 | headless | A window with three tabs, the second in front, the keys in the filter field with a text in it |
| AC-14 | headless | `Go to Line`, `Highlighters` and a `Cannot open` dialog: `tab_count` and the dialog while it is open, the tabs after it is closed. Two requests while it is open: their order |
| AC-15 | headless | `app::take` before `app::open`, with `Start::File` and with a session of two files |
| AC-16 | headless | `open_in_tab` with the huge file of spec M1-2 and a request with a file of one line, in the same frame. Two requests with the same file. A request in the update that follows `app::open` with a session |
| AC-17 | headless | The keys were in the filter field: a key of the pane after the request. One path that is not there, by a request and by Cmd-O, the dialog closed: the same has the keys |
| AC-18 | headless | `app::keep_session`, a request, the file after `Ui::settle` |
| AC-19 | headless | A request with two files, and one without |
| AC-20 | headless | `Ui::settle` comes back, then 30 frames that change nothing |
| AC-21 | headless | `app::take` in the update that removes the window, and one after it |
| AC-22 | unit | Each of them, with the home folder as an argument. The parent of `session_path` |
| AC-23 | unit | `skylog`, `skylog a.log sub/b.log /tmp/c.log a.log`, `skylog -- -x.log`, `skylog nothere.log`: the code, both outputs, the request |
| AC-24 | unit | `--help` and `--lines many` with the folder had: the function is not called |

No test has a timing limit. No test writes more than 20 MB.

## Constraints and notes

Interface, so that tests and code agree:

```rust
// skylog-core: instance.rs
/// The name of the socket in the folder.
pub const SOCKET: &str = "skylog.sock";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Request {
    pub files: Vec<PathBuf>,
}

pub enum Claim {
    /// No other has the folder: this one has it now.
    First(Listener),
    /// Another has it, and took the request.
    Sent,
    /// Another has it, and did not take the request.
    Busy,
    /// The folder cannot be had. With a text for a person.
    Alone(String),
}

pub fn claim(folder: &Path, request: &Request, patience: Duration) -> Claim;

impl Listener {
    /// Calls `take` for each request that comes, one at a time, on a thread of
    /// its own, until what it gives is dropped.
    pub fn listen(self, take: impl FnMut(Request) + Send + 'static) -> Listening;
}

pub struct Listening { /* ... */ }

// skylog: app.rs
/// The folder a start claims, if it does.
pub fn instance_folder(options: &Options, home: Option<&Path>) -> Option<PathBuf>;
/// The app takes the requests that come to the listener, from now on.
pub fn take_requests(listener: Listener, cx: &mut App);
/// What a request does.
pub fn take(request: Request, cx: &mut App);
```

What `run` does with a claim, which only AC-23 can prove by a test:

| `claim` gives | The start |
| --- | --- |
| `First` | The app as before this spec, with `take_requests` |
| `Sent` | Ends with exit code 0, without a window |
| `Busy` | As with `--no-session`: its files in tabs, no session read or kept, and it listens to nothing |
| `Alone` | As before this spec, with the session. It listens to nothing |

- `run` claims with a patience of 3 seconds, before any window, and with the paths made full by `std::path::absolute`, which reads no file.
- A listener answers once its function has the request, not once the tabs are there.
- No new dependency: sockets of `std::os::unix::net`, and `serde_json`, which `skylog-core` has. `unsafe` stays forbidden.
- How exactly one of several gets the folder is free: a lock on a file of the folder, or the socket alone. Whatever else is kept in the folder must not be `session.json` or `highlighters.json`, and must not outlive a skylog that was killed: the next `claim` gives `First`.
- A path too long for a socket is one of over about 100 bytes with `SOCKET`: do not work around it.
- `app::take` is what M8 will call for files that the system hands to a running app.
- The usage text stays: a test of spec M7-3 compares all of it.
- `LogView` and `MainView` know nothing of sockets.

Checked in review and not by tests:

- The UI thread never waits for a socket, and a request costs it no more than `Open…` with the same files.
- `Listening` lives as long as the app: the socket file is gone after a quit by Cmd-Q, and after the last window was closed.
- A request brings the window to the front, and the app before other apps.
- A line that is longer than a megabyte is not kept in memory, and a connection that stays silent is closed after a few seconds.
- `Busy` and `Alone` say nothing on stderr that a user would take for a fault.

When the code is finished, look at the running app, with `HOME` set to a folder of its own with a short path, such as one in `/tmp`:

- A first `skylog a.log` through the `driver` feature. Then a plain second `skylog b.log sub/c.log nothere.log` from another folder: its exit code and how long it took, and a screenshot of the first with its tabs and the dialog.
- A second `skylog --no-session d.log` meanwhile: it opens a window of its own.
- The first stopped with `kill -STOP`: a second `skylog e.log` opens its own window after about 3 seconds, and the session file is untouched after it quits. Then `kill -CONT`.
- The first killed with `kill -9`: the next `skylog` starts as the app and listens.
- That the window comes to the front needs a look at the screen: say so if it could not be seen, it is then left for the user.

Give what was seen in the final answer.

Then update the docs:

- README.md: that one skylog runs for a session and a second start hands its files over, what `--no-session` does with that, and what happens when the first does not answer.
- PLAN.md: the row of M7: that M7 is done with this spec. The decision: one app per session, by a socket in the folder of the session.
- AGENTS.md, "Tests": that an app listens only after `app::take_requests`, and that tests give requests with `app::take`.

## Open questions

None.
