//! Embeds the catalog files of `catalog/tools` into the crate: the catalog the app starts with.
//! With them go the catalog's version and the address a newer catalog comes from
//! (`catalog/catalog.toml`), and the root keys the app trusts for one (`catalog/roots.txt`).

use std::fmt::Write as _;
use std::path::PathBuf;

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

    let catalog = dir.join("..");
    for name in ["catalog.toml", "roots.txt"] {
        println!("cargo:rerun-if-changed={}", catalog.join(name).display());
    }
    let read = |name: &str| {
        let path = catalog.join(name);
        std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    };
    let lines = |text: &str| -> Vec<String> {
        let kept = text.lines().map(str::trim);
        kept.filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(str::to_string)
            .collect()
    };
    // Two keys, one per line: the build script reads them without a TOML parser.
    let manifest = lines(&read("catalog.toml"));
    let value = |key: &str| -> Option<&str> {
        manifest
            .iter()
            .find_map(|line| line.strip_prefix(key)?.trim().strip_prefix('='))
            .map(str::trim)
    };
    let version = value("version")
        .and_then(|number| number.parse::<u64>().ok())
        .expect("catalog/catalog.toml: `version` must be a whole number");
    let url = value("url")
        .and_then(|text| text.strip_prefix('"')?.strip_suffix('"'))
        .expect("catalog/catalog.toml: `url` must be a text in double quotes");
    writeln!(code, "pub const VERSION: u64 = {version};").unwrap();
    writeln!(code, "pub const URL: &str = {url:?};").unwrap();
    writeln!(
        code,
        "pub static ROOTS: &[&str] = &{:?};",
        lines(&read("roots.txt"))
    )
    .unwrap();

    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("catalog_files.rs");
    std::fs::write(out, code).unwrap();
}
