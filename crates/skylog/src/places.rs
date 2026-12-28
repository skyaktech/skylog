//! Where the app keeps its files on each system.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

/// A system the app keeps its files on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    MacOs,
    Linux,
}

impl Os {
    /// The one this was built for.
    pub const HERE: Os = if cfg!(target_os = "macos") {
        Os::MacOs
    } else {
        Os::Linux
    };
}

/// The folder for what the user has set.
pub(crate) fn config_folder(os: Os, var: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    folder(os, "XDG_CONFIG_HOME", ".config", var)
}

/// The folder for what the app remembers by itself.
pub(crate) fn state_folder(os: Os, var: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    folder(os, "XDG_STATE_HOME", ".local/state", var)
}

/// The folder that `xdg` names on Linux, or `usual` in the home folder.
/// macOS has one for both.
fn folder(
    os: Os,
    xdg: &str,
    usual: &str,
    var: &dyn Fn(&str) -> Option<OsString>,
) -> Option<PathBuf> {
    let in_home = |folder: &str| {
        let home = var("HOME").filter(|home| !home.is_empty())?;
        Some(Path::new(&home).join(folder))
    };
    let base = match os {
        Os::MacOs => in_home("Library/Application Support"),
        // The XDG specification ignores a path that is not absolute.
        Os::Linux => var(xdg)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| in_home(usual)),
    };
    Some(base?.join("skylog"))
}
