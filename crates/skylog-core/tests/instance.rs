//! One skylog for a folder, and requests that others hand to it. Spec M7-4,
//! AC-1 to AC-9.

use std::{
    ffi::OsStr,
    fs,
    io::{BufRead as _, BufReader, Write as _},
    os::unix::{
        ffi::OsStrExt as _,
        fs::{FileTypeExt as _, PermissionsExt as _},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    process,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, Receiver},
    },
    thread,
    time::Duration,
};

use serde_json::{Value, json};
use skylog_core::instance::{
    Claim, Listener, Listening, Request, SOCKET, claim, is_of_this_process,
};
use tempfile::TempDir;

/// The patience where an answer comes, and a guard against a hang. Not a
/// limit on speed.
const A_MINUTE: Duration = Duration::from_secs(60);
/// The patience where none comes.
const SHORT: Duration = Duration::from_millis(200);
/// The line of AC-7.
const LINE: &str = r#"{"version":1,"files":["/var/log/app.log","/var/log/web.log"]}"#;

fn temp_dir() -> TempDir {
    tempfile::tempdir().expect("make a temporary folder")
}

fn request<P: AsRef<Path>>(files: &[P]) -> Request {
    let files = files.iter().map(|file| file.as_ref().to_owned()).collect();
    Request { files }
}

/// What a claim gave, to compare and to print.
fn told(claim: &Claim) -> String {
    match claim {
        Claim::First(_) => "First".into(),
        Claim::Sent => "Sent".into(),
        Claim::Busy => "Busy".into(),
        Claim::Alone(text) => format!("Alone: {text}"),
    }
}

/// Claims a folder that no other has.
#[track_caller]
fn first(folder: &Path) -> Listener {
    match claim(folder, &Request::default(), A_MINUTE) {
        Claim::First(listener) => listener,
        other => panic!("{}, not First", told(&other)),
    }
}

#[track_caller]
fn assert_sent(folder: &Path, request: &Request, when: &str) {
    assert_eq!(told(&claim(folder, request, A_MINUTE)), "Sent", "{when}");
}

/// Another that has the folder, and tells what it takes.
struct Other {
    taken: Receiver<Request>,
    listening: Listening,
}

impl Other {
    #[track_caller]
    fn new(folder: &Path) -> Self {
        Self::listen(first(folder))
    }

    fn listen(listener: Listener) -> Self {
        let (send, taken) = mpsc::channel();
        let listening = listener.listen(move |request| {
            let _ = send.send(request);
        });
        Self { taken, listening }
    }

    #[track_caller]
    fn next(&self, when: &str) -> Request {
        let next = self.taken.recv_timeout(A_MINUTE);
        next.unwrap_or_else(|_| panic!("{when}: the function was not called"))
    }

    /// Asserts that it took nothing that [`Self::next`] did not give: a
    /// request that is sent now is the next one.
    #[track_caller]
    fn assert_took_no_more(&self, folder: &Path, when: &str) {
        let last = request(&["/the last one"]);
        assert_sent(folder, &last, when);
        assert_eq!(self.next(when), last, "{when}: one more call");
    }
}

fn connect(folder: &Path) -> UnixStream {
    let stream = UnixStream::connect(folder.join(SOCKET)).expect("connect to the socket");
    stream.set_read_timeout(Some(A_MINUTE)).unwrap();
    stream
}

/// Sends a line, and gives the line that comes back.
fn exchange(folder: &Path, line: &[u8]) -> String {
    let mut stream = connect(folder);
    stream.write_all(&[line, b"\n"].concat()).expect("send");
    let mut answer = String::new();
    let read = BufReader::new(stream).read_line(&mut answer);
    read.expect("read the answer");
    answer
}

/// Another that is no skylog: it gives `answer` for each line, and tells the
/// lines.
fn answers(folder: &Path, answer: &'static str) -> Receiver<String> {
    let listener = UnixListener::bind(folder.join(SOCKET)).expect("bind the socket");
    let (send, lines) = mpsc::channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let stream = stream.expect("accept");
            let mut line = String::new();
            let read = BufReader::new(&stream).read_line(&mut line);
            // It may only have looked whether someone listens.
            if read.is_ok_and(|bytes| bytes > 0) {
                let _ = writeln!(&stream, "{answer}");
                let _ = send.send(line);
            }
        }
    });
    lines
}

// AC-1

#[track_caller]
fn assert_socket(folder: &Path, when: &str) {
    let metadata = fs::symlink_metadata(folder.join(SOCKET));
    let metadata = metadata.unwrap_or_else(|error| panic!("{when}: no socket: {error}"));
    assert!(metadata.file_type().is_socket(), "{when}: not a socket");
    let mode = metadata.permissions().mode() & 0o777;
    assert_eq!(mode & 0o077, 0, "{when}: for others, mode {mode:o}");
    assert_eq!(mode & 0o600, 0o600, "{when}: for the user, mode {mode:o}");
}

#[test]
fn ac1_the_first_gets_the_folder_and_makes_a_socket() {
    assert_eq!(SOCKET, "skylog.sock");
    let dir = temp_dir();
    let missing = dir.path().join("a").join("b");
    for folder in [dir.path(), &missing] {
        let when = format!("{folder:?}");
        let listener = first(folder);
        assert_socket(folder, &when);
        let other = Other::listen(listener);
        assert_socket(folder, &format!("{when}, listening"));
        drop(other);
    }
}

#[test]
fn ac1_two_folders_have_nothing_to_do_with_each_other() {
    let (one, two) = (temp_dir(), temp_dir());
    let _one = Other::new(one.path());
    let _two = Other::new(two.path());
}

// AC-2

#[test]
fn ac2_the_one_that_listens_gets_the_same_request() {
    let dir = temp_dir();
    let other = Other::new(dir.path());
    let requests = [
        request(&["/var/log/app.log"]),
        request::<&str>(&[]),
        request(&["/z.log", "/a.log", "/m.log"]),
        request(&["/a.log", "/b.log", "/a.log"]),
        request(&["/with some  spaces/ a .log"]),
        request(&["/it's \"quoted\".log", "/back\\slash.log"]),
        request(&["/two\nlines.log", "/a\r\nb\tc.log", "/ends with\n"]),
        request(&["/dnevnik/čšž.log", "/日志/🦀.log", "/e\u{301}.log"]),
    ];
    for request in &requests {
        let when = format!("{request:?}");
        assert_sent(dir.path(), request, &when);
        // Were one of them taken twice, it would come in place of the next.
        assert_eq!(other.next(&when), *request);
    }
    other.assert_took_no_more(dir.path(), "all of them");
}

#[test]
fn ac2_a_request_with_a_thousand_files() {
    let dir = temp_dir();
    let other = Other::new(dir.path());
    let files: Vec<PathBuf> = (0..1_000)
        .map(|n| PathBuf::from(format!("/var/log/of a service/number {n}.log")))
        .collect();
    let request = request(&files);
    assert_sent(dir.path(), &request, "a thousand files");
    assert_eq!(other.next("a thousand files"), request);
    other.assert_took_no_more(dir.path(), "a thousand files");
}

// AC-3

#[test]
fn ac3_the_function_never_runs_twice_at_once() {
    let dir = temp_dir();
    let [running, most, calls] = [(); 3].map(|()| Arc::new(AtomicUsize::new(0)));
    let _listening = first(dir.path()).listen({
        let (running, most, calls) = (running.clone(), most.clone(), calls.clone());
        move |_| {
            let now = running.fetch_add(1, Ordering::SeqCst) + 1;
            most.fetch_max(now, Ordering::SeqCst);
            thread::sleep(Duration::from_millis(50));
            running.fetch_sub(1, Ordering::SeqCst);
            calls.fetch_add(1, Ordering::SeqCst);
        }
    });
    thread::scope(|scope| {
        for n in 0..4 {
            let folder = dir.path();
            scope.spawn(move || {
                let request = request(&[format!("/{n}.log")]);
                assert_sent(folder, &request, &format!("claim {n}"));
            });
        }
    });
    // The answer may come while the last call still runs.
    for _ in 0..A_MINUTE.as_millis() {
        if calls.load(Ordering::SeqCst) == 4 {
            break;
        }
        thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(calls.load(Ordering::SeqCst), 4, "calls");
    assert_eq!(most.load(Ordering::SeqCst), 1, "calls at once");
}

#[test]
fn ac3_two_claims_one_after_the_other_keep_their_order() {
    let dir = temp_dir();
    let other = Other::new(dir.path());
    let requests = [request(&["/z.log"]), request(&["/a.log"])];
    for request in &requests {
        assert_sent(dir.path(), request, "one after the other");
    }
    assert_eq!([(); 2].map(|()| other.next("both")), requests);
}

#[test]
fn ac3_requests_that_wait_for_the_function_keep_their_order() {
    let dir = temp_dir();
    let (send, taken) = mpsc::channel();
    let (go, gate) = mpsc::channel::<()>();
    let _listening = first(dir.path()).listen(move |request| {
        // Until `go` is dropped.
        let _ = gate.recv();
        let _ = send.send(request);
    });
    let requests: Vec<Request> = (0..5)
        .map(|n| request(&[format!("/{}.log", 9 - n)]))
        .collect();
    let connected: Vec<UnixStream> = requests
        .iter()
        .map(|request| {
            let line = json!({ "version": 1, "files": &request.files });
            let mut stream = connect(dir.path());
            stream.write_all(format!("{line}\n").as_bytes()).unwrap();
            // So that it has come before the next one is sent.
            thread::sleep(Duration::from_millis(50));
            stream
        })
        .collect();
    drop(go);
    let order: Vec<Request> = requests
        .iter()
        .map(|_| taken.recv_timeout(A_MINUTE).expect("a call"))
        .collect();
    assert_eq!(order, requests);
    drop(connected);
}

// AC-4

#[test]
fn ac4_one_that_accepts_and_stays_silent() {
    let dir = temp_dir();
    let listener = UnixListener::bind(dir.path().join(SOCKET)).expect("bind the socket");
    thread::spawn(move || {
        let mut held = Vec::new();
        for stream in listener.incoming() {
            held.push(stream);
        }
    });
    for when in ["the first claim", "the second claim"] {
        let claimed = claim(dir.path(), &request(&["/a.log"]), SHORT);
        assert_eq!(told(&claimed), "Busy", "{when}");
    }
}

#[test]
fn ac4_one_that_has_the_folder_and_does_not_listen() {
    let dir = temp_dir();
    let listener = first(dir.path());
    let claimed = claim(dir.path(), &request(&["/a.log"]), SHORT);
    assert_eq!(told(&claimed), "Busy");
    // It still has the folder.
    let other = Other::listen(listener);
    assert_sent(dir.path(), &request(&["/b.log"]), "once it listens");
    drop(other);
}

#[test]
fn ac4_another_answer_than_that_of_a_listener() {
    for answer in [
        r#"{"ok":false}"#,
        r#"{"ok":false,"error":"no"}"#,
        "hello",
        "",
    ] {
        let dir = temp_dir();
        let _lines = answers(dir.path(), answer);
        // Not a minute: it may ask again for as long.
        let patience = Duration::from_secs(3);
        let claimed = claim(dir.path(), &request(&["/a.log"]), patience);
        assert_eq!(told(&claimed), "Busy", "for the answer {answer:?}");
    }
}

#[test]
fn ac4_a_path_that_is_not_text() {
    let dir = temp_dir();
    let no_text = Path::new(OsStr::from_bytes(b"/var/log/\xff\xfe.log"));
    let request = request(&[Path::new("/a.log"), no_text]);
    let Claim::First(listener) = claim(dir.path(), &request, A_MINUTE) else {
        panic!("not First, though no other has the folder");
    };
    let other = Other::listen(listener);
    let claimed = claim(dir.path(), &request, A_MINUTE);
    assert_eq!(told(&claimed), "Busy", "another has the folder");
    other.assert_took_no_more(dir.path(), "a path that is not text");
}

/// `skylog <(command)` and `skylog /dev/stdin < file`. In the other process
/// such a path is another file.
#[test]
fn a_path_of_a_file_that_only_this_process_has_open() {
    for path in [
        "/dev/fd/5",
        "/dev/stdin",
        "/dev/stdout",
        "/dev/stderr",
        "/dev/./fd/5",
    ] {
        let dir = temp_dir();
        let request = request(&["/a.log", path]);
        let Claim::First(listener) = claim(dir.path(), &request, A_MINUTE) else {
            panic!("{path}: not First, though no other has the folder");
        };
        let other = Other::listen(listener);
        let claimed = claim(dir.path(), &request, A_MINUTE);
        assert_eq!(told(&claimed), "Busy", "{path}: another has the folder");
        other.assert_took_no_more(dir.path(), path);
    }
}

#[test]
fn a_path_that_looks_like_one_of_this_process() {
    let dir = temp_dir();
    let other = Other::new(dir.path());
    for path in [
        "/dev/fd.log",
        "/dev/stdin.log",
        "/var/dev/fd/5",
        "/dev/null",
    ] {
        let request = request(&[path]);
        assert_sent(dir.path(), &request, path);
        assert_eq!(other.next(path), request);
    }
}

/// As `<(command)` is named by zsh on Linux, where bash has `/dev/fd/63`. A Mac
/// has no such path, and the answer is the same there.
#[test]
fn a_path_in_proc_of_a_file_that_only_this_process_has_open() {
    let own = process::id();
    for path in [
        "/proc/self/fd/11",
        "/proc/./self/fd/11",
        "/proc/thread-self/fd/11",
        &format!("/proc/{own}/fd/11"),
    ] {
        assert!(is_of_this_process(Path::new(path)), "{path}");
        let dir = temp_dir();
        let other = Other::new(dir.path());
        let claimed = claim(dir.path(), &request(&["/a.log", path]), A_MINUTE);
        assert_eq!(told(&claimed), "Busy", "{path}: another has the folder");
        other.assert_took_no_more(dir.path(), path);
    }
}

#[test]
fn a_path_in_proc_that_is_the_same_for_every_process() {
    let dir = temp_dir();
    let other = Other::new(dir.path());
    let own = process::id();
    for path in [
        "/proc/kmsg",
        "/proc/selfish/fd/11",
        "/var/proc/self/fd/11",
        // Of another process, as the shell that started this one.
        "/proc/1/fd/11",
        &format!("/proc/{own}0/fd/11"),
    ] {
        assert!(!is_of_this_process(Path::new(path)), "{path}");
        let request = request(&[path]);
        assert_sent(dir.path(), &request, path);
        assert_eq!(other.next(path), request);
    }
}

// AC-5

/// Asserts that a claim gives `First`, and that others reach it.
#[track_caller]
fn assert_can_be_had(folder: &Path, when: &str) {
    let claimed = claim(folder, &Request::default(), A_MINUTE);
    let told = told(&claimed);
    let Claim::First(listener) = claimed else {
        panic!("{when}: {told}, not First");
    };
    assert_socket(folder, when);
    let other = Other::listen(listener);
    let request = request(&["/a.log"]);
    assert_sent(folder, &request, when);
    assert_eq!(other.next(when), request, "{when}");
}

#[test]
fn ac5_a_socket_that_nothing_listens_on() {
    let dir = temp_dir();
    let path = dir.path().join(SOCKET);
    drop(UnixListener::bind(&path).expect("bind the socket"));
    assert!(path.exists(), "the test needs the file that is left");
    assert_can_be_had(dir.path(), "a socket that is left");
}

#[test]
fn ac5_a_plain_file_at_the_place_of_the_socket() {
    for text in ["", "some text\n"] {
        let dir = temp_dir();
        fs::write(dir.path().join(SOCKET), text).unwrap();
        assert_can_be_had(dir.path(), &format!("a file with {text:?}"));
    }
}

#[track_caller]
fn assert_no_socket(folder: &Path, when: &str) {
    let found = fs::symlink_metadata(folder.join(SOCKET));
    assert!(found.is_err(), "{when}: the socket is still there");
}

#[test]
fn ac5_after_a_listener_was_dropped() {
    let dir = temp_dir();
    drop(first(dir.path()));
    assert_no_socket(dir.path(), "a listener");
    assert_can_be_had(dir.path(), "a listener was dropped");
}

#[test]
fn ac5_after_a_listening_was_dropped() {
    let dir = temp_dir();
    let other = Other::new(dir.path());
    drop(other.listening);
    assert_no_socket(dir.path(), "without a request");

    let other = Other::new(dir.path());
    assert_sent(dir.path(), &request(&["/a.log"]), "a request");
    other.next("a request");
    drop(other.listening);
    assert_no_socket(dir.path(), "after a request");
    assert_can_be_had(dir.path(), "a listening was dropped");
}

// Stopping, as an app that quits does

#[test]
fn one_that_stopped_takes_no_more_and_still_has_the_folder() {
    let dir = temp_dir();
    let other = Other::new(dir.path());
    assert_sent(dir.path(), &request(&["/a.log"]), "before");
    other.next("before");
    for when in ["stopped", "stopped again"] {
        other.listening.stop();
        let claimed = claim(dir.path(), &request(&["/b.log"]), SHORT);
        assert_eq!(told(&claimed), "Busy", "{when}");
        assert!(other.taken.try_recv().is_err(), "{when}: a call");
    }
    drop(other.listening);
    assert_no_socket(dir.path(), "it was dropped");
    assert_can_be_had(dir.path(), "it was dropped");
}

#[test]
fn a_claim_that_waits_for_one_that_stopped_gets_the_folder() {
    let dir = temp_dir();
    let other = Other::new(dir.path());
    other.listening.stop();
    thread::scope(|scope| {
        let waits = scope.spawn(|| told(&claim(dir.path(), &request(&["/a.log"]), A_MINUTE)));
        thread::sleep(SHORT);
        assert!(!waits.is_finished(), "it did not wait");
        drop(other.listening);
        assert_eq!(waits.join().expect("the claim panicked"), "First");
    });
}

/// Each request that was answered was taken before `stop` was done.
#[test]
fn nothing_is_taken_after_the_stop() {
    for round in 0..50 {
        let dir = temp_dir();
        let taken = Arc::new(Mutex::new(Vec::new()));
        let listening = first(dir.path()).listen({
            let taken = taken.clone();
            move |request: Request| {
                thread::sleep(Duration::from_millis(1));
                taken.lock().unwrap().extend(request.files);
            }
        });
        let files: Vec<PathBuf> = (0..8).map(|n| format!("/{n}.log").into()).collect();
        let (at_the_stop, sent) = thread::scope(|scope| {
            let folder = dir.path();
            let claims: Vec<_> = files
                .iter()
                .map(|file| scope.spawn(move || told(&claim(folder, &request(&[file]), SHORT))))
                .collect();
            // So that some come before it, and some after it.
            thread::sleep(Duration::from_millis(round % 10));
            listening.stop();
            let at_the_stop = taken.lock().unwrap().clone();
            let claims = claims.into_iter().map(|claim| claim.join().unwrap());
            let sent = files.iter().zip(claims).filter(|(_, told)| told == "Sent");
            let sent: Vec<PathBuf> = sent.map(|(file, _)| file.clone()).collect();
            (at_the_stop, sent)
        });
        let mut taken = taken.lock().unwrap().clone();
        assert_eq!(taken, at_the_stop, "round {round}: taken after the stop");
        taken.sort();
        assert_eq!(taken, sent, "round {round}: taken, and answered");
    }
}

// AC-6

#[track_caller]
fn assert_alone(folder: &Path, when: &str) {
    match claim(folder, &request(&["/a.log"]), A_MINUTE) {
        Claim::Alone(text) => assert!(!text.trim().is_empty(), "{when}: no text"),
        other => panic!("{when}: {}, not Alone", told(&other)),
    }
}

#[test]
fn ac6_a_plain_file_where_the_folder_should_be() {
    let dir = temp_dir();
    let file = dir.path().join("file");
    fs::write(&file, "text").unwrap();
    assert_alone(&file, "a file");
    assert_alone(&file.join("below"), "a folder below a file");
    assert_eq!(fs::read_to_string(&file).unwrap(), "text");
}

#[test]
fn ac6_a_folder_that_cannot_be_written_to() {
    let dir = temp_dir();
    let locked = dir.path().join("locked");
    fs::create_dir(&locked).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();
    assert_alone(&locked, "the folder");
    assert_alone(&locked.join("below"), "one that cannot be made in it");
}

#[test]
fn ac6_a_folder_at_the_place_of_the_socket() {
    let dir = temp_dir();
    let place = dir.path().join(SOCKET);
    fs::create_dir(&place).unwrap();
    assert_alone(dir.path(), "an empty folder");
    assert!(place.is_dir(), "the empty folder is gone");
    fs::write(place.join("file"), "text").unwrap();
    assert_alone(dir.path(), "a folder with a file");
    assert!(place.join("file").exists(), "the file is gone");
}

#[test]
fn ac6_a_path_too_long_for_a_socket() {
    let dir = temp_dir();
    let long = dir.path().join("x".repeat(200));
    assert_alone(&long, "a folder that is not there");
    fs::create_dir_all(&long).unwrap();
    assert_alone(&long, "a folder that is there");
}

// AC-7

#[test]
fn ac7_the_line_of_the_criterion() {
    let dir = temp_dir();
    let other = Other::new(dir.path());
    assert_eq!(exchange(dir.path(), LINE.as_bytes()), "{\"ok\":true}\n");
    let expected = request(&["/var/log/app.log", "/var/log/web.log"]);
    assert_eq!(other.next("the line"), expected);
    other.assert_took_no_more(dir.path(), "the line");
}

#[test]
fn ac7_a_claim_sends_that_line() {
    let dir = temp_dir();
    let lines = answers(dir.path(), r#"{"ok":true}"#);
    let sent = |files: &[&str]| {
        assert_sent(dir.path(), &request(files), &format!("{files:?}"));
        let line = lines.recv_timeout(A_MINUTE).expect("a line");
        assert!(line.ends_with('\n'), "no end of the line: {line:?}");
        serde_json::from_str::<Value>(&line).unwrap_or_else(|error| panic!("{error}: {line}"))
    };
    let expected: Value = serde_json::from_str(LINE).unwrap();
    assert_eq!(sent(&["/var/log/app.log", "/var/log/web.log"]), expected);
    assert_eq!(sent(&[]), json!({ "version": 1, "files": [] }));
    let files = ["/two\nlines.log"];
    assert_eq!(sent(&files), json!({ "version": 1, "files": files }));
}

#[test]
fn ac7_a_line_that_is_no_request() {
    let dir = temp_dir();
    let other = Other::new(dir.path());
    let lines: [&[u8]; 14] = [
        b"hello",
        b"",
        br#"{"version":1,"files":["/a.log"]"#,
        b"{\"version\":1,\"files\":[\"/\xff.log\"]}",
        br#"{"version":2,"files":["/a.log"]}"#,
        br#"{"version":0,"files":["/a.log"]}"#,
        br#"{"version":"1","files":["/a.log"]}"#,
        br#"{"version":null,"files":["/a.log"]}"#,
        br#"{"files":["/a.log"]}"#,
        br#"{"version":1,"files":"/a.log"}"#,
        br#"{"version":1,"files":{"0":"/a.log"}}"#,
        br#"{"version":1,"files":["/a.log",1]}"#,
        br#"{"version":1,"files":["/a.log",null]}"#,
        br#"{"version":1,"files":[["/a.log"]]}"#,
    ];
    for line in lines {
        let when = String::from_utf8_lossy(line).into_owned();
        let answer = exchange(dir.path(), line);
        assert!(answer.starts_with(r#"{"ok":false"#), "{when}: {answer:?}");
        assert!(answer.ends_with('\n'), "{when}: {answer:?}");
        let answer: Value = serde_json::from_str(&answer).expect("the answer is JSON");
        let error = answer["error"].as_str().unwrap_or_default();
        assert!(!error.trim().is_empty(), "{when}: no text in {answer}");
    }
    other.assert_took_no_more(dir.path(), "none of them is a request");
}

#[test]
fn ac7_names_that_it_does_not_know() {
    let dir = temp_dir();
    let other = Other::new(dir.path());
    let line = br#"{"wait":true,"version":1,"files":["/a.log"],"more":{"files":[1]}}"#;
    assert_eq!(exchange(dir.path(), line), "{\"ok\":true}\n");
    assert_eq!(other.next("the line"), request(&["/a.log"]));
}

// AC-8

/// A megabyte without a line break, or as much of it as the other takes.
fn send_a_megabyte(folder: &Path) -> UnixStream {
    let mut stream = connect(folder);
    // It may not read on, or close the connection.
    let timeout = Some(Duration::from_secs(1));
    stream.set_write_timeout(timeout).unwrap();
    let piece = [b'x'; 1024];
    for _ in 0..1024 {
        if stream.write_all(&piece).is_err() {
            break;
        }
    }
    stream
}

fn send_half_a_line(folder: &Path) -> UnixStream {
    let mut stream = connect(folder);
    stream
        .write_all(&LINE.as_bytes()[..LINE.len() / 2])
        .unwrap();
    stream
}

/// Asserts that requests of others are taken.
#[track_caller]
fn assert_still_takes(folder: &Path, other: &Other, when: &str) {
    let request = request(&["/a.log"]);
    let claimed = claim(folder, &request, Duration::from_secs(20));
    assert_eq!(told(&claimed), "Sent", "{when}");
    assert_eq!(other.next(when), request, "{when}");
}

#[test]
fn ac8_one_that_sends_nothing() {
    let dir = temp_dir();
    let other = Other::new(dir.path());
    // So many that it would take longer than the patience of the claim to
    // wait for each in turn.
    let silent: Vec<UnixStream> = (0..20).map(|_| connect(dir.path())).collect();
    assert_still_takes(dir.path(), &other, "while they are silent");
    drop(silent);
    assert_still_takes(dir.path(), &other, "after they closed");
}

#[test]
fn ac8_one_that_sends_a_megabyte_without_a_line_break() {
    let dir = temp_dir();
    let other = Other::new(dir.path());
    let stream = send_a_megabyte(dir.path());
    assert_still_takes(dir.path(), &other, "while it is connected");
    drop(stream);
    assert_still_takes(dir.path(), &other, "after it closed");
}

#[test]
fn ac8_one_that_closes_in_the_middle_of_a_line() {
    let dir = temp_dir();
    let other = Other::new(dir.path());
    let stream = send_half_a_line(dir.path());
    assert_still_takes(dir.path(), &other, "while it is connected");
    drop(stream);
    assert_still_takes(dir.path(), &other, "after it closed");
}

#[test]
fn ac8_all_of_them_at_once() {
    let dir = temp_dir();
    let other = Other::new(dir.path());
    let connected = [
        connect(dir.path()),
        send_a_megabyte(dir.path()),
        send_half_a_line(dir.path()),
    ];
    assert_still_takes(dir.path(), &other, "while they are connected");
    drop(connected);
    other.assert_took_no_more(dir.path(), "none of them sent a request");
}

// AC-9

#[test]
fn ac9_one_of_eight_threads_gets_the_folder() {
    const THREADS: usize = 8;
    let dir = temp_dir();
    let of = |n: usize| request(&[format!("/{n}.log")]);
    for round in 0..20 {
        let folder = dir.path().join(round.to_string());
        let (send, taken) = mpsc::channel();
        let start = std::sync::Barrier::new(THREADS);
        // Ends once every thread has claimed, also if one panics.
        let (claiming, all_claimed) = mpsc::channel::<()>();
        let all_claimed = Mutex::new(all_claimed);
        let claims: Vec<String> = thread::scope(|scope| {
            let threads: Vec<_> = std::iter::repeat_n(claiming, THREADS)
                .enumerate()
                .map(|(n, claiming)| {
                    let (folder, start, all_claimed) = (&folder, &start, &all_claimed);
                    let send = send.clone();
                    scope.spawn(move || {
                        start.wait();
                        let claimed = claim(folder, &of(n), A_MINUTE);
                        let told = told(&claimed);
                        if let Claim::First(listener) = claimed {
                            if round % 2 == 1 {
                                // The others come before it listens.
                                thread::sleep(Duration::from_millis(50));
                            }
                            let _listening = listener.listen(move |request| {
                                let _ = send.send(request);
                            });
                            drop(claiming);
                            let _ = all_claimed.lock().unwrap().recv();
                        }
                        told
                    })
                })
                .collect();
            let joined = threads.into_iter().map(|thread| thread.join());
            joined.map(|told| told.expect("a claim panicked")).collect()
        });
        let firsts = claims.iter().filter(|told| *told == "First").count();
        assert_eq!(firsts, 1, "round {round}: {claims:?}");
        let sent = claims.iter().filter(|told| *told == "Sent").count();
        assert_eq!(sent, THREADS - 1, "round {round}: {claims:?}");

        let mut requests: Vec<Request> = (1..THREADS)
            .map(|_| taken.recv_timeout(A_MINUTE).expect("a call"))
            .collect();
        requests.sort_by(|a, b| a.files.cmp(&b.files));
        let expected: Vec<Request> = (0..THREADS)
            .filter(|&n| claims[n] == "Sent")
            .map(of)
            .collect();
        assert_eq!(requests, expected, "round {round}");
        assert!(taken.try_recv().is_err(), "round {round}: one more call");
    }
}
