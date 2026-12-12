//! A catalog newer than the one built into the app.
//!
//! The project publishes the catalog as an npm package: the tool files under `tools/`, and the
//! minute of the publication as the version (`stamp`). The app asks an npm registry which
//! version the `latest` tag points at. When that one is newer than the catalog in use, the app
//! downloads the package's file, compares its SHA-512 with the `integrity` the registry gave,
//! and keeps the file in the data directory. Every start compares the kept file with that hash
//! again before reading it.
//!
//! The app holds no key and checks no signature: it trusts the registry it asks, over HTTPS.
//! With the npm mirror of the settings on, npm's own registry still has the say. The mirror
//! hands over the file, and the hash npm's registry gave decides whether the app takes it. The
//! mirror's own answer counts only while npm's registry gives none. A catalog taken that way is
//! compared with npm's registry at the next look that reaches it, and dropped when npm's
//! registry has another.
//!
//! A limit: a registry that keeps answering with the version the app has tells nothing of a
//! newer one. The app then goes on with the catalog it has.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha512};

use crate::catalog::{self, Catalog, SourceKind};
use crate::history;
use crate::latest::Web;
use crate::machine::Machine;
use crate::settings::{NPM, Settings};
use crate::{stamp, store};

/// The name of the package's file in the data directory.
pub const KEPT: &str = "catalog.tgz";
/// What the app remembers beside it.
const STATE: &str = "state.json";

/// Where a tool file is in a package's file: `package/tools/ripgrep.toml`.
const TOOLS: &str = "package/tools/";
/// A catalog of a hundred tools is a few hundred kilobytes.
const LIMIT: u64 = 8 * 1024 * 1024;
/// The most a package's file may unpack to.
const UNPACKED_LIMIT: u64 = 32 * 1024 * 1024;
const DAY: u64 = 24 * 60 * 60;

/// What a build of the app starts from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shipped {
    /// The version of the catalog built into the app, as a number of `stamp`. 0: the build
    /// came from a source without its history, and any published catalog is newer.
    pub version: u64,
    /// The npm package the build asks for a newer catalog. Empty: none.
    pub package: String,
}

impl Shipped {
    /// What this build starts from: the tool files as git last saw them change, and
    /// `catalog/catalog.toml`.
    pub fn builtin() -> Shipped {
        let package = if catalog::PUBLISHED {
            catalog::PACKAGE
        } else {
            ""
        };
        Shipped {
            version: catalog::VERSION,
            package: package.to_string(),
        }
    }

    /// The registries to ask. `None` when the build names no package, so the app works with
    /// its own catalog only.
    pub fn sources(&self, settings: &Settings) -> Option<Sources> {
        if self.package.is_empty() {
            return None;
        }
        let own = settings.catalog.url.trim().trim_end_matches('/');
        let mirror = settings.mirrors.of(SourceKind::Npm);
        Some(match own.is_empty() {
            true => Sources {
                main: NPM.to_string(),
                mirror: mirror.map(str::to_string),
            },
            // The registry the user named is the only one the app asks.
            false => Sources {
                main: own.to_string(),
                mirror: None,
            },
        })
    }
}

/// The registries the app asks, without a slash at the end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sources {
    /// The registry whose answer counts: npm's own, or the one the user named.
    pub main: String,
    /// The mirror the file comes from first. Its answer counts while `main` gives none.
    pub mirror: Option<String>,
}

/// The catalog the app works with.
#[derive(Debug, Clone)]
pub struct Current {
    pub catalog: Arc<Catalog>,
    pub info: Info,
}

/// Which catalog it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Info {
    pub version: u64,
    /// The version of the catalog built into the app. The same as `version`: the app works with
    /// its own.
    pub builtin: u64,
    /// The minute the version names, in seconds since 1970: when the catalog was published.
    /// For the built-in one, when its tool files last changed. `None`: the version names none.
    pub at: Option<u64>,
    /// The registry on whose answer the app took the catalog. `None` for the built-in one.
    pub source: Option<String>,
    /// The files of the catalog this version of the app cannot read. For each, the app works
    /// with the file of that name it was built with, when it has one.
    pub unread: Vec<String>,
}

/// The app's last look for a newer catalog.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Checked {
    /// When, in seconds since 1970. `None`: the app never asked.
    pub at: Option<u64>,
    /// Why it gave nothing. `None`: a registry answered, and what it has checked out.
    pub error: Option<String>,
    /// When the catalog in use arrived.
    pub fetched: Option<u64>,
}

/// What the settings page shows about the catalog.
#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub info: Info,
    /// The registry the app asks. `None`: this build takes no catalog but its own.
    pub address: Option<String>,
    /// The mirror it downloads from first, when the user turned the npm mirror on.
    pub mirror: Option<String>,
    pub checked: Checked,
}

/// Why the app asks for a newer catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// The app started.
    Start,
    /// The app has been running for a while: asks when the last look is a day old.
    Daily,
    /// The user asked: also when the settings turn the app's own looks off.
    Manual,
}

/// How a look for a newer catalog ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The app did not ask: this build takes no other catalog, the user turned the looks off,
    /// or the last one is less than a day old.
    Skipped,
    /// The registry has nothing newer.
    Same,
    /// A newer catalog is in the data directory. `load` reads it.
    Updated,
    /// Why there is none. The app goes on with the catalog it has.
    Failed(String),
}

/// What the app keeps in `state.json`, beside the package's file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct State {
    checked: Checked,
    /// What the package's file in the data directory is.
    kept: Option<Kept>,
    /// The highest version the app took on the answer of the registry that has the say. With
    /// the kept file gone, a registry that went back to an older catalog still offers nothing.
    accepted: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Kept {
    version: String,
    /// `sha512-` and the hash of the file in base64, as the registry gave it.
    integrity: String,
    /// The registry on whose answer the app took the file.
    from: String,
    /// `from` is the mirror, and the registry that has the say has not answered since.
    #[serde(default)]
    unconfirmed: bool,
}

/// What a registry says the newest catalog is.
struct Release {
    version: String,
    number: u64,
    integrity: String,
}

/// Where the package's file and the record of the last look are kept.
pub fn dir(machine: &Machine) -> PathBuf {
    machine.data_dir().join("catalog")
}

/// The time, in seconds since 1970.
pub fn now() -> u64 {
    history::seconds()
}

/// The catalog to work with: the one in the data directory when it checks out and is newer than
/// the built-in one, else the built-in one.
pub fn load(machine: &Machine, shipped: &Shipped) -> Current {
    let dir = dir(machine);
    stored(&dir, shipped, &state(&dir)).unwrap_or_else(|| builtin(shipped))
}

fn builtin(shipped: &Shipped) -> Current {
    Current {
        catalog: Arc::new(Catalog::builtin().clone()),
        info: Info {
            version: shipped.version,
            builtin: shipped.version,
            at: stamp::seconds(shipped.version),
            source: None,
            unread: Vec::new(),
        },
    }
}

fn stored(dir: &Path, shipped: &Shipped, state: &State) -> Option<Current> {
    if shipped.package.is_empty() {
        return None;
    }
    let kept = state.kept.as_ref()?;
    let number = stamp::parse(&kept.version).filter(|number| *number > shipped.version)?;
    let bytes = std::fs::read(dir.join(KEPT)).ok()?;
    if hash(&bytes) != kept.integrity {
        return None;
    }
    let files = unpack(&bytes).ok()?;
    Some(read(&files, number, Some(kept.from.clone()), shipped))
}

/// What the settings page shows about `current`.
pub fn status(machine: &Machine, shipped: &Shipped, current: &Current) -> Status {
    let sources = shipped.sources(&Settings::load(machine));
    Status {
        info: current.info.clone(),
        address: sources.as_ref().map(|sources| sources.main.clone()),
        mirror: sources.and_then(|sources| sources.mirror),
        checked: state(&dir(machine)).checked,
    }
}

/// Asks for a newer catalog, at the time `now`. A package that checks out and is newer than the
/// catalog in use goes to the data directory. The requests go through `web`.
pub fn refresh(machine: &Machine, shipped: &Shipped, web: &dyn Web, ask: Ask, now: u64) -> Outcome {
    let settings = Settings::load(machine);
    let Some(sources) = shipped.sources(&settings) else {
        return Outcome::Skipped;
    };
    let dir = dir(machine);
    let mut state = state(&dir);
    let old = |at: u64| now.saturating_sub(at) >= DAY;
    let wanted = match ask {
        Ask::Manual => true,
        Ask::Start => settings.catalog.auto,
        Ask::Daily => settings.catalog.auto && state.checked.at.is_none_or(old),
    };
    if !wanted {
        return Outcome::Skipped;
    }
    state.checked.at = Some(now);
    let outcome = match take(&dir, shipped, web, &sources, &mut state, now) {
        Ok(true) => {
            state.checked.fetched = Some(now);
            Outcome::Updated
        }
        Ok(false) => Outcome::Same,
        Err(message) => Outcome::Failed(message),
    };
    state.checked.error = match &outcome {
        Outcome::Failed(message) => Some(message.clone()),
        _ => None,
    };
    if let Ok(text) = serde_json::to_string_pretty(&state) {
        // Without the record the app reads no kept file, and the next look fetches it again.
        let _ = store::save(&dir.join(STATE), &text);
    }
    outcome
}

fn state(dir: &Path) -> State {
    let text = std::fs::read_to_string(dir.join(STATE)).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

/// `true`: a newer catalog is in the data directory now, and `state` says which.
fn take(
    dir: &Path,
    shipped: &Shipped,
    web: &dyn Web,
    sources: &Sources,
    state: &mut State,
    now: u64,
) -> Result<bool, String> {
    let package = shipped.package.as_str();
    let (release, from, unconfirmed) = match (latest(web, &sources.main, package), &sources.mirror)
    {
        (Ok(release), _) => (release, &sources.main, false),
        (Err(main), Some(mirror)) => match latest(web, mirror, package) {
            Ok(release) => (release, mirror, true),
            Err(other) => return Err(format!("{main}; {other}")),
        },
        (Err(main), None) => return Err(main),
    };
    // A catalog dated after tomorrow would keep every real one out until that day.
    if release.number > stamp::number(now + DAY) {
        return Err(format!(
            "{from} has catalog {}, which is dated later than today",
            release.version
        ));
    }
    if !unconfirmed && let Some(kept) = state.kept.as_mut().filter(|kept| kept.unconfirmed) {
        // The mirror vouched for the kept catalog, and now the registry that has the say answers.
        let same = kept.version == release.version && kept.integrity == release.integrity;
        if same {
            kept.from.clone_from(from);
            kept.unconfirmed = false;
        } else if stamp::parse(&kept.version).is_none_or(|kept| kept >= release.number) {
            // A mirror copies its registry, so it has no version the registry lacks.
            let _ = std::fs::remove_file(dir.join(KEPT));
            state.kept = None;
        }
    }
    let confirmed = state.kept.iter().filter(|kept| !kept.unconfirmed);
    let confirmed = confirmed.filter_map(|kept| stamp::parse(&kept.version));
    state.accepted = confirmed.fold(state.accepted, u64::max);

    let current =
        stored(dir, shipped, state).map_or(shipped.version, |current| current.info.version);
    if release.number <= current {
        return Ok(false);
    }
    if release.number < state.accepted {
        return Err(format!(
            "{from} has catalog {}, which is older than catalog {} that Toolup took before",
            release.version,
            stamp::version(state.accepted)
        ));
    }

    let name = package.rsplit('/').next().unwrap_or(package);
    let file = format!("{package}/-/{name}-{}.tgz", release.version);
    let mut refusals = Vec::new();
    let mut registries = sources.mirror.iter().chain([&sources.main]);
    let found = registries.find_map(|registry| {
        let url = format!("{registry}/{file}");
        let fetched = fetch(web, &url).and_then(|bytes| match hash(&bytes) == release.integrity {
            true => Ok(bytes),
            false => Err("the file is not the one the registry published".to_string()),
        });
        fetched
            .map_err(|error| refusals.push(format!("{url}: {error}")))
            .ok()
    });
    let Some(bytes) = found else {
        return Err(refusals.join("; "));
    };
    let named = |error: String| format!("{package} {}: {error}", release.version);
    let files = unpack(&bytes).map_err(named)?;
    if read(&files, release.number, None, shipped)
        .catalog
        .tools()
        .is_empty()
    {
        return Err(named(
            "no tool file that this version of Toolup reads".to_string(),
        ));
    }
    let kept = store::save_bytes(&dir.join(KEPT), &bytes);
    kept.map_err(|error| format!("{}: {error}", dir.join(KEPT).display()))?;
    state.kept = Some(Kept {
        version: release.version,
        integrity: release.integrity,
        from: from.clone(),
        unconfirmed,
    });
    if !unconfirmed {
        state.accepted = release.number;
    }
    Ok(true)
}

/// What `registry` says the `latest` tag of `package` points at.
fn latest(web: &dyn Web, registry: &str, package: &str) -> Result<Release, String> {
    let url = format!("{registry}/{package}/latest");
    let told = |why: String| format!("{url}: {why}");
    let text = web.text(&url).map_err(told)?;
    let json: serde_json::Value =
        serde_json::from_str(&text).map_err(|error| told(error.to_string()))?;
    if json["name"].as_str() != Some(package) {
        return Err(told(format!("this is not {package}")));
    }
    let version = json["version"].as_str().unwrap_or_default();
    let number = stamp::parse(version)
        .ok_or_else(|| told(format!("`{version}` is no version of a catalog")))?;
    let integrity = json["dist"]["integrity"].as_str().and_then(sha512);
    let integrity =
        integrity.ok_or_else(|| told("no SHA-512 of the package's file".to_string()))?;
    Ok(Release {
        version: version.to_string(),
        number,
        integrity: integrity.to_string(),
    })
}

/// The SHA-512 entry of an `integrity` text: `sha512-` and the 88 characters of the hash.
fn sha512(integrity: &str) -> Option<&str> {
    let mut entries = integrity.split_ascii_whitespace();
    entries.find(|entry| {
        let sum = entry.strip_prefix("sha512-");
        sum.is_some_and(|sum| sum.len() == 88)
    })
}

/// The `integrity` of a file, as npm writes it.
fn hash(bytes: &[u8]) -> String {
    format!("sha512-{}", base64(Sha512::digest(bytes).as_slice()))
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let mut group = [0u8; 3];
        group[..chunk.len()].copy_from_slice(chunk);
        let group = u32::from_be_bytes([0, group[0], group[1], group[2]]);
        for place in 0..4 {
            // One byte fills two letters, two bytes three: `=` stands for the rest.
            let letter = LETTERS[(group >> (18 - 6 * place) & 63) as usize];
            text.push(if place <= chunk.len() {
                letter as char
            } else {
                '='
            });
        }
    }
    text
}

fn fetch(web: &dyn Web, url: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let read = web.open(url)?.take(LIMIT + 1).read_to_end(&mut bytes);
    read.map_err(|error| error.to_string())?;
    if bytes.len() as u64 > LIMIT {
        return Err(format!("more than {} MiB", LIMIT / 1024 / 1024));
    }
    Ok(bytes)
}

/// The tool files of a package's file, by file name. A package's file is a gzipped tar with
/// everything under `package/`.
fn unpack(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let text = |error: std::io::Error| format!("the package's file does not unpack: {error}");
    // A small file can unpack to any size: the app reads so much of it and no more.
    let mut unpacked = Vec::new();
    let mut unzipped = flate2::read::GzDecoder::new(bytes).take(UNPACKED_LIMIT + 1);
    unzipped.read_to_end(&mut unpacked).map_err(text)?;
    if unpacked.len() as u64 > UNPACKED_LIMIT {
        let limit = UNPACKED_LIMIT / 1024 / 1024;
        return Err(format!(
            "the package's file unpacks to more than {limit} MiB"
        ));
    }
    let mut archive = tar::Archive::new(unpacked.as_slice());
    let mut files = BTreeMap::new();
    for entry in archive.entries().map_err(text)? {
        let mut entry = entry.map_err(text)?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry.path_bytes().into_owned();
        let name = std::str::from_utf8(&path).ok();
        let name = name.and_then(|path| path.strip_prefix(TOOLS));
        let Some(name) = name.filter(|name| !name.contains('/') && name.ends_with(".toml")) else {
            continue;
        };
        let mut contents = Vec::new();
        entry.read_to_end(&mut contents).map_err(text)?;
        files.insert(name.to_string(), contents);
    }
    Ok(files)
}

/// The catalog of a package's tool files. A file this version of the app cannot read gives way
/// to the built-in file of that name: the tool stays as the app knows it.
fn read(
    files: &BTreeMap<String, Vec<u8>>,
    version: u64,
    source: Option<String>,
    shipped: &Shipped,
) -> Current {
    let own: BTreeMap<&str, &str> = catalog::FILES.iter().copied().collect();
    let readable = |name: &str, text: &str| Catalog::parse([(name, text)]).0.tools().len() == 1;
    let mut tools: Vec<(&str, &str)> = Vec::new();
    let mut unread = Vec::new();
    for (name, bytes) in files {
        let text = std::str::from_utf8(bytes).ok();
        match text.filter(|text| readable(name, text)) {
            Some(text) => tools.push((name, text)),
            None => {
                unread.push(name.clone());
                tools.extend(own.get(name.as_str()).map(|text| (name.as_str(), *text)));
            }
        }
    }
    Current {
        catalog: Arc::new(Catalog::parse(tools).0),
        info: Info {
            version,
            builtin: shipped.version,
            at: stamp::seconds(version),
            source,
            unread,
        },
    }
}

/// What npm shows as the package's description.
const DESCRIPTION: &str = "The catalog of developer tools that the Toolup app reads";

/// The repository whose workflow publishes the package. npm signs a publication from a public
/// repository with provenance, and refuses it when `package.json` names another repository.
const REPOSITORY: &str = "https://github.com/fengmk2/toolup";

const README: &str = "\
The catalog of developer tools that the Toolup app reads: one TOML file per tool under `tools/`,
with how the tool is installed, updated and removed on macOS, Linux and Windows.

This package is data for the app. It has no code, and nothing to import or to run. The app asks
the registry for the newest version, downloads it, and compares the file with the hash the
registry gives.

The version is the minute of the publication in UTC, as `year.monthday.hourminute`:
`2026.1211.930` is 2026-12-11 09:30. `CHANGELOG.md` lists the changes to the tool files.
";

#[derive(Serialize)]
struct Manifest<'a> {
    name: &'a str,
    version: String,
    description: &'a str,
    license: &'a str,
    repository: Repository<'a>,
    files: [&'a str; 2],
}

#[derive(Serialize)]
struct Repository<'a> {
    #[serde(rename = "type")]
    kind: &'a str,
    url: &'a str,
}

/// The files of the npm package for the catalog `version` (a number of `stamp`), as (path in
/// the package, contents). `tools` are (file name, contents), `changes` is the text of
/// `CHANGELOG.md`, and `license` the text of the MIT license the tool files are under.
pub fn pack(
    package: &str,
    version: u64,
    tools: &[(&str, &str)],
    changes: &str,
    license: &str,
) -> Vec<(String, String)> {
    let manifest = Manifest {
        name: package,
        version: stamp::version(version),
        description: DESCRIPTION,
        license: "MIT",
        repository: Repository {
            kind: "git",
            url: REPOSITORY,
        },
        files: ["tools/*.toml", "CHANGELOG.md"],
    };
    let manifest = serde_json::to_string_pretty(&manifest).unwrap_or_default();
    let mut files = vec![
        ("package.json".to_string(), format!("{manifest}\n")),
        ("README.md".to_string(), format!("# {package}\n\n{README}")),
        ("CHANGELOG.md".to_string(), changes.to_string()),
        ("LICENSE".to_string(), license.to_string()),
    ];
    let tools = tools.iter();
    files.extend(tools.map(|(name, text)| (format!("tools/{name}"), text.to_string())));
    files
}

/// The file `npm pack` makes of a package's files: a gzipped tar with every path under
/// `package/`.
pub fn tarball(files: &[(String, String)]) -> Result<Vec<u8>, String> {
    let text = |error: std::io::Error| error.to_string();
    let zipped = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    let mut tar = tar::Builder::new(zipped);
    for (path, contents) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(contents.len() as u64);
        header.set_mode(0o644);
        let path = format!("package/{path}");
        tar.append_data(&mut header, path, contents.as_bytes())
            .map_err(text)?;
    }
    tar.into_inner()
        .and_then(|zipped| zipped.finish())
        .map_err(text)
}

/// What an app reads from a package's file that a registry has as catalog `version`, or why it
/// refuses the file. For the publisher: a package no app takes is not worth publishing.
pub fn inspect(tarball: &[u8], version: u64) -> Result<Info, String> {
    let shipped = Shipped {
        version: 0,
        package: String::new(),
    };
    let read = read(&unpack(tarball)?, version, None, &shipped);
    match read.catalog.tools().is_empty() {
        true => Err("no tool file that this version of Toolup reads".to_string()),
        false => Ok(read.info),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_build_without_a_package_asks_no_registry() {
        let mut shipped = Shipped {
            version: 1,
            package: String::new(),
        };
        let mut settings = Settings::default();
        assert_eq!(shipped.sources(&settings), None);

        shipped.package = "toolup-catalog".to_string();
        let npm = Sources {
            main: "https://registry.npmjs.org".to_string(),
            mirror: None,
        };
        assert_eq!(shipped.sources(&settings), Some(npm.clone()));

        // The mirrors count when the preset is on and has npm in it.
        settings.mirrors.on = true;
        let mirror = Some("https://registry.npmmirror.com".to_string());
        let both = Sources {
            mirror,
            ..npm.clone()
        };
        assert_eq!(shipped.sources(&settings), Some(both));
        settings.mirrors.npm = false;
        assert_eq!(shipped.sources(&settings), Some(npm));

        // A registry the user named is asked alone, mirror or not.
        settings.mirrors.npm = true;
        settings.catalog.url = " https://npm.example.com/ ".to_string();
        let own = Sources {
            main: "https://npm.example.com".to_string(),
            mirror: None,
        };
        assert_eq!(shipped.sources(&settings), Some(own));
    }

    #[test]
    fn the_hash_of_a_file_is_written_as_npm_writes_it() {
        // `printf abc | openssl dgst -sha512 -binary | base64`
        let abc = "sha512-3a81oZNherrMQXNJriBBMRLm+k6JqX6iCp7u5ktV05ohkpkqJ0/BqDa6PCOj/uu9RU1EI2Q86A4qmslPpUyknw==";
        assert_eq!(hash(b"abc"), abc);
        assert_eq!(sha512(abc), Some(abc));
        let both = format!("sha1-2jmj7l5rSw0yVb/vlWAYkK/YBwk= {abc}");
        assert_eq!(sha512(&both), Some(abc));
        for none in [
            "",
            "sha1-2jmj7l5rSw0yVb/vlWAYkK/YBwk=",
            "sha512-",
            "sha512-abc",
        ] {
            assert_eq!(sha512(none), None, "{none}");
        }

        let pairs = [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ];
        for (text, encoded) in pairs {
            assert_eq!(base64(text.as_bytes()), encoded);
        }
        assert_eq!(base64(&[0xfb, 0xff, 0xfe]), "+//+");
    }
}
