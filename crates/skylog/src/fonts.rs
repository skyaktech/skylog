//! The fonts that come with Skylog on Linux, for a system that lacks those that
//! gpui and gpui-kit ask for: gpui panics if it finds none.

use gpui_kit::App;

/// The families that come with Skylog on Linux.
pub const OWN_UI_FONT: &str = "DejaVu Sans";
pub const OWN_LOG_FONT: &str = "DejaVu Sans Mono";

/// Those that gpui falls back to.
const UI_FONTS: [&str; 10] = [
    "IBM Plex Sans",
    "Lilex",
    "Helvetica",
    "Segoe UI",
    "Ubuntu",
    "Adwaita Sans",
    "Cantarell",
    "Noto Sans",
    OWN_UI_FONT,
    "Arial",
];

/// Those with a fixed width that gpui-kit looks for on Linux.
const LOG_FONTS: [&str; 4] = [
    OWN_LOG_FONT,
    "Noto Sans Mono",
    "Liberation Mono",
    "Ubuntu Mono",
];

/// Whether Skylog loads its `DejaVu Sans`: the system has none of the ten that
/// gpui falls back to. `has` tells whether the system has a family of that name.
pub fn own_ui_font_needed(has: &dyn Fn(&str) -> bool) -> bool {
    !UI_FONTS.into_iter().any(has)
}

/// Whether Skylog loads its `DejaVu Sans Mono`: the system has none of the four
/// with a fixed width. `has` is that of [`own_ui_font_needed`].
pub fn own_log_font_needed(has: &dyn Fn(&str) -> bool) -> bool {
    !LOG_FONTS.into_iter().any(has)
}

/// Loads the fonts that the system lacks.
#[cfg(target_os = "linux")]
pub(crate) fn load_missing(cx: &App) {
    let families = cx.text_system().all_font_names();
    let has = |name: &str| families.iter().any(|family| family == name);
    let mut fonts: Vec<std::borrow::Cow<'static, [u8]>> = Vec::new();
    if own_ui_font_needed(&has) {
        fonts.push(include_bytes!("../../../assets/fonts/DejaVuSans.ttf").into());
    }
    if own_log_font_needed(&has) {
        fonts.push(include_bytes!("../../../assets/fonts/DejaVuSansMono.ttf").into());
    }
    if !fonts.is_empty() {
        let added = cx.text_system().add_fonts(fonts);
        added.expect("the fonts of Skylog are fonts");
    }
}

/// macOS has all that is asked for.
#[cfg(not(target_os = "linux"))]
pub(crate) fn load_missing(_: &App) {}
