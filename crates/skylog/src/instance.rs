//! Requests of other skylogs, which hand their files to this one, and URLs that
//! macOS asks it to open: the window that gets the files, and the ways they come.

use std::{
    ffi::OsString,
    mem,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use gpui_kit::{AnyWindowHandle, App, Entity, Global, Subscription, Task, WeakEntity, Window};
use skylog_core::{
    instance::{Listener, Listening, Request},
    url::file_of_url,
};

use crate::{args::Options, main_view::MainView, news::News, places::Os, session_store};

/// Where requests go.
#[derive(Default)]
struct Requests {
    /// The windows of the app, the oldest first. Some may be closed.
    windows: Vec<(AnyWindowHandle, WeakEntity<MainView>)>,
    /// Files that came while there was no window.
    waiting: Vec<PathBuf>,
    /// All files that came and are in no tab yet, in their order.
    unopened: Vec<PathBuf>,
}

impl Global for Requests {}

/// The listener of the app.
struct Taking {
    /// Until the app quits.
    listening: Option<Listening>,
    inbox: Arc<Inbox<Request>>,
    _take: Task<()>,
    _quit: Subscription,
}

impl Global for Taking {}

/// What came from outside, on its way to the app.
struct Inbox<T> {
    came: Mutex<Vec<T>>,
    news: News,
}

impl<T> Default for Inbox<T> {
    fn default() -> Self {
        Self {
            came: Mutex::default(),
            news: News::default(),
        }
    }
}

impl<T> Inbox<T> {
    fn put(&self, one: T) {
        let mut came = self.came.lock().unwrap_or_else(PoisonError::into_inner);
        came.push(one);
        drop(came);
        self.news.tell();
    }

    fn take_all(&self) -> Vec<T> {
        mem::take(&mut self.came.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// URLs that macOS asked skylog to open, on their way to the app.
#[derive(Clone, Default)]
pub struct UrlQueue(Arc<Inbox<Vec<String>>>);

impl UrlQueue {
    /// On the thread of the app, with no `App` at hand. Also before the app
    /// runs.
    pub fn put(&self, urls: Vec<String>) {
        self.0.put(urls);
    }
}

/// The queue the app takes URLs from.
struct TakingUrls {
    queue: UrlQueue,
    _take: Task<()>,
}

impl Global for TakingUrls {}

/// The folder a start claims, if it does. `var` gives the value of a variable
/// of the environment, or `None`.
pub fn instance_folder(
    options: &Options,
    os: Os,
    var: &dyn Fn(&str) -> Option<OsString>,
) -> Option<PathBuf> {
    let session = session_store::session_path(options, os, var)?;
    session.parent().map(Path::to_path_buf)
}

/// The app takes the requests that come to the listener, from now on.
pub fn take_requests(listener: Listener, cx: &mut App) {
    let inbox = Arc::new(Inbox::default());
    let listening = listener.listen({
        let inbox = inbox.clone();
        move |request| inbox.put(request)
    });
    let task = cx.spawn({
        let inbox = inbox.clone();
        async move |cx| {
            loop {
                inbox.news.come().await;
                for request in inbox.take_all() {
                    cx.update(|cx| take(request, cx));
                }
            }
        }
    });
    let quit = cx.on_app_quit(|cx| {
        session_store::save_at_quit(cx);
        // Only now, as the next skylog that has the folder reads the session.
        cx.global_mut::<Taking>().listening = None;
        Task::ready(())
    });
    cx.set_global(Taking {
        listening: Some(listening),
        inbox,
        _take: task,
        _quit: quit,
    });
}

/// The app takes what is in the queue, and what comes to it from now on.
pub fn take_urls_from(queue: UrlQueue, cx: &mut App) {
    let task = cx.spawn({
        let queue = queue.clone();
        async move |cx| {
            loop {
                queue.0.news.come().await;
                for urls in queue.0.take_all() {
                    cx.update(|cx| take_urls(urls, cx));
                }
            }
        }
    });
    cx.set_global(TakingUrls { queue, _take: task });
}

/// Quits the app. It goes on for a moment, and opens nothing any more.
pub(crate) fn quit(cx: &App) {
    stop_taking(cx);
    cx.quit();
}

/// The listener takes no more requests. A skylog that starts now waits until
/// this one has ended, and opens its files itself.
fn stop_taking(cx: &App) {
    let taking = cx.try_global::<Taking>();
    if let Some(listening) = taking.and_then(|taking| taking.listening.as_ref()) {
        listening.stop();
    }
}

/// The files that others or macOS asked for and that are in no tab, as the app
/// ends. It takes no more requests from now on.
pub(crate) fn last_unopened(cx: &mut App) -> Vec<PathBuf> {
    // Not before, if it was the system that quit the app.
    stop_taking(cx);
    let taking = cx.try_global::<Taking>();
    let untaken = taking.map_or_else(Vec::new, |taking| taking.inbox.take_all());
    let urls = cx.try_global::<TakingUrls>();
    let untaken_urls = urls.map_or_else(Vec::new, |urls| urls.queue.0.take_all());
    let mut files = mem::take(&mut cx.default_global::<Requests>().unopened);
    files.extend(untaken.into_iter().flat_map(|request| request.files));
    files.extend(untaken_urls.into_iter().flat_map(files_of));
    files
}

/// Files of a request have their tabs, or the user is told why not.
pub(crate) fn opened<'a>(files: impl Iterator<Item = &'a Path>, cx: &mut App) {
    let unopened = &mut cx.default_global::<Requests>().unopened;
    for file in files {
        if let Some(n) = unopened.iter().position(|other| other == file) {
            unopened.remove(n);
        }
    }
}

/// What a request does: the oldest window that is open comes to the front, and
/// gets the files in tabs. Without a window, the first one that opens gets
/// them.
pub fn take(request: Request, cx: &mut App) {
    let open = cx.windows();
    let requests = cx.default_global::<Requests>();
    requests.unopened.extend(request.files.iter().cloned());
    requests.windows.retain(|(window, _)| open.contains(window));
    let oldest = requests.windows.first();
    let Some((window, main)) = oldest.and_then(|(window, main)| Some((*window, main.upgrade()?)))
    else {
        requests.waiting.extend(request.files);
        return;
    };
    // At once, for the order of all that is asked for. The rest once nothing
    // else has the window.
    main.update(cx, |main, _| main.request_files(request.files));
    cx.defer(move |cx| {
        // Fails if the window has closed.
        let _ = window.update(cx, |_, window, cx| {
            window.activate_window();
            main.update(cx, |main, cx| main.open_next(window, cx));
        });
    });
    cx.activate(true);
}

/// What URLs from macOS do: the same as a request of their files.
pub fn take_urls(urls: Vec<String>, cx: &mut App) {
    let files = files_of(urls);
    take(Request { files }, cx);
}

/// The files of those URLs that name one.
fn files_of(urls: Vec<String>) -> Vec<PathBuf> {
    urls.iter().filter_map(|url| file_of_url(url)).collect()
}

/// The window can get requests from now on, and gets those that waited for
/// one.
pub(crate) fn window_opened(main: &Entity<MainView>, window: &mut Window, cx: &mut App) {
    let requests = cx.default_global::<Requests>();
    let handle = window.window_handle();
    requests.windows.push((handle, main.downgrade()));
    let files = mem::take(&mut requests.waiting);
    main.update(cx, |main, cx| {
        main.request_files(files);
        // Once the window can tell whether it shows a dialog.
        cx.defer_in(window, MainView::open_next);
    });
}
