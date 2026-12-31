//! One skylog for a folder. The first one that claims the folder has it, and
//! listens at a socket in it. Any other hands its files to that one.
//!
//! What tells who has the folder is a lock on the folder itself: nothing is
//! kept for it, and it ends with the process, however that ends.

use std::{
    fs::{self, File, Permissions, TryLockError},
    io::{self, ErrorKind, Read as _, Write as _},
    os::unix::{
        fs::PermissionsExt as _,
        net::{SocketAddr, UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    process,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

use crate::json::{self, Object};

/// The name of the socket in the folder.
pub const SOCKET: &str = "skylog.sock";

const VERSION: u64 = 1;
/// The most bytes of a line that are kept.
const MOST_BYTES: usize = 1 << 20;
/// How long one that connects may take to send its line, or to take the
/// answer.
const CLIENT_PATIENCE: Duration = Duration::from_secs(5);
/// Between two looks at who has the folder, and after a connection that could
/// not be taken.
const PAUSE: Duration = Duration::from_millis(5);

/// What another skylog is asked to open.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Request {
    pub files: Vec<PathBuf>,
}

/// What came of a claim.
pub enum Claim {
    /// No other has the folder: this one has it now.
    First(Listener),
    /// Another has it, and took the request.
    Sent,
    /// Another has it, and did not take the request, or cannot be sent it.
    Busy,
    /// The folder cannot be had. With a text for a person.
    Alone(String),
}

/// The request as a line.
#[derive(Serialize)]
struct Line<'a> {
    version: u64,
    files: Vec<&'a str>,
}

/// What a line has next to its version.
#[derive(Deserialize)]
struct Files {
    files: Vec<PathBuf>,
}

#[derive(Deserialize, Serialize)]
struct Answer {
    ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

/// Claims the folder, which is made if it is missing. If another has it,
/// hands it the request, and waits at most `patience` for its answer.
pub fn claim(folder: &Path, request: &Request, patience: Duration) -> Claim {
    let deadline = Deadline::new(patience);
    let socket = folder.join(SOCKET);
    let alone =
        |path: &Path, error: io::Error| Claim::Alone(format!("{}: {error}", path.display()));
    if let Err(error) = SocketAddr::from_pathname(&socket) {
        return alone(&socket, error);
    }
    if let Err(error) = fs::create_dir_all(folder) {
        return alone(folder, error);
    }
    let lock = match File::open(folder) {
        Ok(lock) => lock,
        Err(error) => return alone(folder, error),
    };
    let line = line_of(request);
    loop {
        let is_free = match lock.try_lock() {
            Ok(()) => true,
            Err(TryLockError::WouldBlock) => false,
            Err(TryLockError::Error(error)) => return alone(folder, error),
        };
        match UnixStream::connect(&socket) {
            Ok(stream) => {
                // Whoever listens there has the folder, also without the lock.
                if is_free && let Err(error) = lock.unlock() {
                    return alone(folder, error);
                }
                let Some(line) = &line else {
                    return Claim::Busy;
                };
                match hand_over(stream, line, &deadline) {
                    Ok(true) => return Claim::Sent,
                    Ok(false) => return Claim::Busy,
                    // It ended, or the time is up.
                    Err(_) => {}
                }
            }
            Err(_) if is_free => {
                return match bind(&socket) {
                    Ok(listener) => Claim::First(Listener {
                        had: Had {
                            socket,
                            _lock: lock,
                        },
                        listener,
                    }),
                    Err(error) => alone(&socket, error),
                };
            }
            // It is just starting, or just ending.
            Err(_) => {}
        }
        match deadline.left() {
            Ok(left) => thread::sleep(left.min(PAUSE)),
            Err(_) => return Claim::Busy,
        }
    }
}

/// Whether the path tells of a file that this process has open, as that of
/// `skylog <(command)` does. In another process it is another file, or none.
pub fn is_of_this_process(path: &Path) -> bool {
    // Linux has all that is of a process in `/proc`, and zsh names it there.
    // Under its number the file is gone once this process has ended.
    let by_number = format!("/proc/{}", process::id());
    [
        "/dev/fd",
        "/dev/stdin",
        "/dev/stdout",
        "/dev/stderr",
        "/proc/self",
        "/proc/thread-self",
        &by_number,
    ]
    .iter()
    .any(|own| path.starts_with(own))
}

/// `None` if a path is not text, or means nothing to another process.
fn line_of(request: &Request) -> Option<Vec<u8>> {
    if request.files.iter().any(|file| is_of_this_process(file)) {
        return None;
    }
    let files = request.files.iter().map(|file| file.to_str());
    let line = Line {
        version: VERSION,
        files: files.collect::<Option<_>>()?,
    };
    let mut line = serde_json::to_vec(&line).ok()?;
    line.push(b'\n');
    Some(line)
}

/// Binds the socket in place of what an earlier skylog left there.
fn bind(socket: &Path) -> io::Result<UnixListener> {
    match fs::symlink_metadata(socket) {
        // On some systems a folder could be removed as a file is.
        Ok(there) if there.is_dir() => return Err(ErrorKind::IsADirectory.into()),
        Ok(_) => fs::remove_file(socket)?,
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let listener = UnixListener::bind(socket)?;
    if let Err(error) = fs::set_permissions(socket, Permissions::from_mode(0o600)) {
        let _ = fs::remove_file(socket);
        return Err(error);
    }
    Ok(listener)
}

/// Sends the line, and tells whether the answer is that it was taken. An error
/// if there is no answer.
fn hand_over(mut stream: UnixStream, line: &[u8], deadline: &Deadline) -> io::Result<bool> {
    let mut rest = line;
    while !rest.is_empty() {
        stream.set_write_timeout(Some(deadline.left()?))?;
        match stream.write(rest) {
            Ok(0) => return Err(ErrorKind::WriteZero.into()),
            Ok(written) => rest = &rest[written..],
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    let answer = read_line(&mut stream, deadline)?;
    Ok(serde_json::from_slice(&answer).is_ok_and(|Object(answer): Object<Answer>| answer.ok))
}

/// The next line, without its end. Bytes after it are lost. The error is
/// `InvalidData` if the line is too long.
fn read_line(stream: &mut UnixStream, deadline: &Deadline) -> io::Result<Vec<u8>> {
    let mut line = Vec::new();
    let mut piece = [0; 8 * 1024];
    loop {
        stream.set_read_timeout(Some(deadline.left()?))?;
        let read = match stream.read(&mut piece) {
            Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
            Ok(read) => &piece[..read],
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        let end = memchr::memchr(b'\n', read);
        let read = &read[..end.unwrap_or(read.len())];
        if line.len() + read.len() > MOST_BYTES {
            return Err(ErrorKind::InvalidData.into());
        }
        line.extend_from_slice(read);
        if end.is_some() {
            return Ok(line);
        }
    }
}

struct Deadline {
    start: Instant,
    patience: Duration,
}

impl Deadline {
    fn new(patience: Duration) -> Self {
        Self {
            start: Instant::now(),
            patience,
        }
    }

    /// Never zero, which a socket does not take. An error once the time is up.
    fn left(&self) -> io::Result<Duration> {
        let left = self.patience.checked_sub(self.start.elapsed());
        left.filter(|left| !left.is_zero())
            .ok_or_else(|| ErrorKind::TimedOut.into())
    }
}

/// The folder, until it is dropped.
struct Had {
    socket: PathBuf,
    /// Given up only after the socket is gone.
    _lock: File,
}

impl Drop for Had {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.socket);
    }
}

/// Has the folder. Others that claim it wait until it listens.
pub struct Listener {
    had: Had,
    listener: UnixListener,
}

/// Has the folder and listens, until it is dropped.
pub struct Listening {
    stopped: Arc<AtomicBool>,
    /// Locked while a request is taken.
    taking: Arc<Mutex<()>>,
    had: Had,
}

/// A request that waits for its turn, and who waits for the answer.
type Waiting = (Request, UnixStream);

impl Listener {
    /// Calls `take` for each request that comes, one at a time, on a thread of
    /// its own, until what it gives is dropped.
    pub fn listen(self, mut take: impl FnMut(Request) + Send + 'static) -> Listening {
        let Self { had, listener } = self;
        let stopped = Arc::new(AtomicBool::new(false));
        let taking = Arc::new(Mutex::new(()));
        let (send, waiting) = mpsc::channel::<Waiting>();
        thread::spawn({
            let stopped = stopped.clone();
            move || accept(&listener, &stopped, &send)
        });
        thread::spawn({
            let (stopped, taking) = (stopped.clone(), taking.clone());
            move || {
                for (request, mut stream) in waiting {
                    if is_gone(&mut stream) {
                        continue;
                    }
                    let taken = taking.lock();
                    if stopped.load(Ordering::SeqCst) {
                        return;
                    }
                    take(request);
                    drop(taken);
                    answer(&mut stream, None);
                }
            }
        });
        Listening {
            stopped,
            taking,
            had,
        }
    }
}

impl Listening {
    /// Takes no more requests, and keeps the folder until it is dropped:
    /// others that claim it get no answer, and wait. No call runs any more
    /// once this is done, so not to be called where one waits for the caller.
    pub fn stop(&self) {
        self.refuse();
        drop(self.taking.lock().unwrap_or_else(PoisonError::into_inner));
    }

    fn refuse(&self) {
        if !self.stopped.swap(true, Ordering::SeqCst) {
            // Wakes the thread that accepts, so that it sees this.
            let _ = UnixStream::connect(&self.had.socket);
        }
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        self.refuse();
    }
}

/// Reads each connection on a thread of its own, so that none waits for
/// another that is slow.
fn accept(listener: &UnixListener, stopped: &AtomicBool, send: &Sender<Waiting>) {
    for stream in listener.incoming() {
        if stopped.load(Ordering::SeqCst) {
            return;
        }
        let read = stream.and_then(|stream| {
            let send = send.clone();
            thread::Builder::new().spawn(move || read_request(stream, &send))
        });
        if read.is_err() {
            // Too many files or threads. Some end soon.
            thread::sleep(PAUSE);
        }
    }
}

fn read_request(mut stream: UnixStream, send: &Sender<Waiting>) {
    let request = match read_line(&mut stream, &Deadline::new(CLIENT_PATIENCE)) {
        Ok(line) => parse(&line),
        Err(error) if error.kind() == ErrorKind::InvalidData => Err("the line is too long".into()),
        // Silent, or gone.
        Err(_) => return,
    };
    match request {
        // Fails only once nobody listens any more.
        Ok(request) => drop(send.send((request, stream))),
        Err(error) => answer(&mut stream, Some(error)),
    }
}

/// The error is a text for a person.
fn parse(line: &[u8]) -> Result<Request, String> {
    let line = str::from_utf8(line).map_err(|error| error.to_string())?;
    let Files { files } = json::read(line, VERSION)?;
    Ok(Request { files })
}

/// Whether the other closed the connection. It gave up then, and does without
/// an answer: a skylog opens the files itself.
fn is_gone(stream: &mut UnixStream) -> bool {
    if stream.set_nonblocking(true).is_err() {
        return true;
    }
    let read = stream.read(&mut [0]);
    let _ = stream.set_nonblocking(false);
    match read {
        Ok(read) => read == 0,
        Err(error) => error.kind() != ErrorKind::WouldBlock,
    }
}

fn answer(stream: &mut UnixStream, error: Option<String>) {
    let answer = Answer {
        ok: error.is_none(),
        error,
    };
    if let Ok(mut line) = serde_json::to_vec(&answer) {
        line.push(b'\n');
        let _ = stream.set_write_timeout(Some(CLIENT_PATIENCE));
        // If it is gone, nobody asks.
        let _ = stream.write_all(&line);
    }
}
