//! Everything skylog does that needs no window: reading lines, drawing them
//! in columns, filtering them, searching them, marking them, the rules that
//! color them, scroll math, and the ticks on a scrollbar.

pub mod columns;
pub mod file;
pub mod filter;
pub mod marks;
pub mod rules;
pub mod scroll;
pub mod search;
pub mod selection;
pub mod source;
pub mod ticks;
