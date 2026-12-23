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
    /// A Homebrew cask: an app outside Homebrew's prefix, with a command linked into its `bin`.
    pub cask: bool,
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
    packages.extend(casks(layout));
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
                cask: false,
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

/// Homebrew casks that link a command, from the receipts in the Caskroom. The app may lie anywhere
/// and update itself, so the version is the one Homebrew installed.
fn casks(layout: &Layout) -> Vec<Package> {
    let prefixes = layout.cellars.iter().filter_map(|cellar| cellar.parent());
    prefixes
        .flat_map(|prefix| subdirectories(&prefix.join("Caskroom")))
        .filter_map(|dir| {
            let receipt = cask_receipt(&dir)?;
            // {"binary": [<file>, {"target": <command>}]}, without a target when the file has the
            // command's name.
            let artifacts = receipt["uninstall_artifacts"].as_array()?.iter();
            let bins: Vec<String> = artifacts
                .filter_map(|artifact| {
                    let target = &artifact["binary"][1]["target"];
                    let command = target.as_str().or(artifact["binary"][0].as_str())?;
                    Some(file_name(Path::new(command)))
                })
                .collect();
            let version = receipt["source"]["version"].as_str();
            (!bins.is_empty()).then(|| Package {
                source: SourceKind::Homebrew,
                name: file_name(&dir),
                version: version.map(|version| cask_version(version).to_string()),
                bins,
                requested: true,
                held: false,
                cask: true,
                installed_at: receipt["time"].as_u64(),
                needs: Vec::new(),
                location: Some(dir),
            })
        })
        .collect()
}

/// What Homebrew recorded of the cask in `dir`, its directory in the Caskroom.
fn cask_receipt(dir: &Path) -> Option<serde_json::Value> {
    let receipt = std::fs::read_to_string(dir.join(".metadata/INSTALL_RECEIPT.json")).ok()?;
    serde_json::from_str(&receipt).ok()
}

/// A cask's version without what its download address needs after a comma: `3.0.0,abc` is `3.0.0`.
pub fn cask_version(version: &str) -> &str {
    version.split(',').next().unwrap_or(version)
}

/// The directory a cask links its commands into: `bin` in the prefix whose Caskroom has it.
pub fn cask_commands(cask: &Package) -> Option<PathBuf> {
    Some(cask.location.as_deref()?.parent()?.parent()?.join("bin"))
}

/// Whether `cask` is a cask that links the command `name` into `dir`.
pub fn links(cask: &Package, name: &str, dir: Option<&Path>) -> bool {
    let into = || cask_commands(cask).map(|bin| real(&bin));
    cask.cask && cask.bins.iter().any(|bin| bin == name) && into().as_deref() == dir
}

/// The name that says which cask `name` is: with its tap, unless that is Homebrew's own.
pub fn cask_full_name(layout: &Layout, name: &str) -> String {
    let prefixes = layout.cellars.iter().filter_map(|cellar| cellar.parent());
    let mut receipts =
        prefixes.filter_map(|prefix| cask_receipt(&prefix.join("Caskroom").join(name)));
    let tap = receipts.find_map(|receipt| receipt["source"]["tap"].as_str().map(str::to_string));
    match tap.filter(|tap| !tap.is_empty() && !tap.eq_ignore_ascii_case("homebrew/cask")) {
        Some(tap) => format!("{tap}/{name}"),
        None => name.to_string(),
    }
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
                cask: false,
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
            cask: false,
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
pub(crate) fn normalized(name: &str) -> String {
    name.to_ascii_lowercase().replace(['-', '.'], "_")
}

/// How long an npm may take to list its packages. The first npm after Windows starts took longer
/// than 15 s on a CI runner. An npm that hangs must still not hold the scan forever.
pub const NPM_LIMIT: Duration = Duration::from_secs(60);

/// What the npms on a machine say they installed.
pub struct Npm {
    pub packages: Vec<Package>,
    /// An npm did not say what it installed: its packages are missing.
    pub unanswered: bool,
}

/// Global npm packages. npm keeps no record to read, so this asks the first `npm` on PATH. A
/// window started from the Dock has none there: then it asks the `npm` in Vite+'s `bin` directory
/// and the one in each Homebrew prefix's `bin`, with that directory first in PATH, and lists a
/// package that two of them have once. The packages of one stand when the other does not answer.
pub fn npm(machine: &Machine, layout: &Layout, limit: Duration) -> Npm {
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
    let mut unanswered = false;
    for (npm, first_in_path) in &npms {
        let listed = npm_global(machine, npm, first_in_path.as_deref(), limit);
        unanswered |= listed.is_none();
        for package in listed.unwrap_or_default() {
            if !packages.iter().any(|listed| listed.name == package.name) {
                packages.push(package);
            }
        }
    }
    Npm {
        packages,
        unanswered,
    }
}

/// The global packages the npm at `npm` lists. `first_in_path` goes before the PATH this program
/// passes on: Homebrew's `npm` starts with `#!/usr/bin/env node`, and the `node` it came with sits
/// in its directory. `None` when npm did not say: it did not start, ran past `limit`, or printed
/// an error or something other than its JSON.
fn npm_global(
    machine: &Machine,
    npm: &Path,
    first_in_path: Option<&Path>,
    limit: Duration,
) -> Option<Vec<Package>> {
    // Vite+'s `npm` is a shim: it runs the Node.js that the directory it runs in asks for, and
    // downloads that version first when it is missing. Toolup asks it from the home directory,
    // and only once that Node.js is there.
    let dir = match vite_plus::shim(machine, npm) {
        None => None,
        Some(vp) => match vite_plus::current(&vp, machine) {
            Ok(current) if current.installed => Some(machine.home.as_path()),
            Ok(_) => return Some(Vec::new()),
            // That Node.js may be there, and its npm may have packages: nobody asked it.
            Err(_) => return None,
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
    let output = process::run_in(npm, &args, &env, dir, limit)?;
    let json: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(&output.stdout).ok()?;
    // npm leaves `dependencies` out when it has no global package. An error may stand beside
    // them (a package's own dependencies do not fit) or in their place. `ENOENT` says that the
    // directory for global packages is not there yet, so it holds none.
    let dependencies = json
        .get("dependencies")
        .and_then(|listed| listed.as_object());
    let error = json.get("error").map(|error| &error["code"]);
    if dependencies.is_none() && error.is_some_and(|code| code != "ENOENT") {
        return None;
    }
    let packages = dependencies
        .into_iter()
        .flatten()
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
                cask: false,
                installed_at: location.as_deref().and_then(changed_at),
                needs: Vec::new(),
                location,
            }
        });
    Some(packages.collect())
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
    use super::*;
    use crate::machine::Arch;

    const LISTED: &str =
        r#"{"name": "lib", "dependencies": {"@google/gemini-cli": {"version": "0.74.1"}}}"#;

    /// A machine whose npm runs `lines`: a shell script here, a batch file on Windows.
    fn with_npm(root: &Path, lines: &[&str]) -> Machine {
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let npm = bin.join("npm");
            std::fs::write(&npm, format!("#!/bin/sh\n{}\n", lines.join("\n"))).unwrap();
            std::fs::set_permissions(&npm, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        #[cfg(not(unix))]
        {
            let text = format!("@echo off\r\n{}\r\n", lines.join("\r\n"));
            std::fs::write(bin.join("npm.cmd"), text).unwrap();
        }
        Machine {
            platform: Platform::current(),
            arch: Arch::X64,
            home: root.join("home"),
            path: vec![bin],
            pathext: vec![".cmd".to_string()],
            env: Default::default(),
        }
    }

    /// A line that prints `text`.
    fn print(text: &str) -> String {
        match cfg!(windows) {
            true => format!("echo {text}"),
            false => format!("echo '{text}'"),
        }
    }

    /// The names npm gave within `limit`, and whether an npm gave no answer.
    fn ask(machine: &Machine, limit: Duration) -> (Vec<String>, bool) {
        let npm = npm(machine, &Layout::of(machine), limit);
        let names = npm.packages.into_iter().map(|package| package.name);
        (names.collect(), npm.unanswered)
    }

    #[test]
    fn an_npm_that_is_slow_to_start_did_not_say_it_has_no_packages() {
        // The first npm after Windows starts takes longer than the later ones.
        let root = tempfile::tempdir().unwrap();
        let wait = if cfg!(windows) {
            "ping -n 3 127.0.0.1 >nul"
        } else {
            "sleep 2"
        };
        let machine = with_npm(root.path(), &[wait, &print(LISTED)]);
        assert_eq!(
            ask(&machine, Duration::from_millis(100)),
            (Vec::new(), true)
        );
        assert_eq!(
            ask(&machine, Duration::from_secs(60)),
            (vec!["@google/gemini-cli".to_string()], false)
        );
    }

    #[test]
    fn an_npm_that_prints_no_list_did_not_say_it_has_no_packages() {
        let root = tempfile::tempdir().unwrap();
        let minute = Duration::from_secs(60);
        let broken = with_npm(root.path(), &[&print("Error: Cannot find module")]);
        assert_eq!(ask(&broken, minute), (Vec::new(), true));
        // npm leaves `dependencies` out when it has no global package. That is an answer.
        let empty = with_npm(root.path(), &[&print(r#"{"name": "lib"}"#)]);
        assert_eq!(ask(&empty, minute), (Vec::new(), false));
        // npm prints an error as JSON too. A global directory that is not there yet holds nothing.
        let missing = with_npm(root.path(), &[&print(r#"{"error": {"code": "ENOENT"}}"#)]);
        assert_eq!(ask(&missing, minute), (Vec::new(), false));
        let refused = with_npm(root.path(), &[&print(r#"{"error": {"code": "EACCES"}}"#)]);
        assert_eq!(ask(&refused, minute), (Vec::new(), true));
        // With a package whose own dependencies do not fit, npm prints an error and the list.
        let unmet = LISTED.replace("{\"name\"", r#"{"error": {"code": "ELSPROBLEMS"}, "name""#);
        let unmet = with_npm(root.path(), &[&print(&unmet)]);
        let gemini = "@google/gemini-cli".to_string();
        assert_eq!(ask(&unmet, minute), (vec![gemini], false));
        // So is a machine without npm.
        let without = Machine {
            path: Vec::new(),
            platform: Platform::Windows,
            ..empty
        };
        assert_eq!(ask(&without, minute), (Vec::new(), false));
    }

    #[cfg(unix)]
    #[test]
    fn an_npm_whose_node_vite_plus_has_not_downloaded_has_no_packages() {
        // Vite+'s `npm` would download that Node.js first, so the scan does not run it.
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let mut machine = with_npm(root.path(), &[&print(LISTED)]);
        let bin = machine.home.join(".local/share/vite-plus/bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::rename(root.path().join("bin/npm"), bin.join("npm")).unwrap();
        machine.path = vec![bin.clone()];
        let minute = Duration::from_secs(60);
        let asked = |installed: bool| {
            let current = format!(
                r#"{{"node": {{"version": "26.15.0", "source": "lts", "installed": {installed}, "mode": "managed"}}}}"#
            );
            let vp = bin.join("vp");
            std::fs::write(&vp, format!("#!/bin/sh\n{}\n", print(&current))).unwrap();
            std::fs::set_permissions(&vp, std::fs::Permissions::from_mode(0o755)).unwrap();
            ask(&machine, minute)
        };
        assert_eq!(asked(false), (Vec::new(), false));
        let gemini = "@google/gemini-cli".to_string();
        assert_eq!(asked(true), (vec![gemini], false));
    }

    #[cfg(unix)]
    #[test]
    fn the_packages_of_one_npm_stand_when_the_other_does_not_answer() {
        // With no npm on PATH the scan asks Homebrew's, in `bin` here, and Vite+'s.
        use std::os::unix::fs::PermissionsExt;
        let yarn = print(r#"{"dependencies": {"yarn": {"version": "1.22.22"}}}"#);
        let (gemini, broken) = (print(LISTED), print("Error: Cannot find module"));
        let current = print(r#"{"node": {"version": "26.15.0", "installed": true}}"#);
        let cases = [
            (
                &current,
                &yarn,
                &gemini,
                vec!["yarn", "@google/gemini-cli"],
                false,
            ),
            (&current, &broken, &gemini, vec!["@google/gemini-cli"], true),
            (&current, &yarn, &broken, vec!["yarn"], true),
            // Vite+ does not say whether its npm is there, so nobody asks that npm.
            (&broken, &yarn, &gemini, vec!["@google/gemini-cli"], true),
        ];
        for (vp, vite_plus, homebrew, names, unanswered) in cases {
            let root = tempfile::tempdir().unwrap();
            let mut machine = with_npm(root.path(), &[homebrew]);
            machine.path = Vec::new();
            let prefix = root.path().display().to_string();
            machine.env.insert("HOMEBREW_PREFIX".to_string(), prefix);
            std::fs::create_dir_all(root.path().join("Cellar")).unwrap();
            let bin = machine.home.join(".local/share/vite-plus/bin");
            std::fs::create_dir_all(&bin).unwrap();
            for (name, line) in [("vp", vp), ("npm", vite_plus)] {
                let path = bin.join(name);
                std::fs::write(&path, format!("#!/bin/sh\n{line}\n")).unwrap();
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            let names: Vec<String> = names.into_iter().map(String::from).collect();
            assert_eq!(ask(&machine, Duration::from_secs(60)), (names, unanswered));
        }
    }

    #[test]
    fn a_keg_name_drops_the_revision() {
        assert_eq!(keg_version("0.9.8_1"), "0.9.8");
        assert_eq!(keg_version("15.1.0"), "15.1.0");
        assert_eq!(keg_version("2.50.1_rc"), "2.50.1_rc");
    }
}
