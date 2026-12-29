//! The skylog app. `main.rs` only parses arguments and calls [`app::run`].

pub mod app;
pub mod args;
pub mod bench;
pub mod filter_bar;
pub mod find_bar;
mod fonts;
pub mod go_to_line;
pub mod highlighters;
mod instance;
mod kept_file;
mod keys;
pub mod log_view;
pub mod main_view;
mod news;
mod open_files;
mod places;
mod rule_store;
mod session_store;
pub mod status;
