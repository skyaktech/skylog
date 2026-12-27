//! What the tests of spec M8-1 in the modules `urls_*.rs` share: URLs of
//! files, as macOS gives them, and the ways they come to the app.
//!
//! The window is the `Ui` of `filter_ui.rs`. Its methods read the tab in
//! front. Tabs count from 0.

use std::{
    os::unix::ffi::OsStrExt as _,
    path::{Path, PathBuf},
};

use gpui_kit::TestAppContext;
use skylog::app::{self, UrlQueue};
use tempfile::TempDir;

use crate::files::{numbered, write_file};

/// A URL that names no file.
pub const NO_FILE: &str = "https://example.com/a.log";

/// The URL of a file, with only the escapes it needs.
pub fn url(path: impl AsRef<Path>) -> String {
    url_with(path.as_ref(), |byte| {
        byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte)
    })
}

/// The URL of a file with every letter as an escape.
pub fn escaped_url(path: &Path) -> String {
    url_with(path, |byte| byte == b'/')
}

fn url_with(path: &Path, plain: impl Fn(u8) -> bool) -> String {
    let mut url = "file://".to_string();
    for &byte in path.as_os_str().as_bytes() {
        if plain(byte) {
            url.push(char::from(byte));
        } else {
            url.push_str(&format!("%{byte:02X}"));
        }
    }
    url
}

/// The URLs of files.
pub fn urls<P: AsRef<Path>>(paths: &[P]) -> Vec<String> {
    paths.iter().map(url).collect()
}

/// The names of [`named_files`].
pub const NAMES: [&str; 3] = ["my app.log", "café.log", "100%.log"];

/// Files whose names need escapes in a URL.
pub fn named_files(dir: &TempDir) -> [PathBuf; 3] {
    let mut lines = 20;
    NAMES.map(|name| {
        lines += 1;
        write_file(dir, name, &numbered("line", lines))
    })
}

/// The app takes these URLs. Draws no frame, and runs no task.
pub fn take_urls(urls: Vec<String>, cx: &TestAppContext) {
    cx.update(|cx| app::take_urls(urls, cx));
}

/// The app takes what is in the queue, and what comes to it.
pub fn take_urls_from(queue: &UrlQueue, cx: &TestAppContext) {
    let queue = queue.clone();
    cx.update(|cx| app::take_urls_from(queue, cx));
}
