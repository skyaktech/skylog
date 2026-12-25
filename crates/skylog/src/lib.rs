//! The skylog app. `main.rs` only parses arguments and calls [`app::run`].

pub mod app;
pub mod args;
pub mod bench;
pub mod filter_bar;
pub mod find_bar;
pub mod go_to_line;
pub mod highlighters;
pub mod log_view;
pub mod main_view;
mod news;
mod rule_store;
pub mod status;
