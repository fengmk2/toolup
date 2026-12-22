//! What each package manager installed, read from its own records where it keeps any.

use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use crate::catalog::{Platform, SourceKind};
use crate::machine::Machine;
use crate::{process, vite_plus};

/// A package a package manager reports as installed.
#[derive(Debug, Clone)]
pub struct Package {
    pub source: SourceKind,
    pub name: String,
    pub version: Option<String>,
    pub bins: Vec<String>,
    /// The user asked for it. False for a package that came in as a dependency.
    pub requested: bool,
    /// The source keeps it where it is: a crate built from a Git repository or a folder, a uv
    /// tool installed with a version constraint, an npm package linked from a folder. The
    /// registry's latest version is not its next.
    pub held: bool,
    /// The package's own directory: Homebrew's keg, npm's package directory, uv's environment.
    /// For WinGet where the installer put it, when WinGet says.
    pub location: Option<PathBuf>,
    /// When this version was installed, in seconds since 1970, as the source recorded it or as
    /// its files tell.
    pub installed_at: Option<u64>,
    /// The packages of the same source it needs, by name. Homebrew alone records them.
    pub needs: Vec<String>,
}

/// The directory of Go's commands where Go's own package and archive put it. They leave it to
/// `/etc/paths.d` or to the user's shell to add it to PATH, which a window started from the Dock
/// does not read.
pub fn go_commands(machine: &Machine) -> Option<PathBuf> {
    let root = machine.var("GOROOT").map(PathBuf::from);
    let usual = || (machine.platform != Platform::Windows).then(|| PathBuf::from("/usr/local/go"));
    Some(root.or_else(usual)?.join("bin"))
}

/// When the file or directory at `path` last changed, in seconds since 1970.
pub fn changed_at(path: &Path) -> Option<u64> {
    let changed = path.metadata().ok()?.modified().ok()?;
    Some(changed.duration_since(UNIX_EPOCH).ok()?.as_secs())
}

/// Where the sources keep their files on this machine.
#[derive(Debug, Clone)]
pub struct Layout {
    /// Homebrew's `Cellar` directories.
    pub cellars: Vec<PathBuf>,
    pub cargo_home: PathBuf,
    pub uv_tools: PathBuf,
    /// Where Toolup keeps the binaries it installs itself.
    pub toolup_data: PathBuf,
}

impl Layout {
    pub fn of(machine: &Machine) -> Layout {
        let windows = machine.platform == Platform::Windows;
        let cellars = match machine.var("HOMEBREW_PREFIX") {
            Some(prefix) => vec![PathBuf::from(prefix)],
            None if windows => Vec::new(),
            None => ["/opt/homebrew", "/usr/local", "/home/linuxbrew/.linuxbrew"]
                .map(PathBuf::from)
                .to_vec(),
        };
        let data = match machine.var("XDG_DATA_HOME") {
            Some(data) if !windows => PathBuf::from(data),
            _ => machine.home.join(".local/share"),
        };
        Layout {
            cellars: cellars
                .iter()
                .map(|prefix| real(&prefix.join("Cellar")))
                .filter(|cellar| cellar.is_dir())
                .collect(),
            cargo_home: real(
                &machine
                    .var("CARGO_HOME")
                    .map_or_else(|| machine.home.join(".cargo"), PathBuf::from),
            ),
            uv_tools: real(&match machine.var("UV_TOOL_DIR") {
                Some(dir) => PathBuf::from(dir),
                None if windows => machine.expand("%APPDATA%").join("uv/tools"),
                None => data.join("uv/tools"),
            }),
            toolup_data: real(&if windows {
                machine.expand("%LOCALAPPDATA%").join("toolup")
            } else {
                machine.home.join(".local/share/toolup")
            }),
        }
    }
}

/// `path` with its links resolved, or `path` itself when it does not exist.
pub fn real(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// What Homebrew, cargo and uv installed, read from the records they keep on disk.
pub fn records(layout: &Layout, machine: &Machine) -> Vec<Package> {
    let mut packages = homebrew(layout);
    packages.extend(cargo(layout, machine));
    packages.extend(uv(layout));
    packages
}

/// Homebrew formulae, from the receipts in the Cellar.
fn homebrew(layout: &Layout) -> Vec<Package> {
    let mut packages = Vec::new();
    for cellar in &layout.cellars {
        for formula in subdirectories(cellar) {
            let name = file_name(&formula);
            // `opt/<formula>` links to the version in use. Older versions stay in the Cellar
            // until `brew cleanup`.
            let linked = cellar
                .join("../opt")
                .join(&name)
                .canonicalize()
                .ok()
                .filter(|keg| keg.starts_with(&formula));
            let Some(keg) = linked.or_else(|| subdirectories(&formula).pop()) else {
                continue;
            };
            let receipt = std::fs::read_to_string(keg.join("INSTALL_RECEIPT.json")).ok();
            let receipt: Option<serde_json::Value> =
                receipt.and_then(|text| serde_json::from_str(&text).ok());
            let requested = receipt
                .as_ref()
                .is_none_or(|receipt| receipt["installed_on_request"].as_bool() != Some(false));
            packages.push(Package {
                source: SourceKind::Homebrew,
                name,
                version: Some(keg_version(&file_name(&keg))),
                bins: file_names(&keg.join("bin")),
                requested,
                held: false,
                installed_at: receipt
                    .as_ref()
                    .and_then(|receipt| receipt["time"].as_u64())
                    .or_else(|| changed_at(&keg)),
                needs: receipt.as_ref().map(needs).unwrap_or_default(),
                location: Some(keg),
            });
        }
    }
    packages
}

/// The formulae the one with this receipt needs. The receipt lists all that come with it, and
/// marks the ones the formula names itself: the others are needs of those.
fn needs(receipt: &serde_json::Value) -> Vec<String> {
    let listed = receipt["runtime_dependencies"].as_array();
    let named = listed
        .into_iter()
        .flatten()
        .filter(|need| need["declared_directly"].as_bool() != Some(false));
    // A formula from a tap is named `owner/tap/name`. The Cellar has the last part.
    named
        .filter_map(|need| need["full_name"].as_str()?.rsplit('/').next())
        .map(str::to_string)
        .collect()
}

/// Where Homebrew puts the command `bin` of `formula`: the link in the prefix's `bin` when it
/// resolves into the formula's keg, else `opt/<formula>/bin`, which also has the commands of a
/// formula Homebrew does not link (keg-only, such as `rustup`). The prefix is the Cellar's parent.
pub fn homebrew_command(
    layout: &Layout,
    machine: &Machine,
    formula: &str,
    bin: &str,
) -> Option<PathBuf> {
    layout.cellars.iter().find_map(|cellar| {
        let prefix = cellar.parent()?;
        let linked = machine
            .executable_in(&prefix.join("bin"), bin)
            .filter(|path| real(path).starts_with(cellar.join(formula)));
        linked.or_else(|| machine.executable_in(&prefix.join("opt").join(formula).join("bin"), bin))
    })
}

/// The tap a formula came from, as the receipt of the keg that holds `path` names it:
/// `homebrew/core`, or `owner/repo` for a third-party tap. `None` when `path` is in no keg, or
/// when the receipt names no tap, as for an old or a local install.
pub fn homebrew_tap(layout: &Layout, path: &Path) -> Option<String> {
    layout.cellars.iter().find_map(|cellar| {
        // Cellar/<formula>/<version>/...
        let mut parts = path.strip_prefix(cellar).ok()?.components();
        let keg = cellar.join(parts.next()?).join(parts.next()?);
        let receipt = std::fs::read_to_string(keg.join("INSTALL_RECEIPT.json")).ok()?;
        let receipt: serde_json::Value = serde_json::from_str(&receipt).ok()?;
        let tap = receipt["source"]["tap"].as_str()?;
        (!tap.is_empty()).then(|| tap.to_string())
    })
}

/// A keg's directory name without Homebrew's revision: `0.9.8_1` is version `0.9.8`.
pub fn keg_version(keg: &str) -> String {
    match keg.rsplit_once('_') {
        Some((version, revision))
            if !revision.is_empty() && revision.bytes().all(|b| b.is_ascii_digit()) =>
        {
            version.to_string()
        }
        _ => keg.to_string(),
    }
}

/// How `.crates2.json` names crates.io as the place a crate came from. A crate from a Git
/// repository reads `(git+...)` there, and one from a folder `(path+...)`.
const CRATES_IO: &str = "(registry+https://github.com/rust-lang/crates.io-index)";

/// cargo's record of what `cargo install` installed: `name version (source)` and the options of
/// the build.
fn cargo_installs(layout: &Layout) -> serde_json::Map<String, serde_json::Value> {
    let text = std::fs::read_to_string(layout.cargo_home.join(".crates2.json"));
    let json = text
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
    match json.map(|mut json| json["installs"].take()) {
        Some(serde_json::Value::Object(installs)) => installs,
        _ => serde_json::Map::new(),
    }
}

/// The options that build the crate `name` with the features it was installed with. `cargo
/// install` takes a crate's default features on every run, whatever the last one was given.
pub fn cargo_features(layout: &Layout, name: &str) -> Vec<String> {
    let installs = cargo_installs(layout);
    let of_crate = |key: &str| key.split_whitespace().next() == Some(name);
    let Some((_, install)) = installs.iter().find(|(key, _)| of_crate(key)) else {
        return Vec::new();
    };
    let is_set = |option: &str| install[option].as_bool() == Some(true);
    if is_set("all_features") {
        return vec!["--all-features".to_string()];
    }
    let mut options = Vec::new();
    if is_set("no_default_features") {
        options.push("--no-default-features".to_string());
    }
    let features: Vec<&str> = install["features"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|feature| feature.as_str())
        .collect();
    if !features.is_empty() {
        options.extend(["--features".to_string(), features.join(",")]);
    }
    options
}

/// Crates installed with `cargo install`, from `.crates2.json`.
fn cargo(layout: &Layout, machine: &Machine) -> Vec<Package> {
    let bin_dir = layout.cargo_home.join("bin");
    cargo_installs(layout)
        .iter()
        .filter_map(|(key, install)| {
            // The key is `name version (source)`.
            let mut words = key.split_whitespace();
            let (name, version, origin) = (words.next()?, words.next()?, words.next());
            let bins: Vec<String> = install["bins"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|bin| bin.as_str())
                .map(|bin| bin.trim_end_matches(".exe").to_string())
                .collect();
            let built = bins
                .iter()
                .find_map(|bin| changed_at(&machine.executable_in(&bin_dir, bin)?));
            Some(Package {
                source: SourceKind::Cargo,
                name: name.to_string(),
                version: Some(version.to_string()),
                bins,
                requested: true,
                held: origin != Some(CRATES_IO),
                location: None,
                installed_at: built,
                needs: Vec::new(),
            })
        })
        .collect()
}

/// Tools installed with `uv tool install`, from the receipt in each tool's environment.
fn uv(layout: &Layout) -> Vec<Package> {
    let mut packages = Vec::new();
    for environment in subdirectories(&layout.uv_tools) {
        let file = environment.join("uv-receipt.toml");
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let receipt: Option<toml::Table> = toml::from_str(&text).ok();
        let entrypoints = receipt
            .as_ref()
            .and_then(|receipt| receipt.get("tool")?.get("entrypoints")?.as_array());
        let name = file_name(&environment);
        // `requirements = [{ name = "ruff", specifier = "==0.5.0" }]`: anything beside the name
        // says which versions or which place the user asked for, and `uv tool upgrade` keeps to it.
        let requirements = receipt
            .as_ref()
            .and_then(|receipt| receipt.get("tool")?.get("requirements")?.as_array());
        let held = requirements.into_iter().flatten().any(|requirement| {
            let named = requirement.get("name").and_then(|name| name.as_str());
            let narrowed = |table: &toml::Table| {
                table
                    .keys()
                    .any(|key| !matches!(key.as_str(), "name" | "extras"))
            };
            named.is_some_and(|named| normalized(named) == normalized(&name))
                && requirement.as_table().is_some_and(narrowed)
        });
        packages.push(Package {
            source: SourceKind::Uv,
            version: uv_version(&environment, &name),
            name,
            bins: entrypoints
                .into_iter()
                .flatten()
                .filter_map(|entry| {
                    Some(
                        entry
                            .get("name")?
                            .as_str()?
                            .trim_end_matches(".exe")
                            .to_string(),
                    )
                })
                .collect(),
            requested: true,
            held,
            // uv writes the receipt anew at every install and upgrade.
            installed_at: changed_at(&file),
            needs: Vec::new(),
            location: Some(environment),
        });
    }
    packages
}

/// The index uv installs and upgrades the tool `name` from, when its receipt names one: uv writes
/// an index it was given there, the newest first.
pub fn uv_index(layout: &Layout, name: &str) -> Option<String> {
    let receipt = layout.uv_tools.join(name).join("uv-receipt.toml");
    let receipt: toml::Table = toml::from_str(&std::fs::read_to_string(receipt).ok()?).ok()?;
    let indexes = receipt.get("tool")?.get("options")?.get("index")?;
    let default = |index: &&toml::Value| index.get("default").and_then(|flag| flag.as_bool());
    let first = indexes
        .as_array()?
        .iter()
        .find(|index| default(index) == Some(true))?;
    Some(first.get("url")?.as_str()?.to_string())
}

/// The version of the package `name` in a uv tool environment: the receipt does not record it,
/// the package's `.dist-info` directory does.
fn uv_version(environment: &Path, name: &str) -> Option<String> {
    let name = normalized(name);
    let mut site_packages = vec![environment.join("Lib/site-packages")];
    site_packages.extend(
        subdirectories(&environment.join("lib"))
            .into_iter()
            .map(|python| python.join("site-packages")),
    );
    site_packages
        .iter()
        .flat_map(|dir| file_names(dir))
        .find_map(|entry| {
            let (package, version) = entry.strip_suffix(".dist-info")?.rsplit_once('-')?;
            (normalized(package) == name).then(|| version.to_string())
        })
}

/// A Python package name as its files spell it: `pre-commit` and `Pre_Commit` are one package.
fn normalized(name: &str) -> String {
    name.to_ascii_lowercase().replace(['-', '.'], "_")
}

/// Global npm packages. npm keeps no record to read, so this asks the first `npm` on PATH. A
/// window started from the Dock has none there: then it asks the `npm` in Vite+'s `bin` directory
/// and the one in each Homebrew prefix's `bin`, with that directory first in PATH, and lists a
/// package that two of them have once.
pub fn npm(machine: &Machine, layout: &Layout) -> Vec<Package> {
    let npms = match machine.find_all("npm").into_iter().next() {
        Some(npm) => vec![(npm, None)],
        None => {
            let prefixes = layout.cellars.iter().filter_map(|cellar| cellar.parent());
            let dirs = std::iter::once(vite_plus::home(machine).join("bin"))
                .chain(prefixes.map(|prefix| prefix.join("bin")));
            dirs.filter_map(|dir| Some((machine.executable_in(&dir, "npm")?, Some(dir))))
                .collect()
        }
    };
    let mut packages: Vec<Package> = Vec::new();
    let listed = npms
        .iter()
        .flat_map(|(npm, first_in_path)| npm_global(machine, npm, first_in_path.as_deref()));
    for package in listed {
        if !packages.iter().any(|listed| listed.name == package.name) {
            packages.push(package);
        }
    }
    packages
}

/// The global packages the npm at `npm` lists. `first_in_path` goes before the PATH this program
/// passes on: Homebrew's `npm` starts with `#!/usr/bin/env node`, and the `node` it came with sits
/// in its directory.
fn npm_global(machine: &Machine, npm: &Path, first_in_path: Option<&Path>) -> Vec<Package> {
    // Vite+'s `npm` is a shim: it runs the Node.js that the directory it runs in asks for, and
    // downloads that version first when it is missing. Toolup asks it from the home directory,
    // and only once that Node.js is there.
    let dir = match vite_plus::shim(machine, npm) {
        None => None,
        Some(vp) => match vite_plus::current(&vp, machine) {
            Ok(current) if current.installed => Some(machine.home.as_path()),
            _ => return Vec::new(),
        },
    };
    let path = first_in_path.and_then(|first| {
        let inherited = std::env::var_os("PATH").unwrap_or_default();
        let dirs = std::iter::once(first.to_path_buf()).chain(std::env::split_paths(&inherited));
        std::env::join_paths(dirs).ok()?.into_string().ok()
    });
    let env: Vec<_> = path
        .map(|path| ("PATH".to_string(), path))
        .into_iter()
        .collect();
    // `--long` adds where each package is and the commands it has.
    let args = ["ls", "-g", "--json", "--long", "--depth=0"].map(String::from);
    let Some(output) = process::run_in(npm, &args, &env, dir, Duration::from_secs(15)) else {
        return Vec::new();
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&output.stdout) else {
        return Vec::new();
    };
    let Some(dependencies) = json["dependencies"].as_object() else {
        return Vec::new();
    };
    dependencies
        .iter()
        // npm and corepack come with Node.js.
        .filter(|(name, _)| !matches!(name.as_str(), "npm" | "corepack"))
        .map(|(name, dependency)| {
            let location = dependency["path"].as_str().map(PathBuf::from);
            // `npm link` puts a folder of the user's among the global packages, and npm names a
            // package from a Git repository by its address there.
            let origin = dependency["resolved"].as_str();
            let from_registry = origin.is_none_or(|origin| origin.starts_with("http"));
            let commands = dependency["bin"].as_object();
            Package {
                source: SourceKind::Npm,
                name: name.clone(),
                version: dependency["version"].as_str().map(str::to_string),
                bins: commands
                    .map(|commands| commands.keys().cloned().collect())
                    .unwrap_or_default(),
                requested: true,
                held: !from_registry || dependency["link"].as_bool() == Some(true),
                installed_at: location.as_deref().and_then(changed_at),
                needs: Vec::new(),
                location,
            }
        })
        .collect()
}

/// npm's prefix for the global package in the directory `location`, and the directory npm links
/// the package's commands into: the prefix's `bin`, on Windows the prefix itself.
pub fn npm_commands(machine: &Machine, location: &Path) -> Option<PathBuf> {
    let modules = location
        .ancestors()
        .find(|dir| dir.file_name().is_some_and(|name| name == "node_modules"))?;
    let above = modules.parent()?;
    match machine.platform {
        Platform::Windows => Some(above.to_path_buf()),
        _ => Some(above.parent()?.join("bin")),
    }
}

pub(crate) fn subdirectories(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.is_dir())
        .collect();
    found.sort();
    found
}

fn file_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .collect();
    names.sort();
    names
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::keg_version;

    #[test]
    fn a_keg_name_drops_the_revision() {
        assert_eq!(keg_version("0.9.8_1"), "0.9.8");
        assert_eq!(keg_version("15.1.0"), "15.1.0");
        assert_eq!(keg_version("2.50.1_rc"), "2.50.1_rc");
    }
}
