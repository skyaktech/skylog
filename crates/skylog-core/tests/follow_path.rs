//! Another file at the path of a followed file, or none, or one that cannot
//! be followed. Spec M5-2, AC-6 to AC-11. By hand, but for the pipe.

mod follow_load_support;
mod follow_support;

use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

use follow_load_support::*;
use follow_support::*;
use skylog_core::file::Status;

const SIZES: [Option<usize>; 2] = [Some(16), None];

fn rotated(path: &Path) -> PathBuf {
    path.with_file_name("app.log.1")
}

// AC-6

/// The first file, and others: shorter, equally long, longer, with the same
/// first 2,000 bytes, and with the same content.
fn first_and_others() -> (Vec<u8>, [(&'static str, Vec<u8>); 5]) {
    let first = varied_content(300);
    let equally_long = first
        .iter()
        .map(|byte| if *byte == b'l' { b'L' } else { *byte })
        .collect();
    let others = [
        ("shorter", b"another\nfile\nopen".to_vec()),
        ("equally long", equally_long),
        ("longer", [b"another\n", &varied_content(400)[..]].concat()),
        (
            "the same at first",
            [&first[..2_000], b"and then another\n", &first[2_000..]].concat(),
        ),
        ("the same", first.clone()),
    ];
    (first, others)
}

/// Replaces the file with `bring` and checks that the other one is followed.
fn check_other(bring: impl Fn(&Path, &[u8]) -> Writer) {
    let (first, others) = first_and_others();
    for (name, bytes) in &others {
        for size in SIZES {
            let what = format!("{name}, chunk size {size:?}");
            let (_dir, path, writer) = new_file(&first);
            let following = follow(&path, by_hand(size));
            check_settled(&following, &writer, size, 0, Status::Followed, &what);
            let mut other = bring(&path, bytes);
            check_settled(&following, &other, size, 1, Status::Followed, &what);
            other.append(b"appended\n");
            let snapshot = check_settled(&following, &other, size, 1, Status::Followed, &what);
            assert_equal(&snapshot, &fresh_load(&path, size), &what);
        }
    }
}

#[test]
fn ac6_another_file_is_renamed_over_the_path() {
    check_other(Writer::rename_over);
}

#[test]
fn ac6_a_new_file_after_a_delete() {
    check_other(|path, bytes| {
        fs::remove_file(path).expect("delete the file");
        Writer::create(path, bytes)
    });
}

#[test]
fn ac6_a_new_file_after_a_rename() {
    check_other(|path, bytes| {
        fs::rename(path, rotated(path)).expect("rename the file");
        Writer::create(path, bytes)
    });
}

#[test]
fn ac6_a_symbolic_link_is_made_to_point_to_another_file() {
    let (first, others) = first_and_others();
    for (name, bytes) in &others {
        for size in SIZES {
            let what = format!("{name}, chunk size {size:?}");
            let (dir, target, writer) = new_file(&first);
            let link = dir.path().join("link.log");
            symlink(&target, &link).expect("make the link");
            let following = follow(&link, by_hand(size));
            check_settled(&following, &writer, size, 0, Status::Followed, &what);

            let other_target = dir.path().join("other.log");
            let mut other = Writer::create(&other_target, bytes);
            check_settled(&following, &writer, size, 0, Status::Followed, &what);
            fs::remove_file(&link).expect("remove the link");
            symlink(&other_target, &link).expect("make the link again");
            check_settled(&following, &other, size, 1, Status::Followed, &what);
            other.append(b"appended\n");
            check_settled(&following, &other, size, 1, Status::Followed, &what);
        }
    }
}

// AC-7

fn check_missing(remove: impl Fn(&Path)) {
    for size in SIZES {
        let (_dir, path, mut writer) = new_file(&varied_content(300));
        let following = follow(&path, by_hand(size));
        let before = Kept::new(check_settled(
            &following,
            &writer,
            size,
            0,
            Status::Followed,
            "at first",
        ));
        remove(&path);
        let what = format!("nothing at the path, chunk size {size:?}");
        check_settled(&following, &writer, size, 0, Status::Missing, &what);
        for i in 0..20 {
            // Every third one has no line ending.
            let end = if i % 3 == 2 { "" } else { "\n" };
            writer.append(format!("appended {i}{end}").as_bytes());
            let what = format!("{what}, append {i}");
            check_settled(&following, &writer, size, 0, Status::Missing, &what);
        }
        before.assert_unchanged("at the end");
    }
}

#[test]
fn ac7_the_file_is_deleted() {
    check_missing(|path| fs::remove_file(path).expect("delete the file"));
}

#[test]
fn ac7_the_file_is_renamed() {
    check_missing(|path| fs::rename(path, rotated(path)).expect("rename the file"));
}

// AC-8, with AC-17

#[test]
fn ac8_ac17_a_rotation() {
    use Status::{Followed, Missing};
    for size in [Some(1), Some(3), None] {
        let (_dir, path, mut old) = new_file(b"a\nb\n");
        let following = follow(&path, by_hand(size));
        let mut kept: Vec<(Kept, u64)> = Vec::new();
        let mut check = |writer: &Writer, lines: &[&str], generation, status, step: &str| {
            let what = format!("{step}, chunk size {size:?}");
            let snapshot = check_settled(&following, writer, size, generation, status, &what);
            let found: Vec<_> = lines_of(&snapshot).into_iter().flatten().collect();
            assert_eq!(found, lines, "{what}");
            let snapshot = Kept::new(snapshot);
            if let Some((earlier, before)) = kept.last() {
                assert!(generation >= *before);
                if generation == *before {
                    snapshot.assert_goes_on_from(earlier);
                }
            }
            kept.push((snapshot, generation));
            for (snapshot, generation) in &kept {
                assert_eq!(snapshot.log.generation(), *generation, "{what}");
                snapshot.assert_unchanged(&what);
            }
        };

        check(&old, &["a", "b"], 0, Followed, "followed");
        fs::rename(&path, rotated(&path)).expect("rename the file");
        check(&old, &["a", "b"], 0, Missing, "renamed");
        old.append(b"c\n");
        check(&old, &["a", "b", "c"], 0, Missing, "appended after it");
        let mut new = Writer::create(&path, b"d\n");
        check(&new, &["d"], 1, Followed, "a new file");
        old.append(b"e\n");
        check(&new, &["d"], 1, Followed, "appended to the old file");
        new.append(b"f\n");
        check(&new, &["d", "f"], 1, Followed, "appended to the new file");
    }
}

// AC-9 and AC-10

/// What is at the path and cannot be followed.
#[derive(Clone, Copy, Debug)]
enum Refused {
    Folder,
    Pipe,
    Utf16(&'static [u8]),
    NoPermission,
}

const REFUSED: [Refused; 5] = [
    Refused::Folder,
    Refused::Pipe,
    Refused::Utf16(b"\xFF\xFEa\x00\n\x00"),
    Refused::Utf16(b"\xFE\xFF\x00a\x00\n"),
    Refused::NoPermission,
];

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("set the mode");
}

impl Refused {
    fn put(self, path: &Path) {
        match self {
            Self::Folder => fs::create_dir(path).expect("make a folder"),
            Self::Pipe => {
                let status = Command::new("mkfifo")
                    .arg(path)
                    .status()
                    .expect("run mkfifo");
                assert!(status.success(), "mkfifo failed");
            }
            Self::Utf16(bytes) => fs::write(path, bytes).expect("write the UTF-16 file"),
            Self::NoPermission => {
                fs::write(path, b"secret\n").expect("write the file");
                set_mode(path, 0o000);
            }
        }
    }

    fn status(self) -> Status {
        match self {
            Self::Folder | Self::Pipe => Status::NotAFile,
            Self::Utf16(_) => Status::Utf16,
            Self::NoPermission => Status::Unreadable(ErrorKind::PermissionDenied),
        }
    }

    /// Lets a file be at the path that can be followed.
    fn make_way(self, path: &Path) -> Writer {
        match self {
            Self::Folder => fs::remove_dir(path).expect("remove the folder"),
            Self::Pipe => fs::remove_file(path).expect("remove the pipe"),
            Self::Utf16(_) => return Writer::rename_over(path, b"readable\nopen"),
            Self::NoPermission => fs::remove_file(path).expect("remove the file"),
        }
        Writer::create(path, b"readable\nopen")
    }
}

/// Deletes the followed file, puts `refused` there, and checks that the
/// followed one stays.
fn check_refused(refused: Refused) {
    for size in SIZES {
        let (_dir, path, mut writer) = new_file(&varied_content(30));
        let following = follow(&path, by_hand(size));
        settle(&following);
        fs::remove_file(&path).expect("delete the file");
        refused.put(&path);
        for step in ["put there", "looked at again"] {
            let what = format!("{refused:?} {step}, chunk size {size:?}");
            check_settled(&following, &writer, size, 0, refused.status(), &what);
        }
        for piece in [&b"open"[..], b" and closed\n"] {
            writer.append(piece);
            let what = format!("append after {refused:?}, chunk size {size:?}");
            check_settled(&following, &writer, size, 0, refused.status(), &what);
        }
        assert_eq!(following.error(), None);
    }
}

#[test]
fn ac9_what_cannot_be_followed_is_not_loaded() {
    for refused in REFUSED {
        guarded("AC-9", move || check_refused(refused));
    }
}

/// Linux gives 0 as the length of the files in `/proc`, which have a text.
/// macOS has no such file.
#[cfg(target_os = "linux")]
#[test]
fn a_file_whose_length_is_given_as_0_is_not_loaded() {
    let refused = Status::Unreadable(ErrorKind::Unsupported);
    for size in SIZES {
        let what = format!("chunk size {size:?}");
        let (_dir, path, mut writer) = new_file(b"a\nb\n");
        let following = follow(&path, by_hand(size));
        settle(&following);
        fs::remove_file(&path).expect("delete the file");
        symlink("/proc/self/limits", &path).expect("make the link");
        check_settled(&following, &writer, size, 0, refused, &what);
        writer.append(b"c\n");
        check_settled(&following, &writer, size, 0, refused, &what);
        fs::remove_file(&path).expect("remove the link");
        let other = Writer::create(&path, b"");
        check_settled(&following, &other, size, 1, Status::Followed, &what);
    }
}

#[test]
fn ac9_no_poll_waits_for_the_writer_of_a_pipe() {
    guarded("AC-9 with polls", || {
        let (_dir, path, mut writer) = new_file(b"a\n");
        let following = follow(&path, polling_only(None, Duration::from_millis(10)));
        fs::remove_file(&path).expect("delete the file");
        Refused::Pipe.put(&path);
        poll_until("the pipe to be noticed", || {
            following.status() == Status::NotAFile
        });
        thread::sleep(A_SECOND);
        assert_eq!(following.status(), Status::NotAFile);
        // The polls still go on.
        writer.append(b"b\n");
        let expected = Shown::new(0, Status::NotAFile, &writer.bytes);
        wait_for_shown(&following, &expected, "the append");
        drop(following);
    });
}

#[test]
fn ac10_what_can_be_followed_again_is_loaded_at_the_next_look() {
    for refused in REFUSED {
        guarded("AC-10", move || {
            for size in SIZES {
                let what = format!("after {refused:?}, chunk size {size:?}");
                let (_dir, path, writer) = new_file(b"a\nb\n");
                let following = follow(&path, by_hand(size));
                settle(&following);
                fs::remove_file(&path).expect("delete the file");
                refused.put(&path);
                check_settled(&following, &writer, size, 0, refused.status(), &what);
                let mut other = refused.make_way(&path);
                check_settled(&following, &other, size, 1, Status::Followed, &what);
                other.append(b"appended\n");
                check_settled(&following, &other, size, 1, Status::Followed, &what);
            }
        });
    }
}

#[test]
fn ac10_a_file_that_may_be_read_again_is_loaded_at_the_next_look() {
    let refused = Status::Unreadable(ErrorKind::PermissionDenied);
    for size in SIZES {
        let what = format!("chunk size {size:?}");
        let (_dir, path, writer) = new_file(b"a\nb\n");
        let following = follow(&path, by_hand(size));
        settle(&following);
        fs::remove_file(&path).expect("delete the file");
        let mut other = Writer::create(&path, b"secret\nopen");
        set_mode(&path, 0o000);
        check_settled(&following, &writer, size, 0, refused, &what);
        set_mode(&path, 0o644);
        check_settled(&following, &other, size, 1, Status::Followed, &what);
        other.append(b"appended\n");
        check_settled(&following, &other, size, 1, Status::Followed, &what);
    }
}

// AC-11

#[test]
fn ac11_a_renamed_file_is_cut_before_the_new_one_is_written() {
    for size in [Some(1), Some(16), None] {
        let what = format!("chunk size {size:?}");
        let (_dir, path, mut old) = new_file(b"a\nb\n");
        let following = follow(&path, by_hand(size));
        settle(&following);
        fs::rename(&path, rotated(&path)).expect("rename the file");
        settle(&following);
        old.append(b"c\n");
        check_settled(&following, &old, size, 0, Status::Missing, &what);

        old.cut(2);
        let snapshot = check_settled(&following, &old, size, 1, Status::Missing, &what);
        assert_eq!(lines_of(&snapshot), [Some("a".to_owned())]);
        let new = Writer::create(&path, b"d\n");
        check_settled(&following, &new, size, 2, Status::Followed, &what);
    }
}

#[test]
fn ac11_a_file_that_is_not_at_the_path_is_rewritten() {
    let removes: [fn(&Path); 2] = [
        |path| fs::rename(path, rotated(path)).expect("rename the file"),
        |path| fs::remove_file(path).expect("delete the file"),
    ];
    for size in SIZES {
        for remove in removes {
            let what = format!("chunk size {size:?}");
            let (_dir, path, mut old) = new_file(b"a\nb\n");
            let following = follow(&path, by_hand(size));
            settle(&following);
            remove(&path);
            check_settled(&following, &old, size, 0, Status::Missing, &what);
            old.write_at(0, b"X");
            check_settled(&following, &old, size, 1, Status::Missing, &what);
            old.append(b"c\n");
            check_settled(&following, &old, size, 1, Status::Missing, &what);
        }
    }
}
