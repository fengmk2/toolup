//! Embeds the catalog files of `catalog/tools` into the crate: the catalog the app starts with.
//! With them go the catalog's version, which git gives, and the npm package a newer catalog
//! comes from (`catalog/catalog.toml`).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[allow(dead_code)]
#[path = "src/stamp.rs"]
mod stamp;

fn main() {
    let dir =
        PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../../catalog/tools");
    println!("cargo:rerun-if-changed={}", dir.display());

    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap_or_else(|error| panic!("{}: {error}", dir.display()))
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.ends_with(".toml"))
        .collect();
    names.sort();

    let mut code = String::from("pub static FILES: &[(&str, &str)] = &[\n");
    for name in &names {
        let path = dir.join(name).canonicalize().unwrap();
        writeln!(
            code,
            "    ({name:?}, include_str!({:?})),",
            path.display().to_string()
        )
        .unwrap();
    }
    code.push_str("];\n");

    let manifest = dir.join("../catalog.toml");
    println!("cargo:rerun-if-changed={}", manifest.display());
    let text = std::fs::read_to_string(&manifest)
        .unwrap_or_else(|error| panic!("{}: {error}", manifest.display()));
    // Two keys, one per line: the build script reads them without a TOML parser.
    let value = |key: &str| -> Option<&str> {
        let lines = text.lines().map(str::trim);
        let mut lines = lines.filter(|line| !line.starts_with('#'));
        lines
            .find_map(|line| line.strip_prefix(key)?.trim().strip_prefix('='))
            .map(str::trim)
    };
    let package = value("package")
        .and_then(|text| text.strip_prefix('"')?.strip_suffix('"'))
        .filter(|name| !name.is_empty())
        .expect("catalog/catalog.toml: `package` must be a name in double quotes");
    let published = value("published")
        .and_then(|word| word.parse::<bool>().ok())
        .expect("catalog/catalog.toml: `published` must be true or false");
    writeln!(code, "pub const VERSION: u64 = {};", version(&dir)).unwrap();
    writeln!(code, "pub const PACKAGE: &str = {package:?};").unwrap();
    writeln!(code, "pub const PUBLISHED: bool = {published};").unwrap();

    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("catalog_files.rs");
    std::fs::write(out, code).unwrap();
}

/// The version of the built-in catalog, as a number of `stamp`: the minute of the last commit
/// that changed a tool file. With a tool file changed since, the minute of this build: the
/// catalog is newer than any commit. 0 without git or without its history.
///
/// A commit comes before the publication of its catalog, so this number is lower than the
/// version the same tool files have on npm, and a registry that has them offers them once.
fn version(tools: &Path) -> u64 {
    let git = |args: &[&str]| -> Option<String> {
        let ran = Command::new("git").arg("-C").arg(tools).args(args).output();
        let output = ran.ok().filter(|output| output.status.success())?;
        Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
    };
    // A commit, a checkout and a reset each add a line to this file.
    if let Some(log) = git(&[
        "rev-parse",
        "--path-format=absolute",
        "--git-path",
        "logs/HEAD",
    ]) {
        println!("cargo:rerun-if-changed={log}");
    }
    let Some(changed) = git(&["status", "--porcelain", "--", "."]) else {
        return 0;
    };
    if !changed.is_empty() {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        return now.map_or(0, |now| stamp::number(now.as_secs()));
    }
    let committed = git(&["log", "-1", "--format=%ct", "--", "."]);
    let seconds = committed.and_then(|seconds| seconds.parse::<u64>().ok());
    seconds.map_or(0, stamp::number)
}
