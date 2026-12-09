//! The core of Toolup: the catalog of tools, and the scan of what a machine has installed.
//!
//! The desktop app and the terminal app call this crate, and so will the command line.

pub mod catalog;
pub mod machine;
mod process;
pub mod scan;
mod sources;
pub mod version;

pub use catalog::{Catalog, Platform, SourceKind};
pub use machine::Machine;
pub use scan::{Report, scan};
