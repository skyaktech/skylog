//! A file that the app keeps something in, written anew after each change.

use std::{
    fs::{self, File, OpenOptions, Permissions},
    io::{self, Write as _},
    os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _},
    path::{Path, PathBuf},
    process,
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use rustix::{
    io::Errno,
    process::{Pid, test_kill_process},
};

/// The longest the app waits for a last save when it quits. That takes longer
/// only if it looks at a log that does not answer, as on a server that is gone.
const LAST_PATIENCE: Duration = Duration::from_secs(2);

/// The next start has to read the file, whatever mode the old one had.
const READ_BY_USER: u32 = 0o400;

pub(crate) struct KeptFile {
    path: PathBuf,
    /// The version it has. A save that comes late does not go back.
    saved: Mutex<u64>,
    /// How many new files were begun, for their names.
    begun: AtomicU64,
}

/// When a file is written.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum When {
    /// While the app goes on.
    Running,
    /// As the app quits. Does not wait until the disk has it, as a busy one
    /// takes too long. That is only for a loss of power right after.
    Quitting,
}

impl KeptFile {
    /// Removes what apps that were ended while they wrote the file left there.
    pub fn new(path: PathBuf) -> Self {
        remove_new(&end_of_links(&path), |process| !is_running(process));
        Self {
            path,
            saved: Mutex::new(0),
            begun: AtomicU64::new(0),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Writes a new file next to it, and renames that over it: after a crash
    /// there is the old one or the new one. A link at the path stays, and the
    /// file it leads to is replaced. The new file has the mode of the old one.
    /// None waits for another that is being written.
    pub fn write(&self, version: u64, text: &str, when: When) -> io::Result<()> {
        if version <= *self.saved() {
            return Ok(());
        }
        let path = end_of_links(&self.path);
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let new = self.next_new(&path);
        let mode = fs::metadata(&path).map(|old| old.permissions().mode()).ok();
        let written = create(&new, mode)
            .and_then(|mut file| {
                file.write_all(text.as_bytes())?;
                if let Some(mode) = mode {
                    // Not every file system can. Then it stays for its user.
                    let _ = file.set_permissions(Permissions::from_mode(mode | READ_BY_USER));
                }
                match when {
                    When::Running => file.sync_all(),
                    When::Quitting => Ok(()),
                }
            })
            .and_then(|()| self.rename(version, &new, &path));
        if written.is_err() {
            let _ = fs::remove_file(&new);
        } else if when == When::Quitting {
            // Of saves that the app does not live to end.
            remove_new(&path, |process| process == process::id());
        }
        written
    }

    /// Puts the new file in place of the old one, unless that is as new.
    fn rename(&self, version: u64, new: &Path, path: &Path) -> io::Result<()> {
        let mut saved = self.saved();
        if version <= *saved {
            let _ = fs::remove_file(new);
            return Ok(());
        }
        fs::rename(new, path)?;
        *saved = version;
        Ok(())
    }

    /// Another skylog may write its own at the same time, and this one an
    /// earlier version.
    fn next_new(&self, path: &Path) -> PathBuf {
        let n = self.begun.fetch_add(1, Ordering::Relaxed);
        let mut name = path.as_os_str().to_owned();
        name.push(format!(".{}.{n}.new", process::id()));
        name.into()
    }

    fn saved(&self) -> MutexGuard<'_, u64> {
        self.saved.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Makes a new file. In place of an old one with this `mode`, only its user may
/// read it until it has that: the old one may be closed to others.
fn create(new: &Path, mode: Option<u32>) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    if mode.is_some() {
        options.mode(0o600);
    }
    options.open(new)
}

/// Runs the last save, as the app quits, and gives its outcome. gpui would wait
/// for 0.2 s only, and end it then. `None` if it takes far too long.
pub(crate) fn run_last<T: Send + 'static>(save: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (send, outcome) = mpsc::channel();
    thread::spawn(move || send.send(save()));
    outcome.recv_timeout(LAST_PATIENCE).ok()
}

/// Where the file at `path` is, or would be made: at the end of the links, if
/// there is one at the path.
fn end_of_links(path: &Path) -> PathBuf {
    let mut path = path.to_owned();
    // The system does not follow more of them either.
    for _ in 0..32 {
        let Ok(link) = fs::read_link(&path) else {
            break;
        };
        // From the folder of the link, unless it is a path from the root.
        path = path.with_file_name("").join(link);
    }
    path
}

/// Removes the new files for `path` that were made by the processes `of`.
fn remove_new(path: &Path, of: impl Fn(u32) -> bool) {
    let (Some(folder), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str()))
    else {
        return;
    };
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let process = entry.file_name().to_str().and_then(|new| maker(new, name));
        if process.is_some_and(&of) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// The process that made a new file for the one called `name`. `None` if it is
/// another file. Those of earlier versions have no count.
fn maker(new: &str, name: &str) -> Option<u32> {
    let middle = new.strip_prefix(name)?.strip_prefix('.')?;
    let middle = middle.strip_suffix(".new")?;
    let (process, count) = middle.split_once('.').unwrap_or((middle, "0"));
    count.parse::<u64>().ok()?;
    process.parse().ok()
}

/// Whether there is a process with this number. It may be another by now.
fn is_running(process: u32) -> bool {
    let process = i32::try_from(process).ok().and_then(Pid::from_raw);
    process.is_none_or(|process| test_kill_process(process) != Err(Errno::SRCH))
}
