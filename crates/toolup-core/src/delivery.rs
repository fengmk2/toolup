//! A catalog newer than the one built into the app.
//!
//! It arrives as a signed NSH package (`nsh-package`): the tool files are the package's assets
//! and the catalog's version is its build number. NSH made the format for app code, and the
//! catalog uses these parts of it as they are: a root key that stays offline and certifies the
//! release key that signs, a certificate that names the one id the release key may sign for,
//! revocation lists, and a store that refuses a build older than one it accepted.
//!
//! The app asks one address for two files: `catalog.nshpkg` and, when it is there,
//! `revocations.json`. It takes a package when a root key of this build certified the signer
//! for the catalog's id, the signature and the hash of every file check out, and the version is
//! higher than the one in use. The package stays in the data directory, and every start checks
//! it again before reading it.
//!
//! A limit: an address that keeps answering with a package the app already has tells the app
//! nothing of a newer one. The app then goes on with the catalog it has.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use nsh_package::{
    App, Certificate, Contents, PublicKey, Revocations, SecretKey, TrustStore, VerifiedPackage,
};
use serde::{Deserialize, Serialize};

use crate::catalog::{self, Catalog};
use crate::history;
use crate::latest::Web;
use crate::machine::Machine;
use crate::settings::Settings;
use crate::store;

/// The id a catalog package carries. A release key's certificate names it, so a key certified
/// for the catalog signs nothing else, and a package of the app is no catalog.
pub const APP_ID: &str = "com.example.toolup.catalog";
/// The file names at the address the app asks.
pub const PACKAGE: &str = "catalog.nshpkg";
pub const REVOCATIONS: &str = "revocations.json";

/// Where a tool file is in a package: `tools/ripgrep.toml`.
const TOOLS: &str = "tools/";
/// The lowest `nsh-package` that reads a catalog package. Apps in use link this version or a
/// later one: a higher number here locks the older ones out.
const MIN_RUNTIME: &str = "0.9.0";
/// A catalog of a hundred tools is a few hundred kilobytes.
const LIMIT: u64 = 8 * 1024 * 1024;
const DAY: u64 = 24 * 60 * 60;

/// What a build of the app starts from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shipped {
    /// The version of the catalog built into the app.
    pub version: u64,
    /// The root keys the build trusts for a newer catalog, as `nsh keygen` writes a public key.
    pub roots: Vec<String>,
    /// The address the build asks for a newer catalog. Empty: none.
    pub url: String,
}

impl Shipped {
    /// What this build starts from: `catalog/catalog.toml` and `catalog/roots.txt`.
    pub fn builtin() -> Shipped {
        Shipped {
            version: catalog::VERSION,
            roots: catalog::ROOTS.iter().map(|root| root.to_string()).collect(),
            url: catalog::URL.to_string(),
        }
    }

    /// The address to ask: the user's own when the settings have one. `None` when the build
    /// trusts no key or there is no address, so the app works with its own catalog only.
    pub fn address(&self, settings: &Settings) -> Option<String> {
        let own = settings.catalog.url.trim();
        let url = if own.is_empty() { self.url.trim() } else { own };
        let url = url.trim_end_matches('/');
        (!self.roots.is_empty() && !url.is_empty()).then(|| url.to_string())
    }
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
    /// When the catalog was signed, in seconds since 1970. `None` for the built-in one.
    pub published: Option<u64>,
    /// The files of the catalog this version of the app cannot read. For each, the app works
    /// with the file of that name it was built with, when it has one.
    pub unread: Vec<String>,
}

/// The app's last look for a newer catalog. Kept in `state.json` beside the package.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Checked {
    /// When, in seconds since 1970. `None`: the app never asked.
    pub at: Option<u64>,
    /// Why it gave nothing. `None`: the address answered and its package checked out.
    pub error: Option<String>,
    /// When the catalog in use arrived.
    pub fetched: Option<u64>,
}

/// What the settings page shows about the catalog.
#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub info: Info,
    /// The address the app asks. `None`: this build takes no catalog but its own.
    pub address: Option<String>,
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
    /// The address has nothing newer.
    Same,
    /// A newer catalog is in the data directory. `load` reads it.
    Updated,
    /// Why there is none. The app goes on with the catalog it has.
    Failed(String),
}

/// Where the package, the record of the last look and the trust store's state are kept.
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
    stored(machine, shipped).unwrap_or_else(|| Current {
        catalog: Arc::new(Catalog::builtin().clone()),
        info: Info {
            version: shipped.version,
            builtin: shipped.version,
            published: None,
            unread: Vec::new(),
        },
    })
}

fn stored(machine: &Machine, shipped: &Shipped) -> Option<Current> {
    if shipped.roots.is_empty() {
        return None;
    }
    let dir = dir(machine);
    let bytes = std::fs::read(dir.join(PACKAGE)).ok()?;
    let store = trust(Some(&dir), &shipped.roots).ok()?;
    let package = verify(&bytes, &store).ok()?;
    (package.app.build > shipped.version).then(|| current(&package, shipped))
}

/// What the settings page shows about `current`.
pub fn status(machine: &Machine, shipped: &Shipped, current: &Current) -> Status {
    Status {
        info: current.info.clone(),
        address: shipped.address(&Settings::load(machine)),
        checked: checked(&dir(machine)),
    }
}

/// Asks the address for a newer catalog, at the time `now`. A package that checks out and is
/// newer than the catalog in use goes to the data directory. The requests go through `web`.
pub fn refresh(machine: &Machine, shipped: &Shipped, web: &dyn Web, ask: Ask, now: u64) -> Outcome {
    let settings = Settings::load(machine);
    let Some(address) = shipped.address(&settings) else {
        return Outcome::Skipped;
    };
    let dir = dir(machine);
    let before = checked(&dir);
    let old = |at: u64| now.saturating_sub(at) >= DAY;
    let wanted = match ask {
        Ask::Manual => true,
        Ask::Start => settings.catalog.auto,
        Ask::Daily => settings.catalog.auto && before.at.is_none_or(old),
    };
    if !wanted {
        return Outcome::Skipped;
    }
    let mut after = Checked {
        at: Some(now),
        ..before
    };
    let outcome = match take(machine, shipped, web, &address) {
        Ok(true) => {
            after.fetched = Some(now);
            Outcome::Updated
        }
        Ok(false) => Outcome::Same,
        Err(message) => Outcome::Failed(message),
    };
    after.error = match &outcome {
        Outcome::Failed(message) => Some(message.clone()),
        _ => None,
    };
    if let Ok(text) = serde_json::to_string_pretty(&after) {
        // Without the record the next look comes sooner, and the settings page shows the one
        // before.
        let _ = store::save(&dir.join(STATE), &text);
    }
    outcome
}

const STATE: &str = "state.json";

fn checked(dir: &Path) -> Checked {
    let text = std::fs::read_to_string(dir.join(STATE)).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

/// `true`: a newer catalog is in the data directory now.
fn take(
    machine: &Machine,
    shipped: &Shipped,
    web: &dyn Web,
    address: &str,
) -> Result<bool, String> {
    let dir = dir(machine);
    let mut store = trust(Some(&dir), &shipped.roots)?;
    // A list that is missing, or no newer than the one the store has, changes nothing.
    if let Ok(bytes) = fetch(web, &format!("{address}/{REVOCATIONS}"))
        && let Ok(list) = serde_json::from_slice::<Revocations>(&bytes)
    {
        let _ = store.update_revocations(list);
    }
    let url = format!("{address}/{PACKAGE}");
    let bytes = fetch(web, &url).map_err(|error| format!("{url}: {error}"))?;
    let package = verify(&bytes, &store).map_err(|error| format!("{url}: {error}"))?;
    if package.app.build <= load(machine, shipped).info.version {
        return Ok(false);
    }
    if current(&package, shipped).catalog.tools().is_empty() {
        return Err(format!(
            "{url}: no tool file that this version of Toolup reads"
        ));
    }
    let kept = store::save_bytes(&dir.join(PACKAGE), &bytes);
    kept.map_err(|error| format!("{}: {error}", dir.join(PACKAGE).display()))?;
    // From here on the store refuses every older catalog.
    store.accept(&package).map_err(|error| error.to_string())?;
    Ok(true)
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

/// The store that trusts `roots`. With a directory, it remembers there the highest version it
/// accepted and the revocations it knows.
fn trust(dir: Option<&Path>, roots: &[String]) -> Result<TrustStore, String> {
    let mut store = match dir {
        Some(dir) => TrustStore::open(dir).map_err(|error| error.to_string())?,
        None => TrustStore::new(),
    };
    for root in roots {
        let key = PublicKey::from_base64(root.trim());
        store.add_root(key.map_err(|error| format!("root key `{root}`: {error}"))?);
    }
    Ok(store)
}

/// Checks a package as `store` allows it, and that it is a catalog.
fn verify(bytes: &[u8], store: &TrustStore) -> Result<VerifiedPackage, String> {
    let package = store.verify(bytes, "").map_err(|error| error.to_string())?;
    if package.app.id != APP_ID {
        return Err(format!(
            "the package holds `{}`, which is no catalog",
            package.app.id
        ));
    }
    Ok(package)
}

/// The catalog of a package that checked out. A tool file this version of the app cannot read
/// gives way to the built-in file of that name: the tool stays as the app knows it.
fn current(package: &VerifiedPackage, shipped: &Shipped) -> Current {
    let own: BTreeMap<&str, &str> = catalog::FILES.iter().copied().collect();
    let readable = |name: &str, text: &str| Catalog::parse([(name, text)]).0.tools().len() == 1;
    let mut files: Vec<(&str, &str)> = Vec::new();
    let mut unread = Vec::new();
    for (path, bytes) in &package.assets {
        let name = path.strip_prefix(TOOLS).filter(|name| !name.contains('/'));
        let Some(name) = name.filter(|name| name.ends_with(".toml")) else {
            continue;
        };
        let text = std::str::from_utf8(bytes).ok();
        match text.filter(|text| readable(name, text)) {
            Some(text) => files.push((name, text)),
            None => {
                unread.push(name.to_string());
                files.extend(own.get(name).map(|text| (name, *text)));
            }
        }
    }
    Current {
        catalog: Arc::new(Catalog::parse(files).0),
        info: Info {
            version: package.app.build,
            builtin: shipped.version,
            published: Some(package.created_at),
            unread,
        },
    }
}

/// Signs tool files, given as (file name, contents), as the catalog `version`. `key` is a
/// release key and `certificate` what a root key says about it: it has to name `APP_ID`.
pub fn pack(
    version: u64,
    files: &[(&str, &str)],
    key: &SecretKey,
    certificate: &Certificate,
) -> Result<Vec<u8>, String> {
    let contents = Contents {
        app: App {
            id: APP_ID.to_string(),
            name: "Toolup catalog".to_string(),
            version: version.to_string(),
            build: version,
        },
        capabilities: None,
        // A package has a source file. The catalog is data and runs nothing.
        source: format!("// Toolup catalog {version}: tool files, no code.\n"),
        bytecode: None,
        source_map: None,
        assets: files
            .iter()
            .map(|(name, text)| (format!("{TOOLS}{name}"), text.as_bytes().to_vec()))
            .collect(),
        min_runtime: Some(MIN_RUNTIME.to_string()),
    };
    nsh_package::build(&contents, key, certificate).map_err(|error| error.to_string())
}

/// What an app that trusts `roots` reads from a package, or why it refuses the package. For
/// the publisher: a package no app takes is not worth publishing.
pub fn inspect(bytes: &[u8], roots: &[String]) -> Result<Info, String> {
    let package = verify(bytes, &trust(None, roots)?)?;
    let shipped = Shipped {
        version: 0,
        roots: roots.to_vec(),
        url: String::new(),
    };
    Ok(current(&package, &shipped).info)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_root_key_of_the_build_is_a_key() {
        for root in &Shipped::builtin().roots {
            assert!(PublicKey::from_base64(root).is_ok(), "{root}");
        }
    }

    #[test]
    fn a_build_without_a_root_key_asks_no_address() {
        let mut shipped = Shipped {
            version: 1,
            roots: Vec::new(),
            url: "https://example.com/catalog/".to_string(),
        };
        let mut settings = Settings::default();
        assert_eq!(shipped.address(&settings), None);

        shipped.roots.push("key".to_string());
        let built_in = Some("https://example.com/catalog".to_string());
        assert_eq!(shipped.address(&settings), built_in);

        settings.catalog.url = "https://mirror.example.com/toolup".to_string();
        let own = Some("https://mirror.example.com/toolup".to_string());
        assert_eq!(shipped.address(&settings), own);

        shipped.url.clear();
        settings.catalog.url.clear();
        assert_eq!(shipped.address(&settings), None);
    }
}
