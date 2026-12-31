//! Following a path: a file that grows, is cut, rewritten or replaced.
//!
//! One thread works: it indexes the file, then waits until it is time to
//! look again, and indexes what is new.
//!
//! A look compares the file at the path with the followed one, which is held
//! open. If it is another one, that one is loaded: indexed from its start,
//! as a log of its own with the next generation. If there is none, or one
//! that cannot be followed, the status tells so, and the followed file stays.
//! It is loaded again if it is shorter than at the last look, or if its first
//! 1,024 bytes, or the last 1,024 of what is indexed, are not what they were
//! when they were indexed. A rewrite that keeps both and does not make the
//! file shorter is not noticed, unless it comes while lines are indexed: the
//! last 1,024 bytes of each chunk are compared once the next one was read. A
//! load that runs is given up when another begins.
//!
//! A program that saves the file may empty it and write the same again. A look
//! that comes only after that loads nothing, but tells of it if something
//! could not be read meanwhile.
//!
//! The system tells of writes through a watcher, which only leaves a note
//! for that thread, so that many events in a row cost one look. The folder of
//! the path is watched for files that come and go, and the followed file
//! through its open handle, because it may be at no path. A second thread
//! keeps both watched: the system ends a watch when what it is of is renamed
//! or deleted.

use std::fmt;
use std::fs::{self, File, Metadata};
use std::io::{self, ErrorKind};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use notify::event::ModifyKind;
use notify::{Event, EventKind, RecursiveMode, Watcher};

use super::index::Assembler;
use super::indexing::{IndexError, Progress, Reader, lock};
use super::sys::{self, Stamp};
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
    /// Whether the system is asked to tell when the file is written to, or
    /// another one comes to the path. It
    /// may refuse, or never tell, and neither is reported: without `poll`,
    /// only `Following::check` notices anything then.
    pub events: bool,
    /// How often the file and the path are looked at anyway. `None`: never.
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

/// Whether the followed file is at the path, or why not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// The followed file is at the path.
    Followed,
    /// Nothing is at the path.
    Missing,
    /// What is at the path is no regular file.
    NotAFile,
    /// The file at the path starts with a UTF-16 byte order mark.
    Utf16,
    /// The file at the path cannot be opened or read.
    Unreadable(io::ErrorKind),
}

impl From<OpenError> for Status {
    fn from(error: OpenError) -> Self {
        match error {
            OpenError::NotAFile => Self::NotAFile,
            OpenError::Utf16 => Self::Utf16,
            OpenError::NoLength => Self::Unreadable(ErrorKind::Unsupported),
            OpenError::Io(error) => match error.kind() {
                ErrorKind::NotFound | ErrorKind::NotADirectory => Self::Missing,
                kind => Self::Unreadable(kind),
            },
        }
    }
}

/// The reading of a file from its start. Stopped once another one begins.
struct Load {
    reader: Arc<Reader>,
    /// Where the first line starts, after a byte order mark.
    start: u64,
    /// Whether the file ended before its length when it was read: it was cut.
    /// Nothing more is indexed then, and the next look loads it again, unless
    /// it still has no more than that.
    cut: AtomicBool,
    /// Whether the file was cut and written on while it was indexed, so that
    /// the next look loads it again.
    torn: AtomicBool,
}

impl Load {
    fn new((shared, start): (Arc<Shared>, u64)) -> Arc<Self> {
        Arc::new(Self {
            reader: Reader::new(shared),
            start,
            cut: AtomicBool::new(false),
            torn: AtomicBool::new(false),
        })
    }

    fn shared(&self) -> &Arc<Shared> {
        self.reader.shared()
    }

    fn is_cut(&self) -> bool {
        self.cut.load(Ordering::Acquire)
    }
}

/// What the thread that indexes, the one that watches, the watcher and
/// `Following` share.
struct Follower {
    path: PathBuf,
    chunk_size: NonZeroUsize,
    events: bool,
    poll: Option<Duration>,
    /// Held during a look, so that there is one at a time, and only they
    /// change the load. The UTF-16 file refused last, so that it is not read
    /// again until it changes.
    looking: Mutex<Option<Stamp>>,
    /// Never held while the disk is read or the callback runs.
    state: Mutex<State>,
    /// Told when an event came, a look found something or the work is
    /// stopped.
    changed: Condvar,
    /// Told when another file is to be watched, a watch ended or the work is
    /// stopped.
    rewatch: Condvar,
}

struct State {
    load: Arc<Load>,
    status: Status,
    /// Whether a load began or the status changed, and nobody was called
    /// since then.
    news: bool,
    /// When the thread looked at the file last.
    looked_at: Instant,
    /// Whether an event came since then.
    event: bool,
    /// Whether the system may have ended a watch: it does when what is
    /// watched is renamed or deleted.
    watch_ended: bool,
    /// Whether the `Following` is dropped, after which nobody is called.
    dropped: bool,
    /// Set once, when the thread has ended.
    ended: bool,
    error: Option<ErrorKind>,
}

impl State {
    fn is_over(&self) -> bool {
        self.dropped || self.ended
    }
}

impl Follower {
    fn load(&self) -> Arc<Load> {
        Arc::clone(&lock(&self.state).load)
    }

    /// Indexes one load after another, until a drop or a failed read.
    fn run(&self, on_change: impl Fn()) {
        loop {
            let load = self.load();
            let Err(error) = self.follow(&load, &on_change) else {
                continue;
            };
            let mut state = lock(&self.state);
            if !state.dropped && !Arc::ptr_eq(&state.load, &load) {
                // Given up meanwhile: how it ended does not matter.
                continue;
            }
            state.ended = true;
            state.error = match error {
                IndexError::Io(error) => Some(error.kind()),
                IndexError::Cancelled => None,
            };
            state.news = state.error.is_some();
            break;
        }
        self.rewatch.notify_all();
        if lock(&self.state).news {
            self.tell(&on_change);
        }
    }

    fn tell(&self, on_change: &impl Fn()) {
        let dropped = {
            let mut state = lock(&self.state);
            // Before the call: what changes during it causes another.
            state.news = false;
            state.dropped
        };
        if !dropped {
            on_change();
        }
    }

    /// Indexes the file of `load` and what is appended to it, until another
    /// load has begun.
    fn follow(&self, load: &Arc<Load>, on_change: &impl Fn()) -> Result<(), IndexError> {
        let mut assembler = Assembler::new(load.start);
        let mut indexed = load.start;
        loop {
            let len = load.shared().len();
            if indexed < len {
                indexed = load.reader.index(&mut assembler, indexed..len, |_| {
                    self.tell(on_change);
                    self.look_if_due()
                })?;
                let (cut, torn) = (indexed < len, assembler.is_torn());
                load.cut.fetch_or(cut, Ordering::AcqRel);
                load.torn.fetch_or(torn, Ordering::AcqRel);
                if self.events && (cut || torn) {
                    // The events of the cut may all have come before.
                    self.note_event(false);
                }
            }
            if !self.wait(load, indexed, on_change)? {
                return Ok(());
            }
        }
    }

    /// Waits until the file is longer than `indexed`, and looks at it when
    /// that is due. Returns whether it is: if not, another load has begun.
    fn wait(
        &self,
        load: &Arc<Load>,
        indexed: u64,
        on_change: &impl Fn(),
    ) -> Result<bool, IndexError> {
        loop {
            self.look_if_due()?;
            let state = lock(&self.state);
            if state.dropped {
                return Err(IndexError::Cancelled);
            }
            if state.news {
                drop(state);
                self.tell(on_change);
                continue;
            }
            if !Arc::ptr_eq(&state.load, load) {
                return Ok(false);
            }
            if !load.is_cut() && load.shared().len() > indexed {
                return Ok(true);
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

    /// Looks at the path and at the followed file, and begins another load
    /// if one is due. Returns the length of the file that is followed then.
    fn look(&self) -> io::Result<u64> {
        let mut refused = lock(&self.looking);
        let load = self.load();
        let shared = load.shared();
        let followed = shared.file.metadata()?;
        let len = followed.len();
        if lock(&self.state).ended {
            // Nobody would index or tell of a change.
            return Ok(len);
        }
        let generation = shared.generation + 1;
        let (status, other) = self.look_at_path(&followed, generation, &mut refused);
        if let Some(other) = other {
            return Ok(self.begin(other, status));
        }
        // Some files, as those in `/sys` of Linux, never have as many bytes as
        // their length tells: another load would end the same way.
        let cut = load.is_cut();
        let goes_on = cut && shared.has_more()?;
        let torn = load.torn.load(Ordering::Acquire);
        if goes_on || torn || len < shared.len() || shared.is_rewritten()? {
            let file = Arc::clone(&shared.file);
            let again = Shared::load(file, self.chunk_size, generation)?;
            return Ok(self.begin(Load::new(again), status));
        }
        let mended = shared.mend();
        // Told once: nothing more comes, so that is all of the file.
        let ended = cut && !shared.ends_early.swap(true, Ordering::AcqRel);
        let mut state = lock(&self.state);
        let news = state.status != status || mended || ended;
        state.status = status;
        state.news |= news;
        if shared.grow(len) || news {
            self.changed.notify_all();
        }
        Ok(shared.len())
    }

    /// What is at the path, and a load of it if it is another file that can
    /// be followed.
    fn look_at_path(
        &self,
        followed: &Metadata,
        generation: u64,
        refused: &mut Option<Stamp>,
    ) -> (Status, Option<Arc<Load>>) {
        let found = match fs::metadata(&self.path) {
            Ok(found) => found,
            Err(error) => return (OpenError::Io(error).into(), None),
        };
        if sys::is_same_file(&found, followed) {
            return (Status::Followed, None);
        }
        // Of before it is read: what changes later counts as a change.
        let stamp = Stamp::new(&found);
        if *refused == Some(stamp) {
            return (Status::Utf16, None);
        }
        match self.open_other(followed, generation) {
            Ok(load) => (Status::Followed, load),
            Err(error) => {
                if matches!(error, OpenError::Utf16) {
                    *refused = Some(stamp);
                }
                (error.into(), None)
            }
        }
    }

    /// Opens the file at the path. `None` if it is the followed one after
    /// all.
    fn open_other(
        &self,
        followed: &Metadata,
        generation: u64,
    ) -> Result<Option<Arc<Load>>, OpenError> {
        let file = super::open_file(&self.path)?;
        if sys::is_same_file(&file.metadata()?, followed) {
            return Ok(None);
        }
        super::check_text(&file)?;
        let loaded = Shared::load(Arc::new(file), self.chunk_size, generation)?;
        Ok(Some(Load::new(loaded)))
    }

    /// Gives up the load that runs for `load`. Returns the length of its
    /// file.
    fn begin(&self, load: Arc<Load>, status: Status) -> u64 {
        let len = load.shared().len();
        let old = {
            let mut state = lock(&self.state);
            if state.is_over() {
                return len;
            }
            state.status = status;
            state.news = true;
            let old = std::mem::replace(&mut state.load, load);
            old.reader.stop();
            old
        };
        self.changed.notify_all();
        self.rewatch.notify_all();
        // Without the lock: this may free a lot.
        drop(old);
        len
    }

    /// Asks the system to tell of writes to the followed file and of changes
    /// in the folder of the path, and asks anew when another file is followed
    /// or a watch ended. Each time, has the file looked at once more, for
    /// what happened before. If that fails, only the polls are left.
    fn watch(self: &Arc<Self>) {
        let follower = Arc::clone(self);
        let watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
            let ends_watch = event.is_ok_and(|event| {
                matches!(
                    event.kind,
                    EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_))
                )
            });
            follower.note_event(ends_watch);
        });
        let Ok(mut watcher) = watcher else {
            return;
        };
        // The file is held while it is watched, so that its path is not that
        // of another one.
        let mut watched: Option<Arc<File>> = None;
        loop {
            let file = Arc::clone(&self.load().shared().file);
            if let Some(old) = watched.filter(|old| !Arc::ptr_eq(old, &file)) {
                let _ = watcher.unwatch(&sys::path_of_open(&old));
            }
            // Nothing happens for what is still watched. The file is not
            // watched by its name, which it may lose.
            if let Some(folder) = self.path.parent() {
                let _ = watcher.watch(folder, RecursiveMode::NonRecursive);
            }
            let _ = watcher.watch(&sys::path_of_open(&file), RecursiveMode::NonRecursive);
            self.note_event(false);

            let mut state = lock(&self.state);
            while !state.is_over()
                && !state.watch_ended
                && Arc::ptr_eq(&state.load.shared().file, &file)
            {
                state = self
                    .rewatch
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            if state.is_over() {
                return;
            }
            state.watch_ended = false;
            watched = Some(file);
        }
    }

    fn note_event(&self, ends_watch: bool) {
        {
            let mut state = lock(&self.state);
            state.event = true;
            state.watch_ended |= ends_watch;
        }
        self.changed.notify_all();
        if ends_watch {
            self.rewatch.notify_all();
        }
    }
}

/// Starts following on a thread of its own. Another one watches the file,
/// because starting that may take a while.
pub(super) fn start(
    shared: Arc<Shared>,
    start: u64,
    path: &Path,
    options: &FollowOptions,
    on_change: impl Fn() + Send + Sync + 'static,
) -> Result<Following, OpenError> {
    let follower = Arc::new(Follower {
        // So that it stays the same path when the current folder changes.
        path: std::path::absolute(path)?,
        chunk_size: options.chunk_size,
        events: options.events,
        poll: options.poll.map(|poll| poll.max(LEAST_POLL)),
        looking: Mutex::default(),
        state: Mutex::new(State {
            load: Load::new((shared, start)),
            status: Status::Followed,
            news: false,
            looked_at: Instant::now(),
            event: false,
            watch_ended: false,
            dropped: false,
            ended: false,
            error: None,
        }),
        changed: Condvar::new(),
        rewatch: Condvar::new(),
    });
    // Dropped if a thread does not start, which ends the other one.
    let following = Following {
        follower: Arc::clone(&follower),
    };
    let worker = Arc::clone(&follower);
    thread::Builder::new()
        .name("skylog-follow".to_owned())
        .spawn(move || worker.run(on_change))?;
    if options.events {
        thread::Builder::new()
            .name("skylog-watch".to_owned())
            .spawn(move || follower.watch())?;
    }
    Ok(following)
}

/// A log that is followed. Dropping it ends the work.
pub struct Following {
    follower: Arc<Follower>,
}

impl Following {
    /// The lines found so far in the load that began last.
    pub fn snapshot(&self) -> FileLog {
        FileLog::snapshot(self.follower.load().shared())
    }

    /// Bytes indexed, and the length of the file when it was looked at last, or
    /// how many bytes it has if they are fewer than that. Starts anew with
    /// each load.
    pub fn progress(&self) -> Progress {
        let load = self.follower.load();
        let shared = load.shared();
        // With the lock: the length is never less than what is indexed.
        let index = shared.read_index();
        Progress {
            indexed: index.end,
            total: shared.len_for(&index),
        }
    }

    /// Looks at the path and the file now, on this thread, and begins
    /// another load if one is due. Returns the length of the file that is
    /// followed then. What is new is indexed in the background.
    pub fn check(&self) -> io::Result<u64> {
        self.follower.look()
    }

    /// Whether the followed file is at the path, or why not.
    pub fn status(&self) -> Status {
        lock(&self.follower.state).status
    }

    /// Why following has ended, if a read failed. The lines found before
    /// can still be read. A file that got shorter is no failed read.
    pub fn error(&self) -> Option<ErrorKind> {
        lock(&self.follower.state).error
    }
}

impl Drop for Following {
    fn drop(&mut self) {
        {
            let mut state = lock(&self.follower.state);
            state.dropped = true;
            state.load.reader.stop();
        }
        self.follower.changed.notify_all();
        self.follower.rewatch.notify_all();
    }
}

impl fmt::Debug for Following {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Following")
            .field("progress", &self.progress())
            .field("status", &self.status())
            .field("error", &self.error())
            .finish_non_exhaustive()
    }
}
