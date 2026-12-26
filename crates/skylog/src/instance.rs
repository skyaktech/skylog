//! Requests of other skylogs, which hand their files to this one: the window
//! that gets them, and the listener they come from.

use std::{
    mem,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Entity, Global, Subscription, Task, WeakEntity, Window,
};
use skylog_core::instance::{Listener, Listening, Request};

use crate::{args::Options, main_view::MainView, news::News, session_store};

/// Where requests go.
#[derive(Default)]
struct Requests {
    /// The windows of the app, the oldest first. Some may be closed.
    windows: Vec<(AnyWindowHandle, WeakEntity<MainView>)>,
    /// Files that came while there was no window.
    waiting: Vec<PathBuf>,
}

impl Global for Requests {}

/// The listener of the app.
struct Taking {
    /// Until the app quits.
    listening: Option<Listening>,
    _take: Task<()>,
    _quit: Subscription,
}

impl Global for Taking {}

/// What came to the listener, on its way to the app.
#[derive(Default)]
struct Inbox {
    requests: Mutex<Vec<Request>>,
    news: News,
}

impl Inbox {
    fn put(&self, request: Request) {
        let mut requests = self.requests.lock().unwrap_or_else(PoisonError::into_inner);
        requests.push(request);
        drop(requests);
        self.news.tell();
    }

    fn take_all(&self) -> Vec<Request> {
        mem::take(&mut self.requests.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// The folder a start claims, if it does.
pub fn instance_folder(options: &Options, home: Option<&Path>) -> Option<PathBuf> {
    let session = session_store::session_path(options, home)?;
    session.parent().map(Path::to_path_buf)
}

/// The app takes the requests that come to the listener, from now on.
pub fn take_requests(listener: Listener, cx: &mut App) {
    let inbox = Arc::new(Inbox::default());
    let listening = listener.listen({
        let inbox = inbox.clone();
        move |request| inbox.put(request)
    });
    let task = cx.spawn(async move |cx| {
        loop {
            inbox.news.come().await;
            for request in inbox.take_all() {
                cx.update(|cx| take(request, cx));
            }
        }
    });
    let quit = cx.on_app_quit(|cx| {
        let listening = cx.global_mut::<Taking>().listening.take();
        // The next skylog that has the folder reads the session.
        let saved = session_store::save_at_quit(cx);
        cx.background_spawn(async move {
            saved.await;
            drop(listening);
        })
    });
    cx.set_global(Taking {
        listening: Some(listening),
        _take: task,
        _quit: quit,
    });
}

/// What a request does: the oldest window that is open comes to the front, and
/// gets the files in tabs. Without a window, the first one that opens gets
/// them.
pub fn take(request: Request, cx: &mut App) {
    let open = cx.windows();
    let requests = cx.default_global::<Requests>();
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
