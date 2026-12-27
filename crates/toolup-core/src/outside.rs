//! What is installed beside the catalog's tools: the packages the catalog does not list, and the
//! commands no package manager the scan reads put where they are.
//!
//! A package has its source, so Toolup updates and uninstalls it through that source, as it does
//! an installation of a catalog tool. A package that came in as a dependency says so, and says
//! which packages need it. A command of unknown origin (a script of the user's, a binary somebody
//! downloaded) is only shown: Toolup does not run it, not even for its version.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::catalog::{Category, Platform, SourceKind, Text, Tool};
use crate::machine::Machine;
use crate::scan::{Instance, MANAGERS, Standing, ToolReport, npm_package, slashes};
use crate::sources::{self, Layout, Package};
use crate::{open, scoop, winget};

/// How many commands of unknown origin one directory may add. A directory with more, such as
/// Conda's `bin`, is one entry of its own.
const STRAYS_IN_A_DIRECTORY: usize = 100;

/// The commands rustup puts beside itself. They are rustup, under another name.
const RUSTUP: &[&str] = &[
    "cargo",
    "cargo-clippy",
    "cargo-fmt",
    "cargo-miri",
    "clippy-driver",
    "rls",
    "rust-analyzer",
    "rust-gdb",
    "rust-gdbgui",
    "rust-lldb",
    "rustc",
    "rustdoc",
    "rustfmt",
];

/// A package from a source Toolup manages that the catalog does not list.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OtherPackage {
    /// What a request, a rule and a task call the package: its source and its name,
    /// `homebrew:wget`. The id of a catalog tool holds no `:`.
    pub id: String,
    pub name: String,
    /// The commands it has.
    pub bins: Vec<String>,
    /// It came in with a package that needs it. The user did not ask for it.
    #[serde(default)]
    pub dependency: bool,
    /// The installed packages that need it, by name. Homebrew uninstalls it only when there is
    /// none left.
    #[serde(default)]
    pub needed_by: Vec<String>,
    /// When its version was installed, in seconds since 1970.
    #[serde(default)]
    pub installed_at: Option<u64>,
    /// Its page at the registry it came from, which says what it is.
    #[serde(default)]
    pub page: Option<String>,
    /// What the update check could not find out about it.
    #[serde(default)]
    pub problem: Option<String>,
    /// Two Homebrews on one Mac may both have it.
    pub instances: Vec<Instance>,
}

impl OtherPackage {
    pub fn id(source: SourceKind, name: &str) -> String {
        let source = serde_json::to_value(source).unwrap_or_default();
        format!("{}:{name}", source.as_str().unwrap_or_default())
    }

    /// The package as a tool of the catalog's shape, without an install method: an update and an
    /// uninstall go through the source an installation came from, and need none.
    pub fn as_tool(&self) -> Tool {
        Tool {
            bins: self.bins.clone(),
            ..OtherPackage::bare(self.id.clone(), self.name.clone())
        }
    }

    /// A tool of which only the id and the name are known.
    pub(crate) fn bare(id: String, name: String) -> Tool {
        Tool {
            id,
            name,
            description: Text::default(),
            homepage: String::new(),
            category: Category::Build,
            bins: Vec::new(),
            version_args: Vec::new(),
            terminal: false,
            latest: None,
            recipes: Vec::new(),
        }
    }
}

/// A command nobody the scan asks knows, or a directory of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stray {
    pub name: String,
    pub path: PathBuf,
    /// `path` with links resolved, when it is a link.
    pub real_path: Option<PathBuf>,
    /// PATH has the directory.
    pub on_path: bool,
    /// When the file last changed, in seconds since 1970.
    pub changed_at: Option<u64>,
    /// How many commands `path` holds, when it is a directory with too many to list.
    pub commands: Option<usize>,
}

/// Where the command `bin` of `package` is when PATH does not say: the directory its source links
/// commands into, else the package's own.
pub(crate) fn off_path(
    package: &Package,
    bin: &str,
    layout: &Layout,
    machine: &Machine,
) -> Option<PathBuf> {
    let place = package.location.as_deref().map(sources::real);
    let first_in = |dirs: Vec<PathBuf>| {
        let mut found = dirs
            .into_iter()
            .filter_map(|dir| machine.executable_in(&dir, bin));
        found.find(|path| {
            // Another package's command may have the same name in a directory they share.
            let place = place.as_deref();
            place.is_none_or(|place| sources::real(path).starts_with(place))
        })
    };
    match package.source {
        SourceKind::Homebrew if package.cask => {
            machine.executable_in(&sources::cask_commands(package)?, bin)
        }
        SourceKind::Homebrew => sources::homebrew_command(layout, machine, &package.name, bin),
        SourceKind::Cargo => machine.executable_in(&layout.cargo_home.join("bin"), bin),
        SourceKind::Npm => {
            // On Windows npm writes a script into its prefix, which leads to no place. A program
            // of that name is not npm's: a Node.js has its `node.exe` there, and the npm package
            // `node` adds a `node.cmd`.
            let dir = sources::npm_commands(machine, package.location.as_deref()?)?;
            let script = |path: &PathBuf| path.extension().is_some_and(|ext| ext == "cmd");
            match machine.platform {
                Platform::Windows => machine.executable_in(&dir, bin).filter(script),
                _ => first_in(vec![dir]),
            }
        }
        SourceKind::Uv => {
            let own = package.location.as_deref()?;
            let scripts = match machine.platform {
                Platform::Windows => own.join("Scripts"),
                _ => own.join("bin"),
            };
            let linked = uv_bin_dir(machine);
            match machine.platform {
                // uv copies its small starter there: it leads to no place either.
                Platform::Windows => machine
                    .executable_in(&linked, bin)
                    .or_else(|| machine.executable_in(&scripts, bin)),
                _ => first_in(vec![linked, scripts]),
            }
        }
        _ => first_in(winget::command_dirs(package.location.as_deref()?).to_vec()),
    }
}

/// Where uv links the commands of its tools.
fn uv_bin_dir(machine: &Machine) -> PathBuf {
    let named = ["UV_TOOL_BIN_DIR", "XDG_BIN_HOME"];
    let dir = named.iter().find_map(|name| machine.var(name));
    dir.map_or_else(|| machine.home.join(".local/bin"), PathBuf::from)
}

/// The packages among `packages` that `listed` does not claim for the catalog, the ones the user
/// asked for first. Every package counts for `needed_by`, the catalog's too.
pub(crate) fn packages(
    packages: Vec<Package>,
    listed: impl Fn(&Package) -> bool,
    layout: &Layout,
    machine: &Machine,
) -> Vec<OtherPackage> {
    let mut needed: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for package in &packages {
        for need in &package.needs {
            let by = needed.entry(need.clone()).or_default();
            if !by.contains(&package.name) {
                by.push(package.name.clone());
            }
        }
    }
    let mut others: Vec<OtherPackage> = Vec::new();
    for package in packages.into_iter().filter(|package| !listed(package)) {
        let id = OtherPackage::id(package.source, &package.name);
        let instance = instance(&package, layout, machine);
        if let Some(other) = others.iter_mut().find(|other| other.id == id) {
            other.dependency &= !package.requested;
            other.instances.push(instance);
            continue;
        }
        let mut needed_by = match package.source {
            SourceKind::Homebrew => needed.remove(&package.name).unwrap_or_default(),
            _ => Vec::new(),
        };
        needed_by.sort();
        others.push(OtherPackage {
            id,
            dependency: !package.requested,
            needed_by,
            installed_at: package.installed_at,
            page: page(&package, layout),
            problem: None,
            instances: vec![instance],
            name: package.name,
            bins: package.bins,
        });
    }
    others.sort_by_key(|other| {
        let source = other.instances[0].source;
        (other.dependency, source, other.name.to_lowercase())
    });
    others
}

/// The page of `package` at its registry. A formula of a third-party tap, a crate from a Git
/// repository and a linked npm package have none.
fn page(package: &Package, layout: &Layout) -> Option<String> {
    let registry = match package.source {
        SourceKind::Homebrew => {
            let tap = sources::homebrew_tap(layout, package.location.as_deref()?)?;
            tap.eq_ignore_ascii_case("homebrew/core")
        }
        _ => !package.held,
    };
    registry
        .then(|| registry_page(package.source, &package.name))
        .flatten()
}

/// The page of the package `name` at the registry of `source`.
pub(crate) fn registry_page(source: SourceKind, name: &str) -> Option<String> {
    match source {
        SourceKind::Homebrew => Some(format!("https://formulae.brew.sh/formula/{name}")),
        SourceKind::Npm => Some(format!("https://www.npmjs.com/package/{name}")),
        SourceKind::Cargo => Some(format!("https://crates.io/crates/{name}")),
        SourceKind::Uv => Some(format!("https://pypi.org/project/{name}/")),
        _ => None,
    }
}

/// The one installation of `package`: its first command that is there, on PATH before off it.
fn instance(package: &Package, layout: &Layout, machine: &Machine) -> Instance {
    let place = package.location.as_deref().map(sources::real);
    let ours = |path: &PathBuf, bin: &str| match &place {
        Some(place) if machine.platform != Platform::Windows => {
            sources::real(path).starts_with(place)
        }
        _ => off_path(package, bin, layout, machine)
            .is_some_and(|known| sources::real(&known) == sources::real(path)),
    };
    let on_path = package.bins.iter().find_map(|bin| {
        let found = machine.find_all(bin);
        let at = found.iter().position(|path| ours(path, bin))?;
        Some((bin, found[at].clone(), at == 0))
    });
    let found = on_path.map(|(bin, path, first)| (bin, path, true, first));
    let found = found.or_else(|| {
        let mut bins = package.bins.iter();
        bins.find_map(|bin| Some((bin, off_path(package, bin, layout, machine)?, false, false)))
    });
    let bin = found.as_ref().map(|(bin, ..)| (*bin).clone());
    let path = found.as_ref().map(|(_, path, ..)| path.clone());
    let mut instance = Instance {
        source: package.source,
        manager: None,
        package: Some(package.name.clone()),
        version: package.version.clone(),
        bin: bin.unwrap_or_else(|| package.name.clone()),
        on_path: found.as_ref().is_some_and(|(_, _, on_path, _)| *on_path),
        active: found.is_some_and(|(_, _, _, first)| first),
        // A library has no command. Its directory stands for it.
        real_path: path.as_deref().map(sources::real).or(place),
        path,
        standing: Standing::OtherSource,
        latest: None,
        outdated: false,
        held: package.held,
        cask: package.cask,
        rule: None,
        opens: None,
    };
    instance.opens = open::opening(&package.name, false, &instance, machine.platform);
    instance
}

/// The commands in the directories where the user's own programs go that belong to no tool of
/// `tools` and no package of `packages`, the ones that changed last first.
pub(crate) fn strays(
    tools: &[ToolReport],
    packages: &[Package],
    catalog: &[Tool],
    layout: &Layout,
    machine: &Machine,
) -> Vec<Stray> {
    let mut strays = Vec::new();
    for (dir, on_path) in directories(layout, machine) {
        let mut found: Vec<Stray> = Vec::new();
        for (name, path) in machine.executables(&dir) {
            let real_path = sources::real(&path);
            if known(
                &name, &path, &real_path, tools, packages, catalog, layout, machine,
            ) {
                continue;
            }
            found.push(Stray {
                name,
                on_path,
                changed_at: sources::changed_at(&path),
                real_path: (real_path != path).then_some(real_path),
                path,
                commands: None,
            });
        }
        if found.len() > STRAYS_IN_A_DIRECTORY {
            found = vec![Stray {
                name: dir.file_name().map_or_else(
                    || dir.display().to_string(),
                    |name| name.to_string_lossy().into_owned(),
                ),
                on_path,
                changed_at: sources::changed_at(&dir),
                real_path: None,
                commands: Some(found.len()),
                path: dir,
            }];
        }
        strays.extend(found);
    }
    strays.sort_by(|a: &Stray, b| {
        let newest_first = b.changed_at.cmp(&a.changed_at);
        newest_first.then_with(|| a.name.cmp(&b.name))
    });
    strays
}

/// The directories to look for commands of unknown origin in, and whether PATH has each: the ones
/// on PATH in the home directory, `/usr/local`, `/opt` and Homebrew's prefix, and the usual ones
/// that a window started from the Dock does not find on its PATH. The system's own stay out.
fn directories(layout: &Layout, machine: &Machine) -> Vec<(PathBuf, bool)> {
    let home = &machine.home;
    let prefixes: Vec<&Path> = layout
        .cellars
        .iter()
        .filter_map(|cellar| cellar.parent())
        .collect();
    let mut roots: Vec<PathBuf> = vec![sources::real(home)];
    let mut usual: Vec<PathBuf> = [".local/bin", "bin", "go/bin", ".bun/bin", ".deno/bin"]
        .iter()
        .map(|dir| home.join(dir))
        .collect();
    usual.push(layout.cargo_home.join("bin"));
    usual.extend(sources::go_commands(machine));
    if machine.platform != Platform::Windows {
        roots.extend(["/usr/local", "/opt"].map(PathBuf::from));
        roots.extend(prefixes.iter().map(|prefix| prefix.to_path_buf()));
        usual.push(PathBuf::from("/usr/local/bin"));
        usual.extend(prefixes.iter().map(|prefix| prefix.join("bin")));
    }
    if machine.platform == Platform::Macos {
        // `pip install --user` with a Python of the system's or of python.org.
        let versions = sources::subdirectories(&home.join("Library/Python"));
        usual.extend(versions.into_iter().map(|version| version.join("bin")));
    }
    // Scoop and WinGet write a starter for each command of theirs into one directory.
    let mut theirs: Vec<PathBuf> = winget::links(machine)
        .iter()
        .map(|dir| sources::real(dir))
        .collect();
    if machine.platform == Platform::Windows {
        theirs.extend(scoop::root(machine).map(|root| sources::real(&root.join("shims"))));
        theirs.push(sources::real(
            &machine
                .expand("%LOCALAPPDATA%")
                .join("Microsoft/WindowsApps"),
        ));
    }

    let mut seen: Vec<PathBuf> = Vec::new();
    let on_path = machine.path.iter().map(|dir| (dir.clone(), true));
    let usual = usual.into_iter().map(|dir| (dir, false));
    on_path
        .chain(usual)
        .filter(|(dir, _)| {
            let real = sources::real(dir);
            let ours = roots.iter().any(|root| real.starts_with(root)) && !theirs.contains(&real);
            let new = ours && !seen.contains(&real);
            if new {
                seen.push(real);
            }
            new
        })
        .collect()
}

/// Whether something the scan reads put the command `name` at `path`.
#[allow(clippy::too_many_arguments)]
fn known(
    name: &str,
    path: &Path,
    real_path: &Path,
    tools: &[ToolReport],
    packages: &[Package],
    catalog: &[Tool],
    layout: &Layout,
    machine: &Machine,
) -> bool {
    let dir = path.parent().map(sources::real);
    // A tool of the catalog, and the other commands it has in the same directory (`uvx`).
    let of_tool = tools.iter().any(|report| {
        let has = |tool: &&Tool| tool.id == report.id && tool.bins.iter().any(|bin| bin == name);
        let beside = catalog.iter().any(|tool| has(&tool));
        report.instances.iter().any(|instance| {
            let same = instance.real_path.as_deref() == Some(real_path);
            let place = instance.path.as_deref().and_then(Path::parent);
            same || (beside && place.map(sources::real) == dir)
        })
    });
    if of_tool {
        return true;
    }
    if packages
        .iter()
        .any(|package| sources::links(package, name, dir.as_deref()))
    {
        return true;
    }
    // Homebrew's own files, a formula's, and a command of an app from a cask.
    let homebrew = layout.cellars.iter().any(|cellar| {
        let prefix = cellar.parent().unwrap_or(cellar);
        let kept = [
            cellar.clone(),
            prefix.join("Caskroom"),
            prefix.join("Library"),
        ];
        kept.iter().any(|kept| real_path.starts_with(kept)) || path == prefix.join("bin/brew")
    });
    if homebrew
        || real_path.starts_with(&layout.uv_tools)
        || real_path.starts_with(&layout.toolup_data)
    {
        return true;
    }
    if dir.as_ref() == Some(&layout.cargo_home.join("bin")) {
        let crates = |package: &Package| {
            package.source == SourceKind::Cargo && package.bins.iter().any(|bin| bin == name)
        };
        let rustup = || machine.executable_in(&layout.cargo_home.join("bin"), "rustup");
        if packages.iter().any(crates) || (RUSTUP.contains(&name) && rustup().is_some()) {
            return true;
        }
    }
    // A command npm linked. A folder `npm link` put among the packages has its files elsewhere.
    let linked = packages.iter().any(|package| {
        let location = package.location.as_deref();
        let commands = || sources::npm_commands(machine, location?);
        package.source == SourceKind::Npm
            && package.bins.iter().any(|bin| bin == name)
            && commands().map(|commands| sources::real(&commands)) == dir
    });
    if linked {
        return true;
    }
    // A global package of an npm the scan did not ask is listed by its path.
    if let Some(owner) = npm_package(real_path) {
        let same =
            |package: &Package| package.source == SourceKind::Npm && package.name == owner.name;
        return packages.iter().any(same);
    }
    // npm and Corepack's commands come with a Node.js. A version manager keeps the others, and an
    // app its own.
    let texts = [slashes(path), slashes(real_path)];
    let kept = |marker: &str| texts.iter().any(|text| text.contains(marker));
    kept("/lib/node_modules/npm/")
        || kept("/lib/node_modules/corepack/")
        || kept(".app/Contents/")
        || MANAGERS
            .iter()
            .any(|(_, markers)| markers.iter().any(|marker| kept(marker)))
}
