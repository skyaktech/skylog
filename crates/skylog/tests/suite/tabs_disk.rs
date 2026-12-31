//! A log on a disk that is pulled out and put in again, which only a Mac can
//! play. The tab of the log, and what asking for the log again does. Beyond
//! AC-8 of spec M7-1.

use std::{
    fs::{self, OpenOptions},
    io::Write as _,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    process::Command,
};

use gpui_kit::TestAppContext;
use skylog::status::FILE_UNREADABLE;
use tempfile::TempDir;

use crate::files::temp_dir;
use crate::filter_ui::{Chip, Ui, keep_drop};
use crate::follow_ui::{init, on, wait_for_right, wait_until_shown, window_on};
use crate::instance_ui::take;
use crate::marks_ui::Marks as _;
use crate::scan_ui::{Mode, Scans as _};
use crate::session_ui::Sessions as _;
use crate::split_ui::Pane;
use crate::tabs_ui::{OPEN_KEY, Tabs as _, log_files};

/// A small disk, made of a file, that can be pulled out while a file on it is
/// open. Reads of that file fail from then on.
struct Disk {
    dir: TempDir,
}

impl Disk {
    /// It is there.
    fn new() -> Self {
        let dir = temp_dir();
        fs::create_dir(dir.path().join("disk")).expect("make a folder");
        let disk = Self { dir };
        let create = ["create", "-quiet", "-size", "1m", "-fs", "HFS+"];
        hdiutil(&create, &[disk.image()]);
        disk.put_in();
        disk
    }

    fn image(&self) -> PathBuf {
        self.dir.path().join("disk.dmg")
    }

    /// The folder that its files are in.
    fn path(&self) -> PathBuf {
        self.dir.path().join("disk")
    }

    fn put_in(&self) {
        // Finder does not show it.
        let attach = ["attach", "-quiet", "-nobrowse", "-mountpoint"];
        hdiutil(&attach, &[self.path(), self.image()]);
    }

    fn pull_out(&self) {
        hdiutil(&["detach", "-quiet", "-force"], &[self.path()]);
    }
}

impl Drop for Disk {
    fn drop(&mut self) {
        // Fails if it is out already.
        let _ = Command::new("hdiutil")
            .args(["detach", "-quiet", "-force"])
            .arg(self.path())
            .output();
    }
}

#[track_caller]
fn hdiutil(arguments: &[&str], paths: &[PathBuf]) {
    let output = Command::new("hdiutil").args(arguments).args(paths).output();
    let output = output.expect("run hdiutil");
    assert!(output.status.success(), "hdiutil: {output:?}");
}

/// Asks for the file with Cmd-O, or as another skylog does.
fn ask(ui: &mut Ui, path: &Path, by_request: bool) {
    if by_request {
        take(&[path], &ui.cx);
    } else {
        ui.choose_with(OPEN_KEY, &[path]);
    }
}

/// The disk of a log was pulled out, after which the log is not followed any
/// more. Asked for again, it is read anew in its tab, as `Open in This Tab…`
/// does. The tab was opened through a link, and keeps the name of that.
#[gpui_kit::test]
async fn a_file_that_could_no_longer_be_read_is_read_anew_in_its_tab(cx: &mut TestAppContext) {
    let disk = Disk::new();
    let path = disk.path().join("a.log");
    fs::write(&path, keep_drop(20)).expect("write the test file");
    let (dir, others) = log_files(2);
    let link = dir.path().join("link.log");
    symlink(&path, &link).expect("make a link");
    init(cx);
    let chips = [Chip::include("keep")];
    let mut ui = window_on(Mode::Split, &link, &chips, cx).await;
    ui.open_tabs(&others[1..]).await;
    let titles = ["link.log", "b.log"];
    for by_request in [false, true] {
        let when = format!("by a request: {by_request}");
        ui.go_to_tab(0);
        ui.press_margin(Pane::Upper, 2);
        disk.pull_out();
        wait_for_right(&mut ui, FILE_UNREADABLE).await;
        ui.go_to_tab(1);
        // It cannot be opened, and the tab still has the lines.
        ask(&mut ui, &link, by_request);
        ui.wait_for_tabs(&titles, 0).await;
        ui.assert_no_dialog(&when).await;
        ui.assert_tabs(&titles, 0, &when);
        assert_eq!(ui.right(), FILE_UNREADABLE, "{when}: no disk");
        assert_eq!(ui.mark_count(), 1, "{when}: no disk");

        disk.put_in();
        let mut log = OpenOptions::new().append(true).open(&path).unwrap();
        log.write_all(b"keep late\n").unwrap();
        ui.go_to_tab(1);
        ask(&mut ui, &path, by_request);
        ui.wait_for_tabs(&titles, 0).await;
        wait_until_shown(&mut ui, &path, &on(&chips)).await;
        ui.assert_tabs(&titles, 0, &when);
        ui.assert_marked(&[], &when);
        // And it is followed.
        log.write_all(b"keep later\n").unwrap();
        wait_until_shown(&mut ui, &path, &on(&chips)).await;
    }
}
