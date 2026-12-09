//! Prototype of Toolup's direct install: resolve the latest release without the GitHub API,
//! download the official asset, verify its SHA-256, place it and record it.
//!
//! Layout under `--root`:
//!   bin/<name>                         symlink into the data directory (a copy on Windows)
//!   data/tools/<tool>/<version>/...    the extracted release
//!   data/installed.json                what this prototype installed
//!   data/tmp/                          downloads and staging

use std::{
    cell::Cell,
    collections::BTreeMap,
    fmt::Write as _,
    fs,
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ureq::ResponseExt;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const RECIPES: &str = include_str!("../recipes.json");

#[derive(Deserialize)]
struct Recipe {
    repo: String,
    /// The release tag for a version, such as `jq-{version}`.
    tag: String,
    bin: String,
    checksum: Checksum,
    assets: BTreeMap<String, Asset>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
enum Checksum {
    /// One checksum file per asset, such as `{asset}.sha256`.
    Sidecar { file: String },
    /// One file listing every asset of the release, such as `sha256sum.txt`.
    SumsFile { file: String },
}

#[derive(Deserialize)]
struct Asset {
    file: String,
    format: Format,
    /// Leading path components to drop from archive entries.
    #[serde(default)]
    strip: usize,
    /// The executable inside the extracted tree; the recipe's `bin` when absent.
    #[serde(default)]
    path: Option<String>,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "kebab-case")]
enum Format {
    TarGz,
    Binary,
}

#[derive(Serialize, Deserialize, Clone)]
struct Installed {
    version: String,
    target: String,
    url: String,
    sha256: String,
    checksum_source: String,
    /// Relative to the data directory.
    dir: String,
    /// Relative to the root.
    link: String,
    installed_at: u64,
}

struct Http {
    agent: ureq::Agent,
    requests: Cell<u32>,
}

impl Http {
    fn new() -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(180)))
            .user_agent("toolup-proto-direct-install/0.0.0")
            .build()
            .into();
        Self { agent, requests: Cell::new(0) }
    }

    fn count(&self) {
        self.requests.set(self.requests.get() + 1);
    }

    /// The latest release's tag, read from where `releases/latest` redirects to. This is a
    /// plain web request: it does not use the GitHub API or its rate limit.
    fn latest_tag(&self, repo: &str) -> Result<String> {
        let url = format!("https://github.com/{repo}/releases/latest");
        let response = self.agent.head(&url).call()?;
        self.count();
        let landed = response.get_uri().to_string();
        match landed.split_once("/releases/tag/") {
            Some((_, tag)) if !tag.is_empty() => Ok(tag.to_string()),
            _ => Err(format!("{repo}: no latest release (landed on {landed})").into()),
        }
    }

    fn text(&self, url: &str) -> Result<String> {
        let mut response = self.agent.get(url).call()?;
        self.count();
        Ok(response.body_mut().read_to_string()?)
    }

    /// Downloads `url` to `to`, returning its size and SHA-256 (hashed while streaming).
    fn download(&self, url: &str, to: &Path) -> Result<(u64, String)> {
        let mut response = self.agent.get(url).call()?;
        self.count();
        let mut reader = response.body_mut().as_reader();
        let mut file = fs::File::create(to)?;
        let mut hasher = Sha256::new();
        let mut buffer = vec![0u8; 64 * 1024];
        let mut size = 0u64;
        loop {
            let read = reader.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
            file.write_all(&buffer[..read])?;
            size += read as u64;
        }
        file.sync_all()?;
        Ok((size, hex(&hasher.finalize())))
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(out, "{byte:02x}").unwrap();
    }
    out
}

fn expand(template: &str, version: &str, asset: &str) -> String {
    template.replace("{version}", version).replace("{asset}", asset)
}

/// The version a tag names, by the recipe's tag template (`jq-{version}` and `jq-1.8.2`).
fn version_from_tag(template: &str, tag: &str) -> Option<String> {
    let (prefix, suffix) = template.split_once("{version}")?;
    let version = tag.strip_prefix(prefix)?.strip_suffix(suffix)?;
    (!version.is_empty()).then(|| version.to_string())
}

/// The SHA-256 a checksum file gives for `asset`. Lines are `<hex>  <name>` (a `*` before the
/// name marks binary mode); a sidecar may hold the hash alone.
fn parse_sums(text: &str, asset: &str, sidecar: bool) -> Option<String> {
    let is_hash = |s: &str| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit());
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next().filter(|hash| is_hash(hash)) else {
            continue;
        };
        match parts.next() {
            Some(name) if name.trim_start_matches('*') == asset => {
                return Some(hash.to_ascii_lowercase());
            }
            None if sidecar => return Some(hash.to_ascii_lowercase()),
            _ => {}
        }
    }
    None
}

/// Where an archive entry lands under `dest`, or `None` for an entry to skip: one consumed by
/// `strip`, or one that would leave `dest`.
fn entry_destination(dest: &Path, entry: &Path, strip: usize) -> Option<PathBuf> {
    let mut out = dest.to_path_buf();
    let mut kept = 0;
    for (index, component) in entry.components().enumerate() {
        match component {
            Component::Normal(part) => {
                if index >= strip {
                    out.push(part);
                    kept += 1;
                }
            }
            Component::CurDir => {}
            _ => return None,
        }
    }
    (kept > 0).then_some(out)
}

fn extract_tar_gz(archive: &Path, dest: &Path, strip: usize) -> Result<usize> {
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(fs::File::open(archive)?));
    let mut files = 0;
    for entry in tar.entries()? {
        let mut entry = entry?;
        let kind = entry.header().entry_type();
        if !(kind.is_file() || kind.is_dir()) {
            // Links could point outside the tool's directory; the releases used here have none.
            return Err(format!("unsupported archive entry type {kind:?}").into());
        }
        let path = entry.path()?.into_owned();
        let Some(target) = entry_destination(dest, &path, strip) else {
            if path.components().any(|c| !matches!(c, Component::Normal(_) | Component::CurDir)) {
                return Err(format!("archive entry leaves the directory: {}", path.display()).into());
            }
            continue;
        };
        if kind.is_dir() {
            fs::create_dir_all(&target)?;
        } else {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            entry.unpack(&target)?;
            files += 1;
        }
    }
    Ok(files)
}

#[cfg(unix)]
fn make_executable(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

/// Points `link` at `target` in one step: a reader sees the old link or the new one.
#[cfg(unix)]
fn replace_link(link: &Path, target: &Path) -> std::io::Result<()> {
    let staged = link.with_file_name(format!(
        ".{}.toolup-new",
        link.file_name().unwrap().to_string_lossy()
    ));
    let _ = fs::remove_file(&staged);
    std::os::unix::fs::symlink(target, &staged)?;
    fs::rename(&staged, link)
}

#[cfg(not(unix))]
fn replace_link(link: &Path, target: &Path) -> std::io::Result<()> {
    // Windows: a copy, since symlinks need a privilege most accounts lack.
    let source = link.parent().unwrap().join(target);
    fs::copy(source, link).map(|_| ())
}

fn host_target() -> String {
    let os = match std::env::consts::OS {
        "macos" => "macos",
        "linux" => "linux",
        "windows" => "windows",
        other => other,
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    };
    format!("{os}-{arch}")
}

/// The C library of a Linux host: musl when its loader is installed, else glibc.
fn host_libc() -> &'static str {
    if std::env::consts::OS != "linux" {
        return "n/a";
    }
    let musl = fs::read_dir("/lib")
        .map(|entries| {
            entries
                .flatten()
                .any(|entry| entry.file_name().to_string_lossy().starts_with("ld-musl-"))
        })
        .unwrap_or(false);
    if musl { "musl" } else { "glibc" }
}

struct Store {
    root: PathBuf,
}

impl Store {
    fn data(&self) -> PathBuf {
        self.root.join("data")
    }

    fn record_path(&self) -> PathBuf {
        self.data().join("installed.json")
    }

    fn read(&self) -> Result<BTreeMap<String, Installed>> {
        match fs::read_to_string(self.record_path()) {
            Ok(text) => Ok(serde_json::from_str(&text)?),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(error) => Err(error.into()),
        }
    }

    fn write(&self, record: &BTreeMap<String, Installed>) -> Result<()> {
        fs::create_dir_all(self.data())?;
        let staged = self.record_path().with_extension("json.new");
        fs::write(&staged, serde_json::to_string_pretty(record)? + "\n")?;
        fs::rename(staged, self.record_path())?;
        Ok(())
    }
}

fn install(
    http: &Http,
    store: &Store,
    tool: &str,
    recipe: &Recipe,
    version: Option<&str>,
    target: &str,
) -> Result<()> {
    let started = Instant::now();
    let asset = recipe
        .assets
        .get(target)
        .ok_or_else(|| format!("{tool}: no direct install for {target}"))?;

    let (version, tag) = match version {
        Some(version) => (version.to_string(), expand(&recipe.tag, version, "")),
        None => {
            let tag = http.latest_tag(&recipe.repo)?;
            let version = version_from_tag(&recipe.tag, &tag)
                .ok_or_else(|| format!("{tool}: tag {tag} does not match {}", recipe.tag))?;
            (version, tag)
        }
    };
    println!("{tool}: version {version} (tag {tag}), target {target}");

    let file = expand(&asset.file, &version, "");
    let base = format!("https://github.com/{}/releases/download/{tag}", recipe.repo);
    let url = format!("{base}/{file}");

    let (sums_file, sidecar) = match &recipe.checksum {
        Checksum::Sidecar { file: template } => (expand(template, &version, &file), true),
        Checksum::SumsFile { file: template } => (expand(template, &version, &file), false),
    };
    let sums_url = format!("{base}/{sums_file}");
    let expected = parse_sums(&http.text(&sums_url)?, &file, sidecar)
        .ok_or_else(|| format!("{tool}: {sums_file} has no SHA-256 for {file}"))?;

    let tmp = store.data().join("tmp");
    fs::create_dir_all(&tmp)?;
    let download = tmp.join(format!("{file}.part"));
    let (size, actual) = http.download(&url, &download)?;
    if actual != expected {
        fs::remove_file(&download)?;
        return Err(format!("{tool}: SHA-256 mismatch for {file}: expected {expected}, got {actual}").into());
    }
    println!("  downloaded {file} ({size} bytes), SHA-256 matches {sums_file}");

    let staging = tmp.join(format!("{tool}-{version}.staging"));
    if staging.exists() {
        fs::remove_dir_all(&staging)?;
    }
    fs::create_dir_all(&staging)?;
    let bin_path = asset.path.clone().unwrap_or_else(|| recipe.bin.clone());
    match asset.format {
        Format::TarGz => {
            let files = extract_tar_gz(&download, &staging, asset.strip)?;
            println!("  extracted {files} files");
        }
        Format::Binary => {
            fs::copy(&download, staging.join(&bin_path))?;
        }
    }
    fs::remove_file(&download)?;
    let executable = staging.join(&bin_path);
    if !executable.is_file() {
        return Err(format!("{tool}: {bin_path} is not in the release").into());
    }
    make_executable(&executable)?;

    let relative_dir = format!("tools/{tool}/{version}");
    let dir = store.data().join(&relative_dir);
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::create_dir_all(dir.parent().unwrap())?;
    fs::rename(&staging, &dir)?;

    let bin_dir = store.root.join("bin");
    fs::create_dir_all(&bin_dir)?;
    let link = bin_dir.join(&recipe.bin);
    let link_target = Path::new("..").join("data").join(&relative_dir).join(&bin_path);
    replace_link(&link, &link_target)?;
    println!("  bin/{} -> {}", recipe.bin, link_target.display());

    let mut record = store.read()?;
    let previous = record.insert(
        tool.to_string(),
        Installed {
            version: version.clone(),
            target: target.to_string(),
            url,
            sha256: actual,
            checksum_source: sums_url,
            dir: relative_dir.clone(),
            link: format!("bin/{}", recipe.bin),
            installed_at: SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
        },
    );
    store.write(&record)?;
    if let Some(previous) = previous.filter(|previous| previous.dir != relative_dir) {
        fs::remove_dir_all(store.data().join(&previous.dir))?;
        println!("  removed previous version {}", previous.version);
    }
    println!("  done in {:.1}s", started.elapsed().as_secs_f32());
    Ok(())
}

fn uninstall(store: &Store, tool: &str) -> Result<()> {
    let mut record = store.read()?;
    let installed = record
        .remove(tool)
        .ok_or_else(|| format!("{tool}: not installed by this prototype"))?;
    let link = store.root.join(&installed.link);
    if fs::symlink_metadata(&link).is_ok() {
        fs::remove_file(&link)?;
    }
    let tool_dir = store.data().join("tools").join(tool);
    if tool_dir.exists() {
        fs::remove_dir_all(&tool_dir)?;
    }
    store.write(&record)?;
    println!("{tool}: removed {} and {}", installed.link, tool_dir.display());
    Ok(())
}

fn run() -> Result<()> {
    let recipes: BTreeMap<String, Recipe> = serde_json::from_str(RECIPES)?;
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_default();
    let mut positional = Vec::new();
    let mut root = None;
    let mut target = host_target();
    let mut version = None;
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().ok_or_else(|| format!("{name} needs a value"));
        match arg.as_str() {
            "--root" => root = Some(PathBuf::from(value("--root")?)),
            "--target" => target = value("--target")?,
            "--version" => version = Some(value("--version")?),
            _ => positional.push(arg),
        }
    }
    let recipe = |tool: &str| {
        recipes
            .get(tool)
            .ok_or_else(|| format!("{tool}: no recipe (have: {})", recipes.keys().cloned().collect::<Vec<_>>().join(", ")))
    };
    let store = || -> Result<Store> { Ok(Store { root: root.clone().ok_or("--root <DIR> is required")? }) };
    let http = Http::new();

    match command.as_str() {
        "host" => println!("target {} libc {}", host_target(), host_libc()),
        "latest" => {
            for tool in &positional {
                let recipe = recipe(tool)?;
                let tag = http.latest_tag(&recipe.repo)?;
                let version = version_from_tag(&recipe.tag, &tag).unwrap_or_else(|| "?".into());
                println!("{tool}: {version} (tag {tag})");
            }
        }
        "install" => {
            let store = store()?;
            for tool in &positional {
                install(&http, &store, tool, recipe(tool)?, version.as_deref(), &target)?;
            }
        }
        "uninstall" => {
            let store = store()?;
            for tool in &positional {
                uninstall(&store, tool)?;
            }
        }
        "list" => {
            for (tool, installed) in store()?.read()? {
                println!("{tool} {} {} sha256={}", installed.version, installed.target, installed.sha256);
            }
        }
        _ => {
            eprintln!("usage: host | latest <tool>... | install <tool>... --root <DIR> [--target <os-arch>] [--version <V>] | uninstall <tool>... --root <DIR> | list --root <DIR>");
            std::process::exit(2);
        }
    }
    if http.requests.get() > 0 {
        println!("http requests: {} (GitHub API calls: 0)", http.requests.get());
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "374f1886be881e8e8683d7107278f7af1b6017fda75eb97de71f5783f42b0110";

    #[test]
    fn reads_version_from_tag() {
        assert_eq!(version_from_tag("{version}", "16.0.0").as_deref(), Some("16.0.0"));
        assert_eq!(version_from_tag("jq-{version}", "jq-1.8.2").as_deref(), Some("1.8.2"));
        assert_eq!(version_from_tag("v{version}", "1.8.2"), None);
        assert_eq!(version_from_tag("jq-{version}", "jq-"), None);
    }

    #[test]
    fn reads_checksums() {
        let sums = format!("{HASH}  a.tar.gz\n{}  *b.tar.gz\n", "0".repeat(64));
        assert_eq!(parse_sums(&sums, "a.tar.gz", false).as_deref(), Some(HASH));
        assert_eq!(parse_sums(&sums, "b.tar.gz", false), Some("0".repeat(64)));
        assert_eq!(parse_sums(&sums, "c.tar.gz", false), None);
        // A sidecar may hold the hash alone; a sums file may not.
        assert_eq!(parse_sums(HASH, "a.tar.gz", true).as_deref(), Some(HASH));
        assert_eq!(parse_sums(HASH, "a.tar.gz", false), None);
        // A sidecar that names another file does not match.
        assert_eq!(parse_sums(&format!("{HASH}  other"), "a.tar.gz", true), None);
        assert_eq!(parse_sums("not a hash  a.tar.gz", "a.tar.gz", true), None);
    }

    #[test]
    fn keeps_archive_entries_inside() {
        let dest = Path::new("/d");
        assert_eq!(entry_destination(dest, Path::new("top/rg"), 1), Some(PathBuf::from("/d/rg")));
        assert_eq!(entry_destination(dest, Path::new("top/doc/rg.1"), 1), Some(PathBuf::from("/d/doc/rg.1")));
        assert_eq!(entry_destination(dest, Path::new("./rg"), 0), Some(PathBuf::from("/d/rg")));
        assert_eq!(entry_destination(dest, Path::new("top"), 1), None);
        assert_eq!(entry_destination(dest, Path::new("top/../../etc/passwd"), 1), None);
        assert_eq!(entry_destination(dest, Path::new("/etc/passwd"), 0), None);
    }
}
