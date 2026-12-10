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
    write(path, text.as_bytes(), false)
}

/// `save` for a file that is not text.
pub(crate) fn save_bytes(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    write(path, bytes, false)
}

/// `save` for a file that may hold a password: on Unix only its owner can read it, from its
/// first byte on. On Windows a file in the user's profile is the user's already.
pub(crate) fn save_private(path: &Path, text: &str) -> std::io::Result<()> {
    write(path, text.as_bytes(), true)
}

fn write(path: &Path, bytes: &[u8], private: bool) -> std::io::Result<()> {
    use std::io::Write;
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(std::io::Error::other("the path names no file"));
    };
    std::fs::create_dir_all(dir)?;
    let name = name.to_string_lossy();
    let draft = dir.join(format!(".{name}.{}.{}.tmp", std::process::id(), next()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if private {
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    }
    #[cfg(not(unix))]
    let _ = private;
    let written = options
        .open(&draft)
        .and_then(|mut file| file.write_all(bytes))
        .and_then(|()| std::fs::rename(&draft, path));
    written.inspect_err(|_| {
        let _ = std::fs::remove_file(&draft);
    })
}
