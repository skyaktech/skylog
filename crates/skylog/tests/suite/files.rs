//! Files for the tests that open them: small logs, the huge sparse file of
//! spec M1-2, and whether this process still has a file open.

use std::{
    env,
    fs::{self, File},
    io::{Seek, SeekFrom, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant},
};

use tempfile::TempDir;

/// A guard against a hang or a full read of the huge file, not a speed limit.
pub const GUARD: Duration = Duration::from_secs(60);

const GIB: u64 = 1024 * 1024 * 1024;
const TIB: u64 = 1024 * GIB;

pub fn temp_dir() -> TempDir {
    tempfile::tempdir().expect("make a temporary folder")
}

pub fn write_file(dir: &TempDir, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.path().join(name);
    fs::write(&path, bytes).expect("write the test file");
    path
}

/// `count` lines `{prefix} 0` to `{prefix} {count - 1}`, each with `\n`.
pub fn numbered(prefix: &str, count: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    for index in 0..count {
        bytes.extend_from_slice(format!("{prefix} {index}\n").as_bytes());
    }
    bytes
}

/// Folders `build` and `logs`, with `a.log`, `b.log` and `c.log` of 50 lines
/// in `logs`.
pub fn build_and_logs() -> TempDir {
    let dir = temp_dir();
    for folder in ["build", "logs"] {
        fs::create_dir(dir.path().join(folder)).expect("make a folder");
    }
    for name in ["a", "b", "c"] {
        write_file(&dir, &format!("logs/{name}.log"), &numbered(name, 50));
    }
    dir
}

/// Runs one ignored test of the suite in `folder`. The current folder is that
/// of a whole process, so the test gets one of its own.
#[track_caller]
pub fn run_in(folder: &Path, test: &str) {
    let output = Command::new(env::current_exe().expect("the path of the tests"))
        .args(["--exact", test, "--ignored"])
        .current_dir(folder)
        .output()
        .expect("run the test in a process of its own");
    let printed = String::from_utf8_lossy(&output.stdout);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{printed}{errors}");
    assert!(printed.contains("1 passed"), "{printed}{errors}");
}

/// Removes the current folder, and makes an empty one with its name. Gives the
/// folder it is in.
pub fn make_current_folder_anew() -> PathBuf {
    let folder = env::current_dir().expect("the current folder");
    fs::remove_dir(&folder).expect("remove the current folder");
    fs::create_dir(&folder).expect("make it anew");
    folder.parent().expect("a folder around it").to_path_buf()
}

/// 300 short lines, a gap of 1 GiB, `\n`, 300 short lines, a gap of 16 TiB,
/// `\nend\n`. 601 lines are found within a second, then nothing for more
/// than 10 minutes. Line 300 is the first gap: never draw it.
pub struct HugeFile {
    _dir: TempDir,
    pub path: PathBuf,
}

pub fn huge_file() -> HugeFile {
    let dir = temp_dir();
    let path = dir.path().join("huge.log");
    {
        let mut file = File::create(&path).expect("create the huge file");
        file.write_all(&numbered("first", 300)).unwrap();
        file.seek(SeekFrom::Current(GIB as i64)).unwrap();
        file.write_all(b"\n").unwrap();
        file.write_all(&numbered("second", 300)).unwrap();
        file.seek(SeekFrom::Current(16 * TIB as i64)).unwrap();
        file.write_all(b"\nend\n").unwrap();
    }
    HugeFile { _dir: dir, path }
}

/// The text of a line of the huge file's first group.
pub fn huge_line(index: u64) -> String {
    assert!(index < 300, "line {index} is not in the first group");
    format!("first {index}")
}

/// Inode and length: what tells a file apart in `/dev/fd`.
pub fn file_id(path: &Path) -> (u64, u64) {
    let metadata = fs::metadata(path).expect("stat the test file");
    (metadata.ino(), metadata.len())
}

/// Whether this process has the file `(ino, len)` open, through any entry
/// of `/dev/fd`. Opens no handle to the file itself. On macOS an entry of
/// `/dev/fd` has the inode of its file but the device of `/dev`, so the
/// length tells the file apart instead.
///
/// `None` if an entry could not be read, which happens now and then while
/// other threads open and close files: the file may hide behind it.
pub fn is_open((ino, len): (u64, u64)) -> Option<bool> {
    let mut conclusive = true;
    for entry in fs::read_dir("/dev/fd").expect("list /dev/fd") {
        match entry.and_then(|entry| fs::metadata(entry.path())) {
            Ok(metadata) => {
                if metadata.is_file() && metadata.ino() == ino && metadata.len() == len {
                    return Some(true);
                }
            }
            Err(_) => conclusive = false,
        }
    }
    conclusive.then_some(false)
}

/// Polls `is_open` until it is sure. Fails the test after the guard.
pub fn surely_open(id: (u64, u64)) -> bool {
    let start = Instant::now();
    loop {
        if let Some(open) = is_open(id) {
            return open;
        }
        assert!(start.elapsed() < GUARD, "no complete look at /dev/fd");
        thread::sleep(Duration::from_millis(1));
    }
}
