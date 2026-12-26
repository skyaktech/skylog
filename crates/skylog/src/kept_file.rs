//! A file that the app keeps something in, written anew after each change.

use std::{
    fs::{self, File},
    io::{self, Write as _},
    path::{Path, PathBuf},
    process,
    sync::{Mutex, MutexGuard, PoisonError},
};

pub(crate) struct KeptFile {
    path: PathBuf,
    /// The version it has. A save that comes late does not go back.
    saved: u64,
}

impl KeptFile {
    pub fn new(path: PathBuf) -> Self {
        Self { path, saved: 0 }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Writes a new file next to it, and renames that over it: after a crash
    /// there is the old one or the new one.
    pub fn write(&mut self, version: u64, text: &str) -> io::Result<()> {
        if version <= self.saved {
            return Ok(());
        }
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder)?;
        }
        let mut name = self.path.clone().into_os_string();
        // Another skylog may write its own at the same time.
        name.push(format!(".{}.new", process::id()));
        let new = PathBuf::from(name);
        let written = File::create(&new)
            .and_then(|mut file| {
                file.write_all(text.as_bytes())?;
                file.sync_all()
            })
            .and_then(|()| fs::rename(&new, &self.path));
        if written.is_err() {
            let _ = fs::remove_file(&new);
        } else {
            self.saved = version;
        }
        written
    }
}

pub(crate) fn lock(file: &Mutex<KeptFile>) -> MutexGuard<'_, KeptFile> {
    file.lock().unwrap_or_else(PoisonError::into_inner)
}
