//! How many files the app may have open at once.

use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};

/// `OPEN_MAX` of macOS, which takes no more, nor "no limit".
const MOST: u64 = 10_240;

/// Lets this process have as many files open as the system allows it. macOS
/// starts an app with a limit of 256, and a file that is watched takes six:
/// with 42 tabs nothing more can be opened, not even the file of the session.
pub(crate) fn allow_many() {
    let Rlimit { current, maximum } = getrlimit(Resource::Nofile);
    let most = maximum.map_or(MOST, |maximum| maximum.min(MOST));
    if current.is_some_and(|current| current < most) {
        let raised = Rlimit {
            current: Some(most),
            maximum,
        };
        // Without it the app works as before, with fewer tabs.
        let _ = setrlimit(Resource::Nofile, raised);
    }
}
