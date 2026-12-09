//! Helpers that lay out a machine in a temporary directory.
#![allow(dead_code)]

use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

/// Writes an executable that prints `output`.
pub fn executable(path: &Path, output: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, format!("#!/bin/sh\ncat <<'END'\n{output}\nEND\n")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

pub fn link(target: &Path, at: &Path) {
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    symlink(target, at).unwrap();
}

pub fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A Homebrew formula in the Cellar, with its executables linked into `bin`.
pub fn formula(brew: &Path, name: &str, keg: &str, bins: &[&str], requested: bool) {
    let dir = brew.join("Cellar").join(name).join(keg);
    write(
        &dir.join("INSTALL_RECEIPT.json"),
        &format!(r#"{{"installed_on_request": {requested}}}"#),
    );
    link(&dir, &brew.join("opt").join(name));
    for bin in bins {
        executable(
            &dir.join("bin").join(bin),
            &format!("{bin} from the Cellar"),
        );
        link(&dir.join("bin").join(bin), &brew.join("bin").join(bin));
    }
}

/// Writes an executable shell script.
pub fn script(path: &Path, body: &str) {
    write(path, &format!("#!/bin/sh\nPATH=/bin:/usr/bin\n{body}\n"));
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}
