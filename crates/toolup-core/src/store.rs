//! Writing the files Toolup keeps in its data directory.

use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

static WRITES: AtomicU32 = AtomicU32::new(0);

/// A number no other write of this process has.
pub(crate) fn next() -> u32 {
    WRITES.fetch_add(1, Ordering::Relaxed)
}

/// Writes `text` to `path` in one step, and makes the directory when it is missing. A reader
/// sees the file as it was or as it is now, and never a part of it.
pub(crate) fn save(path: &Path, text: &str) -> std::io::Result<()> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(std::io::Error::other("the path names no file"));
    };
    std::fs::create_dir_all(dir)?;
    let name = name.to_string_lossy();
    let draft = dir.join(format!(".{name}.{}.{}.tmp", std::process::id(), next()));
    std::fs::write(&draft, text)?;
    std::fs::rename(&draft, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&draft);
    })
}
