//! Finding what is installed: which catalog tools are on PATH, where each came from, and what
//! else the package managers report.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::catalog::{Catalog, Category, Method, Platform, SourceKind, Tool};
use crate::machine::Machine;
use crate::sources::{self, Layout, Package};
use crate::{process, version};

/// How many version checks run at once.
const PROBES: usize = 8;
/// How long a tool gets to print its version.
const PROBE_LIMIT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub platform: Platform,
    /// The user's home directory, which the interface shortens to `~` in paths.
    pub home: PathBuf,
    /// The catalog tools found on this machine, by name.
    pub tools: Vec<ToolReport>,
    /// Packages the user installed through a package manager that the catalog does not list.
    pub others: Vec<OtherPackage>,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolReport {
    pub id: String,
    pub name: String,
    pub category: Category,
    /// The source of the catalog's recipe on this platform. `None` when the catalog has no
    /// install method here.
    pub recipe_source: Option<SourceKind>,
    /// In PATH order. The first one on PATH is the active one.
    pub instances: Vec<Instance>,
}

/// One installation of a tool.
#[derive(Debug, Clone, Serialize)]
pub struct Instance {
    pub source: SourceKind,
    /// The version manager's name when `source` is `manager`.
    pub manager: Option<String>,
    /// The package name in the source's package manager.
    pub package: Option<String>,
    pub version: Option<String>,
    pub bin: String,
    /// Where PATH finds the executable. `None` for a package that is installed and not on PATH.
    pub path: Option<PathBuf>,
    /// `path` with links resolved.
    pub real_path: Option<PathBuf>,
    /// PATH resolves the tool's command to this installation.
    pub active: bool,
    pub standing: Standing,
}

/// What Toolup may do with an installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Standing {
    /// Installed the way the catalog's recipe installs it.
    Recommended,
    /// From a source Toolup manages, and not the recipe's.
    OtherSource,
    /// Shown only: Toolup neither updates nor uninstalls it.
    ReadOnly,
}

#[derive(Debug, Clone, Serialize)]
pub struct OtherPackage {
    pub source: SourceKind,
    pub name: String,
    pub version: Option<String>,
    pub bins: Vec<String>,
}

/// Scans `machine` for the tools of `catalog`.
pub fn scan(catalog: &Catalog, machine: &Machine) -> Report {
    let started = Instant::now();
    let layout = Layout::of(machine);
    std::thread::scope(|scope| {
        // Asking npm starts Node.js, which takes longer than reading the other sources' records.
        // Only the last steps need its answer, so it runs beside them.
        let npm = scope.spawn(|| sources::npm(machine));
        let packages = sources::records(&layout);
        let (tools, packages) = find(catalog, machine, &layout, packages, || {
            npm.join().unwrap_or_default()
        });
        finish(catalog, machine, tools, packages, started)
    })
}

/// Finds the catalog's tools. `late` yields the packages of sources that answer slowly: it is
/// called once the executables on PATH have been placed.
fn find(
    catalog: &Catalog,
    machine: &Machine,
    layout: &Layout,
    mut packages: Vec<Package>,
    late: impl FnOnce() -> Vec<Package>,
) -> (Vec<ToolReport>, Vec<Package>) {
    let mut found_tools: Vec<(&Tool, Vec<Instance>)> = Vec::new();
    for tool in catalog.tools() {
        let recipe = tool.recipe(machine.platform).map(|recipe| &recipe.method);
        let mut instances = Vec::new();
        let found = tool
            .bins
            .iter()
            .map(|bin| (bin, machine.find_all(bin)))
            .find(|(_, paths)| !paths.is_empty());
        let mut seen: Vec<PathBuf> = Vec::new();
        for (bin, path) in found
            .into_iter()
            .flat_map(|(bin, paths)| paths.into_iter().map(move |path| (bin, path)))
        {
            let real_path = sources::real(&path);
            if seen.contains(&real_path) {
                continue;
            }
            seen.push(real_path.clone());
            let origin = attribute(tool, &path, &real_path, machine, layout, &packages);
            instances.push(Instance {
                standing: standing(recipe, origin.source, origin.package.as_deref()),
                source: origin.source,
                manager: origin.manager,
                package: origin.package,
                version: origin.version,
                bin: bin.clone(),
                active: instances.is_empty(),
                path: Some(path),
                real_path: Some(real_path),
            });
        }
        found_tools.push((tool, instances));
    }

    // Ask the tools whose version no record gave, while the slow sources finish.
    let mut probes = Vec::new();
    for (tool_index, (tool, instances)) in found_tools.iter().enumerate() {
        for (index, instance) in instances.iter().enumerate() {
            if let (None, Some(path)) = (&instance.version, &instance.path) {
                probes.push((tool_index, index, path.clone(), tool.version_args.clone()));
            }
        }
    }
    for (tool, instance, found) in probe_versions(&probes) {
        found_tools[tool].1[instance].version = found;
    }
    packages.extend(late());

    let mut tools = Vec::new();
    for (tool, mut instances) in found_tools {
        let recipe = tool.recipe(machine.platform).map(|recipe| &recipe.method);
        // Packages of this tool that a package manager has and PATH does not show.
        for package in packages.iter().filter(|package| is_tool(tool, package)) {
            let listed = |instance: &Instance| {
                instance.source == package.source
                    && instance.package.as_deref() == Some(&package.name)
            };
            if !instances.iter().any(listed) {
                instances.push(Instance {
                    standing: standing(recipe, package.source, Some(&package.name)),
                    source: package.source,
                    manager: None,
                    package: Some(package.name.clone()),
                    version: package.version.clone(),
                    bin: tool.bins[0].clone(),
                    active: false,
                    path: None,
                    real_path: None,
                });
            }
        }

        if instances.is_empty() {
            continue;
        }
        tools.push(ToolReport {
            id: tool.id.clone(),
            name: tool.name.clone(),
            category: tool.category,
            recipe_source: recipe.and_then(Method::kind),
            instances,
        });
    }

    tools.sort_by_key(|tool| tool.name.to_lowercase());
    (tools, packages)
}

fn finish(
    catalog: &Catalog,
    machine: &Machine,
    tools: Vec<ToolReport>,
    packages: Vec<Package>,
    started: Instant,
) -> Report {
    let mut others: Vec<OtherPackage> = packages
        .into_iter()
        .filter(|package| {
            package.requested && !catalog.tools().iter().any(|tool| is_tool(tool, package))
        })
        .map(|package| OtherPackage {
            source: package.source,
            name: package.name,
            version: package.version,
            bins: package.bins,
        })
        .collect();
    others.sort_by_key(|other| (other.source, other.name.to_lowercase()));

    Report {
        platform: machine.platform,
        home: machine.home.clone(),
        tools,
        others,
        elapsed_ms: started.elapsed().as_millis() as u64,
    }
}

/// Whether `package` installs `tool`: a recipe of the tool names it, or it ships the tool's
/// executable.
fn is_tool(tool: &Tool, package: &Package) -> bool {
    let named = |method: &Method| {
        method.kind() == Some(package.source) && method.package() == Some(&package.name)
    };
    tool.recipes.iter().any(|recipe| named(&recipe.method)) || package.bins.contains(&tool.bins[0])
}

fn standing(recipe: Option<&Method>, source: SourceKind, package: Option<&str>) -> Standing {
    if !source.is_managed() {
        return Standing::ReadOnly;
    }
    let same_package = |recipe: &Method| match (recipe.package(), package) {
        (Some(expected), Some(found)) => expected == found,
        _ => true,
    };
    match recipe {
        Some(recipe) if recipe.kind() == Some(source) && same_package(recipe) => {
            Standing::Recommended
        }
        _ => Standing::OtherSource,
    }
}

struct Origin {
    source: SourceKind,
    manager: Option<String>,
    package: Option<String>,
    version: Option<String>,
}

impl Origin {
    fn of(source: SourceKind) -> Origin {
        Origin {
            source,
            manager: None,
            package: None,
            version: None,
        }
    }
}

/// Version managers, and what the paths of the executables they keep contain.
const MANAGERS: &[(&str, &[&str])] = &[
    ("vp", &["/.local/share/vite-plus/"]),
    (
        "fnm",
        &["/fnm_multishells/", "/fnm/node-versions/", "/.fnm/"],
    ),
    ("mise", &["/mise/installs/", "/mise/shims/"]),
    ("rustup", &["/.rustup/toolchains/"]),
    ("nvm", &["/.nvm/versions/"]),
    ("volta", &["/.volta/"]),
];

/// Where the executable at `path` came from, judged by where it lies.
fn attribute(
    tool: &Tool,
    path: &Path,
    real_path: &Path,
    machine: &Machine,
    layout: &Layout,
    packages: &[Package],
) -> Origin {
    let texts = [slashes(path), slashes(real_path)];
    for (manager, markers) in MANAGERS {
        if markers
            .iter()
            .any(|marker| texts.iter().any(|text| text.contains(marker)))
        {
            return Origin {
                manager: Some(manager.to_string()),
                ..Origin::of(SourceKind::Manager)
            };
        }
    }

    if real_path.starts_with(&layout.toolup_data) {
        return Origin::of(SourceKind::Direct);
    }
    if let Some(package) = npm_package(real_path) {
        return package;
    }
    for cellar in &layout.cellars {
        // Cellar/<formula>/<version>/bin/<executable>
        if let Ok(inside) = real_path.strip_prefix(cellar) {
            let mut parts = inside
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned());
            return Origin {
                package: parts.next(),
                version: parts.next().map(|keg| sources::keg_version(&keg)),
                ..Origin::of(SourceKind::Homebrew)
            };
        }
    }
    if let Ok(inside) = real_path.strip_prefix(&layout.uv_tools) {
        let name = inside
            .components()
            .next()
            .map(|part| part.as_os_str().to_string_lossy().into_owned());
        let package = packages.iter().find(|package| {
            package.source == SourceKind::Uv && Some(&package.name) == name.as_ref()
        });
        return Origin {
            package: name,
            version: package.and_then(|package| package.version.clone()),
            ..Origin::of(SourceKind::Uv)
        };
    }
    let Some(dir) = path.parent().map(sources::real) else {
        return Origin::of(SourceKind::Unknown);
    };
    let bin = path.file_stem().unwrap_or_default().to_string_lossy();
    if dir == layout.cargo_home.join("bin")
        && let Some(package) = packages.iter().find(|package| {
            package.source == SourceKind::Cargo && package.bins.iter().any(|b| *b == bin)
        })
    {
        return Origin {
            package: Some(package.name.clone()),
            version: package.version.clone(),
            ..Origin::of(SourceKind::Cargo)
        };
    }
    if let Some(Method::Script(script)) = tool.recipe(machine.platform).map(|recipe| &recipe.method)
        && script
            .bin_dirs
            .iter()
            .any(|bin_dir| sources::real(&machine.expand(bin_dir)) == dir)
    {
        return Origin::of(SourceKind::Script);
    }
    let system: &[&str] = match machine.platform {
        Platform::Windows => &[],
        _ => &["/usr/bin", "/bin", "/usr/sbin", "/sbin"],
    };
    if system.iter().any(|system| dir == Path::new(system)) {
        return Origin::of(SourceKind::System);
    }
    Origin::of(SourceKind::Unknown)
}

/// The global npm package that owns `real_path`: a file under `lib/node_modules/<package>`
/// (`node_modules/<package>` in npm's directory on Windows).
fn npm_package(real_path: &Path) -> Option<Origin> {
    let parts: Vec<String> = real_path
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    let at = parts.iter().position(|part| part == "node_modules")?;
    let global = at > 0 && (parts[at - 1] == "lib" || parts[at - 1].eq_ignore_ascii_case("npm"));
    let name = parts.get(at + 1)?;
    let (name, length) = match name.starts_with('@') {
        true => (format!("{name}/{}", parts.get(at + 2)?), 2),
        false => (name.clone(), 1),
    };
    if !global || parts.len() <= at + 1 + length {
        return None;
    }
    let dir: PathBuf = parts[..=at + length].iter().collect();
    let manifest = std::fs::read_to_string(dir.join("package.json")).ok();
    let manifest: Option<serde_json::Value> =
        manifest.and_then(|text| serde_json::from_str(&text).ok());
    Some(Origin {
        package: Some(name),
        version: manifest.and_then(|manifest| manifest["version"].as_str().map(str::to_string)),
        ..Origin::of(SourceKind::Npm)
    })
}

fn slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Runs each tool with its version arguments, a few at a time, and reads the version it prints.
fn probe_versions(
    probes: &[(usize, usize, PathBuf, Vec<String>)],
) -> Vec<(usize, usize, Option<String>)> {
    let next = AtomicUsize::new(0);
    let found = Mutex::new(Vec::with_capacity(probes.len()));
    std::thread::scope(|scope| {
        for _ in 0..PROBES.min(probes.len()) {
            scope.spawn(|| {
                while let Some((tool, instance, path, args)) =
                    probes.get(next.fetch_add(1, Ordering::Relaxed))
                {
                    let output = process::run(path, args, PROBE_LIMIT);
                    let version = output.and_then(|output| {
                        version::extract(&output.stdout)
                            .or_else(|| version::extract(&output.stderr))
                    });
                    found.lock().unwrap().push((*tool, *instance, version));
                }
            });
        }
    });
    found.into_inner().unwrap()
}
