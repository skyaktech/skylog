//! What the tests of spec M7-4 in the modules `instance_*.rs` share: requests
//! of another skylog, given to the app with `app::take`.
//!
//! The window is the `Ui` of `filter_ui.rs`. Its methods read the tab in
//! front. Tabs count from 0.

use std::path::Path;

use gpui_kit::TestAppContext;
use skylog::app;
use skylog_core::instance::Request;

pub fn request<P: AsRef<Path>>(files: &[P]) -> Request {
    let files = files.iter().map(|file| file.as_ref().to_owned()).collect();
    Request { files }
}

/// A request without files.
pub fn no_files() -> Request {
    Request::default()
}

/// The app takes a request for `files`. Draws no frame, and runs no task.
pub fn take<P: AsRef<Path>>(files: &[P], cx: &TestAppContext) {
    let request = request(files);
    cx.update(|cx| app::take(request, cx));
}

/// The app takes a request without files.
pub fn take_none(cx: &TestAppContext) {
    cx.update(|cx| app::take(no_files(), cx));
}
