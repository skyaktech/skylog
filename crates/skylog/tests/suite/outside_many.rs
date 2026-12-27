//! More tabs than fit in the 256 files that macOS lets an app have open by
//! default.

use std::{env, path::PathBuf, process::Command};

use gpui_kit::TestAppContext;
use skylog_core::session::Session;

use crate::files::{numbered, temp_dir, write_file};
use crate::follow_ui::init;
use crate::outside_ui::files;
use crate::session_ui::{Kept, Sessions as _, end, keep, open, titles};
use crate::tabs_ui::Tabs as _;

const TABS: usize = 60;

/// The limit is that of a whole process, so this runs in one of its own: see
/// the test below.
#[gpui_kit::test]
#[ignore = "run by sixty_files_where_256_may_be_open"]
async fn sixty_files(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let paths: Vec<PathBuf> = (0..TABS)
        .map(|n| write_file(&dir, &format!("{n}.log"), &numbered("line", 10)))
        .collect();
    let kept = Kept::new();
    init(cx);
    keep(&kept.path, cx);
    let mut ui = open(files(&paths), cx).await;

    let when = "a start with 60 files";
    let names = titles(&paths);
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    ui.wait_for_tabs(&names, TABS - 1).await;
    ui.assert_no_dialog(when).await;
    let paths_of = |session: Session| {
        let tabs = session.tabs.into_iter();
        tabs.map(|tab| PathBuf::from(tab.path)).collect::<Vec<_>>()
    };
    ui.assert_saves(&kept, paths, paths_of, when).await;
    end(ui);
}

#[test]
fn sixty_files_where_256_may_be_open() {
    let output = Command::new("/bin/sh")
        .args(["-c", r#"ulimit -S -n 256 && exec "$0" "$@""#])
        .arg(env::current_exe().expect("the path of the tests"))
        .args(["--exact", "outside_many::sixty_files", "--ignored"])
        .output()
        .expect("run the test in a process of its own");
    let printed = String::from_utf8_lossy(&output.stdout);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{printed}{errors}");
    assert!(printed.contains("1 passed"), "{printed}{errors}");
}
