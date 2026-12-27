//! The core of Toolup: the catalog of tools and the npm package a newer one arrives in, the
//! scan of what a machine has installed and what is wrong with it, the update check, the tasks
//! that install, update and uninstall, the install of official binaries, the history of those
//! tasks, the user's rules about updates, the user's own list of tools, opening a tool, and the
//! user's settings. What is installed beside the catalog's tools has a module of its own. The
//! interface is a separate program that calls this crate.

pub mod account_path;
pub mod catalog;
pub mod delivery;
pub mod diagnose;
pub mod direct;
pub mod history;
pub mod latest;
pub mod machine;
pub mod manifest;
pub mod open;
pub mod outside;
mod process;
pub mod rules;
pub mod scan;
pub mod scoop;
pub mod settings;
pub mod shell;
mod sources;
pub mod stamp;
mod store;
pub mod tasks;
pub mod version;
pub mod vite_plus;
pub mod winget;

pub use catalog::{Catalog, Platform, SourceKind};
pub use machine::Machine;
pub use scan::{Report, scan};
pub use settings::Settings;
pub use tasks::Tasks;
