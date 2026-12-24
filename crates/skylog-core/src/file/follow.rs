//! Following a file that grows.
//!
//! One thread works: it indexes the file, then waits until it is time to
//! look at the length again, and indexes what is new. The system tells of
//! writes through a watcher, which only leaves a note for that thread, so
//! that many events in a row cost one look.

use std::fmt;
use std::io;
use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use super::index::Assembler;
use super::indexing::{IndexError, Progress, Reader, lock};
use super::{FileLog, OpenError, Shared};

/// The least time from one look at the file to the next that an event
/// causes.
const EVENT_PAUSE: Duration = Duration::from_millis(5);
/// The least time between two polls, whatever the options say.
const LEAST_POLL: Duration = Duration::from_millis(1);

/// How a file is followed.
#[derive(Clone, Debug)]
pub struct FollowOptions {
    /// Bytes read at a time, for indexing and for looking up lines.
    pub chunk_size: NonZeroUsize,
    /// Whether the system is asked to tell when the file is written to. It
    /// may refuse, or never tell, and neither is reported: without `poll`,
    /// only `Following::check` notices anything then.
    pub events: bool,
    /// How often the length of the file is read anyway. `None`: never.
    pub poll: Option<Duration>,
}

impl Default for FollowOptions {
    fn default() -> Self {
        Self {
            chunk_size: FileLog::default_chunk_size(),
            events: true,
            poll: Some(Duration::from_secs(1)),
        }
    }
}

/// What the thread that indexes, the watcher and `Following` share.
struct Follower {
    reader: Arc<Reader>,
    poll: Option<Duration>,
    state: Mutex<State>,
    /// Told when an event came, the file got longer or the work is stopped.
    changed: Condvar,
    /// Whether the `Following` is dropped, after which nobody is called.
    /// Not the same as a stopped `reader`, which stops itself when a read
    /// fails.
    dropped: AtomicBool,
}

struct State {
    /// When the thread looked at the file last.
    looked_at: Instant,
    /// Whether an event came since then.
    event: bool,
    /// Set once, when the thread has ended.
    ended: bool,
    error: Option<io::ErrorKind>,
    watcher: Option<RecommendedWatcher>,
}

impl Follower {
    fn shared(&self) -> &Arc<Shared> {
        self.reader.shared()
    }

    /// Indexes the file and what is appended to it, until a stop or a failed
    /// read.
    fn run(&self, start: u64, on_change: impl Fn()) {
        let on_change = || {
            if !self.dropped.load(Ordering::Relaxed) {
                on_change();
            }
        };
        let error = match self.follow(start, &on_change) {
            IndexError::Io(error) => Some(error.kind()),
            IndexError::Cancelled => None,
        };
        let watcher = {
            let mut state = lock(&self.state);
            state.ended = true;
            state.error = error;
            state.watcher.take()
        };
        drop(watcher);
        if error.is_some() {
            on_change();
        }
    }

    /// Returns why it ended.
    fn follow(&self, start: u64, on_change: &impl Fn()) -> IndexError {
        let mut assembler = Assembler::new(start);
        let mut indexed = start;
        loop {
            let len = self.shared().len();
            if indexed < len {
                let end = self.reader.index(&mut assembler, indexed..len, |_| {
                    on_change();
                    self.look_if_due()
                });
                match end {
                    Ok(end) if end == len => indexed = len,
                    // The file was cut shorter meanwhile.
                    Ok(_) => return IndexError::Io(io::ErrorKind::UnexpectedEof.into()),
                    Err(error) => return error,
                }
            }
            if let Err(error) = self.wait(indexed) {
                return error;
            }
        }
    }

    /// Waits until the file is longer than `indexed`, and looks at it when
    /// that is due.
    fn wait(&self, indexed: u64) -> Result<(), IndexError> {
        loop {
            self.look_if_due()?;
            let state = lock(&self.state);
            if self.reader.is_stopped() {
                return Err(IndexError::Cancelled);
            }
            if self.shared().len() > indexed {
                return Ok(());
            }
            match self.until_look(&state) {
                Some(time) => drop(self.changed.wait_timeout(state, time)),
                None => drop(self.changed.wait(state)),
            }
        }
    }

    /// How long until the thread is to look at the file. `None`: not before
    /// something happens.
    fn until_look(&self, state: &State) -> Option<Duration> {
        let pause = state.event.then_some(EVENT_PAUSE);
        let every = pause.into_iter().chain(self.poll).min()?;
        Some(every.saturating_sub(state.looked_at.elapsed()))
    }

    fn look_if_due(&self) -> Result<(), IndexError> {
        {
            let mut state = lock(&self.state);
            if self.until_look(&state) != Some(Duration::ZERO) {
                return Ok(());
            }
            // Before the look: an event that comes during it causes another.
            state.event = false;
            state.looked_at = Instant::now();
        }
        self.look().map(|_| ()).map_err(IndexError::Io)
    }

    /// Reads the length of the file.
    fn look(&self) -> io::Result<u64> {
        let len = self.shared().file.metadata()?.len();
        let state = lock(&self.state);
        // Once the thread has ended, nobody would tell of the change.
        if !state.ended && self.shared().grow(len) {
            self.changed.notify_all();
        }
        Ok(len)
    }

    /// Asks the system to tell of writes, and then has the file looked at
    /// once more, for what was written before. If that fails, only the polls
    /// are left.
    fn watch(self: &Arc<Self>, path: &Path) {
        // Weak, because the watcher ends up in the state.
        let follower = Arc::downgrade(self);
        let watcher = notify::recommended_watcher(move |_| {
            if let Some(follower) = follower.upgrade() {
                follower.note_event();
            }
        });
        let Ok(mut watcher) = watcher else {
            return;
        };
        if watcher.watch(path, RecursiveMode::NonRecursive).is_err() {
            return;
        }
        {
            let mut state = lock(&self.state);
            if state.ended {
                return;
            }
            state.watcher = Some(watcher);
        }
        self.note_event();
    }

    fn note_event(&self) {
        lock(&self.state).event = true;
        self.changed.notify_all();
    }
}

/// Starts following on a thread of its own. Another one starts the watcher,
/// which may take a while.
pub(super) fn start(
    shared: Arc<Shared>,
    start: u64,
    path: &Path,
    options: &FollowOptions,
    on_change: impl Fn() + Send + Sync + 'static,
) -> Result<Following, OpenError> {
    let follower = Arc::new(Follower {
        reader: Reader::new(shared),
        poll: options.poll.map(|poll| poll.max(LEAST_POLL)),
        state: Mutex::new(State {
            looked_at: Instant::now(),
            event: false,
            ended: false,
            error: None,
            watcher: None,
        }),
        changed: Condvar::new(),
        dropped: AtomicBool::new(false),
    });
    // Dropped if a thread does not start, which ends the other one.
    let following = Following {
        follower: Arc::clone(&follower),
    };
    let worker = Arc::clone(&follower);
    thread::Builder::new()
        .name("skylog-follow".to_owned())
        .spawn(move || worker.run(start, on_change))?;
    if options.events {
        let path = path.to_owned();
        thread::Builder::new()
            .name("skylog-watch".to_owned())
            .spawn(move || follower.watch(&path))?;
    }
    Ok(following)
}

/// A log that is followed. Dropping it ends the work.
pub struct Following {
    follower: Arc<Follower>,
}

impl Following {
    /// The lines found so far.
    pub fn snapshot(&self) -> FileLog {
        FileLog::snapshot(self.follower.shared())
    }

    /// Bytes indexed, and the length of the file when it was looked at last.
    pub fn progress(&self) -> Progress {
        let shared = self.follower.shared();
        // In this order: the length is never less than what is indexed.
        let indexed = shared.read_index().end;
        Progress {
            indexed,
            total: shared.len(),
        }
    }

    /// Looks at the file now, on this thread, and returns its length. What
    /// is new is indexed in the background.
    pub fn check(&self) -> io::Result<u64> {
        self.follower.look()
    }

    /// Why following has ended, if a read failed. The lines found before
    /// can still be read.
    pub fn error(&self) -> Option<io::ErrorKind> {
        lock(&self.follower.state).error
    }
}

impl Drop for Following {
    fn drop(&mut self) {
        self.follower.dropped.store(true, Ordering::Relaxed);
        {
            // With the lock, so that the thread does not miss it right
            // before it waits.
            let _state = lock(&self.follower.state);
            self.follower.reader.stop();
        }
        self.follower.changed.notify_all();
    }
}

impl fmt::Debug for Following {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Following")
            .field("progress", &self.progress())
            .field("error", &self.error())
            .finish_non_exhaustive()
    }
}
