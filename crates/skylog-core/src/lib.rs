//! Everything skylog does that needs no window: reading lines, drawing them
//! in columns, filtering them, searching them, marking them, the rules that
//! color them, scroll math, the ticks on a scrollbar, the session as text, and
//! handing files to a skylog that runs already.

pub mod columns;
pub mod file;
pub mod filter;
pub mod instance;
mod json;
pub mod marks;
pub mod rules;
pub mod scroll;
pub mod search;
pub mod selection;
pub mod session;
pub mod source;
pub mod ticks;
