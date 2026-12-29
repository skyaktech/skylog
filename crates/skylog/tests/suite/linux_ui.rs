//! What the tests of spec M9-2 share with those before it.

/// How high the row at the top of a window is that the desktop gives a title
/// bar, in pixels: the menus on Linux. Everything else is below it. AC-2.
pub const ROW: f32 = if cfg!(target_os = "linux") { 34. } else { 0. };
