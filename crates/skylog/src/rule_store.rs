//! The rules of the highlighters, one list for the whole app, and the file
//! they are kept in. The file is read once, and written in the background
//! after each change.

use std::{
    ffi::OsString,
    fs,
    io::{self, Write as _},
    mem,
    path::PathBuf,
    rc::Rc,
    sync::Arc,
};

use gpui_kit::{App, AppContext as _, Global, SharedString, Subscription, Task, Window};
use skylog_core::{
    filter::Pattern,
    rules::{MAX_RULES, Rule, from_json, to_json},
};

use crate::{
    filter_bar::pattern,
    highlighters,
    kept_file::{KeptFile, When, run_last},
    log_view::{Highlight, RuleColors},
    main_view::alert,
    places::{self, Os},
};

const CANNOT_READ: &str = "Cannot read the highlighters";
const CANNOT_SAVE: &str = "Cannot save the highlighters";
/// The opacity of what a rule matches, and of the line behind it if the rule
/// has `Whole line`.
const MATCH_OPACITY: f32 = 0.35;
const LINE_OPACITY: f32 = 0.18;

/// The rules of the app.
#[derive(Default)]
pub(crate) struct Rules {
    rules: Vec<Rule>,
    /// Of each rule, or why it cannot be used.
    patterns: Vec<Result<Pattern, SharedString>>,
    /// What the rules that count color.
    colors: Rc<RuleColors>,
}

impl Global for Rules {}

impl Rules {
    fn new(rules: Vec<Rule>, earlier: &Self) -> Self {
        let looks_for = |rule: &Rule| (rule.text.clone(), rule.regex, rule.match_case);
        let patterns: Vec<_> = rules
            .iter()
            .map(|rule| {
                // To build one takes time, and most stay as they are.
                let same = earlier
                    .rules
                    .iter()
                    .position(|other| looks_for(other) == looks_for(rule));
                match same {
                    Some(n) => earlier.patterns[n].clone(),
                    None => pattern(&rule.text, rule.regex, rule.match_case),
                }
            })
            .collect();
        let mut colors = RuleColors::default();
        for (rule, pattern) in rules.iter().zip(&patterns) {
            let (true, Ok(pattern)) = (rule.on, pattern) else {
                continue;
            };
            let (list, opacity) = if rule.whole_line {
                (&mut colors.lines, LINE_OPACITY)
            } else {
                (&mut colors.matches, MATCH_OPACITY)
            };
            list.push(Highlight {
                pattern: pattern.clone(),
                color: highlighters::color(rule.color).opacity(opacity),
            });
        }
        Self {
            rules,
            patterns,
            colors: Rc::new(colors),
        }
    }

    pub fn list(&self) -> &[Rule] {
        &self.rules
    }

    /// Why the pattern of rule `n` cannot be used.
    pub fn error(&self, n: usize) -> Option<&SharedString> {
        self.patterns.get(n)?.as_ref().err()
    }

    /// What the rules color. Another `Rc` whenever they change.
    pub fn colors(&self) -> &Rc<RuleColors> {
        &self.colors
    }
}

/// Where the rules are kept.
struct Keeping {
    file: Arc<KeptFile>,
    /// How often the rules changed.
    version: u64,
    /// While the file has yet to get the rules.
    saving: Option<Task<()>>,
    /// Whether the last save failed. That was told.
    failed: bool,
    /// What the next window that opens tells: title and text.
    untold: Option<(&'static str, String)>,
    _quit: Subscription,
}

impl Global for Keeping {}

/// The rules of the app, in their order.
pub fn rules(cx: &App) -> Vec<Rule> {
    cx.try_global::<Rules>()
        .map_or_else(Vec::new, |rules| rules.rules.clone())
}

/// Makes the rules of the app, none at first. No change, so nothing is saved.
pub(crate) fn init(cx: &mut App) {
    cx.default_global::<Rules>();
}

/// Puts `rules` in place of the rules, as a change by the user: every
/// window shows them, and they are saved. Of more than 32, the first 32.
pub fn set_rules(rules: Vec<Rule>, cx: &mut App) {
    show(rules, cx);
    save(cx);
}

fn show(mut rules: Vec<Rule>, cx: &mut App) {
    rules.truncate(MAX_RULES);
    let earlier = mem::take(cx.default_global::<Rules>());
    cx.set_global(Rules::new(rules, &earlier));
}

/// Reads the rules from the file at `path`, and saves them there from now on.
pub fn keep_highlighters(path: PathBuf, cx: &mut App) {
    let read = match fs::read_to_string(&path) {
        Ok(text) => from_json(&text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error.to_string()),
    };
    let (rules, untold) = match read {
        Ok(rules) => (rules, None),
        Err(reason) => {
            let text = format!("{}: {reason}", path.display());
            (Vec::new(), Some((CANNOT_READ, text)))
        }
    };
    show(rules, cx);
    let quit = cx.on_app_quit(|cx| {
        // What is not in the file yet, or only on its way there. A save that
        // failed is tried again: the file may be back in reach.
        let keeping = cx.global::<Keeping>();
        let is_unsaved = keeping.saving.is_some() || keeping.failed;
        let last = next_save(cx).filter(|_| is_unsaved);
        if let Some(last) = last
            && let Some(Err(error)) = run_last(move || last.run(When::Quitting))
        {
            let _ = writeln!(
                io::stderr(),
                "skylog: cannot save the highlighters: {error}"
            );
        }
        Task::ready(())
    });
    cx.set_global(Keeping {
        file: Arc::new(KeptFile::new(path)),
        version: 0,
        saving: None,
        failed: false,
        untold,
        _quit: quit,
    });
}

/// Where the app keeps them. `var` gives the value of a variable of the
/// environment, or `None`.
pub fn highlighters_path(os: Os, var: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    Some(places::config_folder(os, var)?.join("highlighters.json"))
}

/// Shows in a window that just opened what could not be told before.
pub(crate) fn tell_untold(window: &mut Window, cx: &mut App) {
    if cx.has_global::<Keeping>()
        && let Some((title, text)) = cx.global_mut::<Keeping>().untold.take()
    {
        alert(title.into(), text, window, cx);
    }
}

/// Has the file get the rules, after a change. Without a file, nothing.
fn save(cx: &mut App) {
    if !cx.has_global::<Keeping>() {
        return;
    }
    let keeping = cx.global_mut::<Keeping>();
    keeping.version += 1;
    if keeping.saving.is_some() {
        // The task that runs goes on with this change.
        return;
    }
    let task = cx.spawn(async move |cx| {
        while let Some(next) = cx.update(|cx| next_save(cx)) {
            let version = next.version;
            let result = cx
                .background_spawn(async move { next.run(When::Running) })
                .await;
            if cx.update(|cx| saved(version, result, cx)) {
                return;
            }
        }
    });
    cx.global_mut::<Keeping>().saving = Some(task);
}

/// Takes the outcome of a save. Tells whether the rules did not change
/// since it began.
fn saved(version: u64, result: io::Result<()>, cx: &mut App) -> bool {
    let keeping = cx.global_mut::<Keeping>();
    let is_last = keeping.version == version;
    if is_last {
        keeping.saving = None;
    }
    let failed_before = mem::replace(&mut keeping.failed, result.is_err());
    if let Err(error) = result
        && !failed_before
    {
        let path = keeping.file.path().display().to_string();
        tell_cannot_save(format!("{path}: {error}"), cx);
    }
    is_last
}

/// Tells it in the window in front, or in any other.
fn tell_cannot_save(text: String, cx: &mut App) {
    let windows = cx.active_window().into_iter().chain(cx.windows());
    for window in windows.collect::<Vec<_>>() {
        let text = text.clone();
        let told = window.update(cx, |_, window, cx| {
            alert(CANNOT_SAVE.into(), text, window, cx);
        });
        if told.is_ok() {
            return;
        }
    }
    cx.global_mut::<Keeping>().untold = Some((CANNOT_SAVE, text));
}

/// The rules as they are now, on their way to the file.
struct Save {
    file: Arc<KeptFile>,
    version: u64,
    text: String,
}

/// `None` without a file.
fn next_save(cx: &App) -> Option<Save> {
    let keeping = cx.try_global::<Keeping>()?;
    Some(Save {
        file: keeping.file.clone(),
        version: keeping.version,
        text: to_json(cx.global::<Rules>().list()),
    })
}

impl Save {
    fn run(self, when: When) -> io::Result<()> {
        self.file.write(self.version, &self.text, when)
    }
}
