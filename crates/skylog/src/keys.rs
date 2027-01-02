//! Keys on the key of the system: Cmd on macOS, Ctrl on Linux.

use gpui_kit::{
    Action, App, KeyBinding, KeyBindingContextPredicate, KeystrokeEvent, component::input,
};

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

/// A field that checks the selection itself before `Cut`.
pub(crate) const CUT_CONTEXT: &str = "CheckedCut";

/// Whether the keystroke observer should count a copy in a text field.
pub(crate) fn copies_in_a_field(event: &KeystrokeEvent) -> bool {
    let action = event.action.as_ref().map(|action| action.as_any());
    action.is_some_and(|action| {
        action.is::<input::Copy>()
            || (action.is::<input::Cut>()
                && !event.context_stack.iter().any(|c| c.contains(CUT_CONTEXT)))
    })
}
