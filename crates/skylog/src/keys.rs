//! Keys on the key of the system: Cmd on macOS, Ctrl on Linux.

use gpui_kit::{Action, App, KeyBinding, KeyBindingContextPredicate};

/// As [`KeyBinding::new`], which does not know `secondary-`, the key of the
/// system.
pub(crate) fn system_key(
    keys: &str,
    action: impl Action,
    context: Option<&str>,
    cx: &App,
) -> KeyBinding {
    let context = context.map(|context| {
        let context = KeyBindingContextPredicate::parse(context);
        context.expect("a valid context").into()
    });
    KeyBinding::load(keys, Box::new(action), context, false, None, cx).expect("a valid key")
}
