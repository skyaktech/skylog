//! The file that the session is kept in. It is read once, and written in the
//! background after a change. The session is that of the first window: which
//! changes there are is up to `MainView`.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use gpui_kit::{App, AppContext as _, Global, Subscription, Task, WeakEntity};
use skylog_core::session::{Session, Stamp, TabSession, from_json, stamp, to_json};

use crate::{
    args::{Options, Start},
    instance,
    kept_file::{KeptFile, lock},
    main_view::MainView,
};

/// The stamp of a file that could never be read. It holds for no file.
const NO_STAMP: Stamp = Stamp {
    size: u64::MAX,
    start: 0,
};

struct Keeping {
    file: Arc<Mutex<KeptFile>>,
    /// What the file had, until the first window takes it.
    read: Option<Option<Session>>,
    /// The window whose session it is.
    main: Option<WeakEntity<MainView>>,
    /// How often the session changed.
    version: u64,
    /// While the file has yet to get the last change.
    unsaved: Option<Save>,
    _quit: Subscription,
}

impl Global for Keeping {}

/// Reads the session from the file at `path`, and keeps it there from now on.
/// A file that cannot be read is as none.
pub fn keep_session(path: PathBuf, cx: &mut App) {
    let read = read(&path);
    let quit = cx.on_app_quit(save_at_quit);
    cx.set_global(Keeping {
        file: Arc::new(Mutex::new(KeptFile::new(path))),
        read: Some(read),
        main: None,
        version: 0,
        unsaved: None,
        _quit: quit,
    });
}

/// Has the file get what it does not have yet, as the app quits: with the
/// files that others asked for and that are in no tab, so that the next start
/// opens them. Done once the file has it, also if it was asked for before.
pub(crate) fn save_at_quit(cx: &mut App) -> Task<()> {
    if !cx.has_global::<Keeping>() {
        return Task::ready(());
    }
    // What changed since the last look, too.
    let main = cx.global::<Keeping>().main.as_ref();
    if let Some(main) = main.and_then(WeakEntity::upgrade) {
        main.update(cx, |main, cx| main.save_last(cx));
    }
    let unopened = instance::last_unopened(cx);
    if !unopened.is_empty() {
        let keeping = cx.global::<Keeping>();
        let session = match &keeping.unsaved {
            Some(save) => Some(save.session.clone()),
            None => read(lock(&keeping.file).path()),
        };
        save(with_tabs(session, &unopened), cx);
    }
    let last = cx.global::<Keeping>().unsaved.clone();
    cx.background_spawn(async move {
        if let Some(last) = last {
            last.run();
        }
    })
}

/// `session` with a tab for each of `files`, the last one in front.
fn with_tabs(session: Option<Session>, files: &[PathBuf]) -> Session {
    let mut session = session.unwrap_or(Session {
        window: None,
        front: 0,
        tabs: Vec::new(),
    });
    // The session has none whose path is not text.
    for path in files.iter().filter_map(|file| file.to_str()) {
        let there = session.tabs.iter().position(|tab| tab.path == path);
        session.front = there.unwrap_or(session.tabs.len());
        if there.is_none() {
            session.tabs.push(TabSession {
                path: path.to_string(),
                stamp: NO_STAMP,
                chips: Vec::new(),
                in_place: false,
                follow: false,
                marks: Vec::new(),
                top: 1,
                lower_top: None,
            });
        }
    }
    session
}

/// Where the app keeps it, if it does.
pub fn session_path(options: &Options, home: Option<&Path>) -> Option<PathBuf> {
    let generated = matches!(options.start, Start::Generated { .. });
    if !options.session || generated || options.bench.is_some() {
        return None;
    }
    Some(home?.join("Library/Application Support/skylog/session.json"))
}

/// The session that was read, if there was one, for the first window that
/// asks. That one keeps its session from then on. `None` for all others, and
/// if none is kept.
pub(crate) fn take(cx: &mut App) -> Option<Option<Session>> {
    if !cx.has_global::<Keeping>() {
        return None;
    }
    cx.global_mut::<Keeping>().read.take()
}

/// The session is that of this window from now on.
pub(crate) fn set_main(main: WeakEntity<MainView>, cx: &mut App) {
    cx.global_mut::<Keeping>().main = Some(main);
}

/// A session on its way to the file.
#[derive(Clone)]
pub(crate) struct Save {
    file: Arc<Mutex<KeptFile>>,
    version: u64,
    /// Without the stamps of the files.
    session: Session,
}

/// Has the file get `session` once this has run in the background, or else
/// when the app quits.
pub(crate) fn save(session: Session, cx: &mut App) -> Save {
    let keeping = cx.global_mut::<Keeping>();
    keeping.version += 1;
    let save = Save {
        file: keeping.file.clone(),
        version: keeping.version,
        session,
    };
    keeping.unsaved = Some(save.clone());
    save
}

/// The file has the save of this version. One that failed is tried again when
/// the app quits.
pub(crate) fn saved(version: u64, cx: &mut App) {
    cx.global_mut::<Keeping>()
        .unsaved
        .take_if(|save| save.version == version);
}

impl Save {
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Stamps the files and writes the session. Tells whether the file has it
    /// now. The user is not told if it fails: the app works as without a
    /// session.
    pub fn run(mut self) -> bool {
        let mut before = None;
        for tab in &mut self.session.tabs {
            tab.stamp = stamp(Path::new(&tab.path)).unwrap_or_else(|_| {
                let before = before.get_or_insert_with(|| stamps_in(&self.file));
                before.remove(&tab.path).unwrap_or(NO_STAMP)
            });
        }
        lock(&self.file)
            .write(self.version, &to_json(&self.session))
            .is_ok()
    }
}

/// The stamps in the file, by the paths of the tabs. A log that cannot be read
/// now may be back later as it was, and then its marks still hold.
fn stamps_in(file: &Mutex<KeptFile>) -> HashMap<String, Stamp> {
    let path = lock(file).path().to_owned();
    let tabs = read(&path).map(|session| session.tabs).unwrap_or_default();
    tabs.into_iter().map(|tab| (tab.path, tab.stamp)).collect()
}

/// The session in the file at `path`. A file that cannot be read is as none.
fn read(path: &Path) -> Option<Session> {
    from_json(&fs::read_to_string(path).ok()?).ok()
}
