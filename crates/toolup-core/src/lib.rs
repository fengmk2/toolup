//! The core of Toolup: the catalog of tools, the scan of what a machine has installed, the
//! update check, the tasks that install, update and uninstall, the install of official binaries,
//! the history of those tasks, and the user's rules about updates. The interface is a separate
//! program that calls this crate.

pub mod catalog;
pub mod direct;
pub mod history;
pub mod latest;
pub mod machine;
mod process;
pub mod rules;
pub mod scan;
pub mod shell;
mod sources;
mod store;
pub mod tasks;
pub mod version;

pub use catalog::{Catalog, Platform, SourceKind};
pub use machine::Machine;
pub use scan::{Report, scan};
pub use tasks::Tasks;
