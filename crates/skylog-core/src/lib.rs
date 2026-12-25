//! Everything skylog does that needs no window: reading lines, drawing them
//! in columns, filtering them, searching them, marking them, and scroll math.

pub mod columns;
pub mod file;
pub mod filter;
pub mod marks;
pub mod scroll;
pub mod search;
pub mod selection;
pub mod source;
