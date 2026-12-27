//! Finding what is installed: which catalog tools are on PATH, where each came from, what else
//! the package managers report, and what is wrong with the installations (`diagnose`).

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::catalog::{Catalog, Category, Component, Method, Platform, Recipe, SourceKind, Tool};
use crate::diagnose::{self, Finding};
use crate::machine::Machine;
use crate::open::{self, Opening};
use crate::outside::{self, OtherPackage, Stray};
use crate::rules::{self, Rule};
use crate::sources::{self, Layout, Package};
use crate::{direct, process, scoop, version, vite_plus, winget};

/// How many version checks run at once.
const PROBES: usize = 8;
/// How long a tool gets to print its version, each time the scan asks.
const PROBE_LIMIT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub platform: Platform,
    /// The user's home directory, which the interface shortens to `~` in paths.
    pub home: PathBuf,
    /// The catalog tools found on this machine, by name.
    pub tools: Vec<ToolReport>,
    /// What package managers installed that the catalog does not list: the packages the user
    /// asked for, then the ones that came in with them.
    pub others: Vec<OtherPackage>,
    /// Commands of unknown origin.
    #[serde(default)]
    pub strays: Vec<Stray>,
    pub elapsed_ms: u64,
    /// The update check ran on this report (`latest::check`).
    #[serde(default)]
    pub checked: bool,
    /// What the update check could not find out, one line per source or tool.
    #[serde(default)]
    pub problems: Vec<String>,
    /// What is wrong with the installations: a command PATH resolves to an older version than
    /// another installation has, and a tool installed more than once (`diagnose`).
    #[serde(default)]
    pub findings: Vec<Finding>,
    /// The tools whose Vite+ shim would download a version at its next run, by id. Such a shim
    /// is no installation.
    #[serde(default)]
    pub pending: Vec<Pending>,
    /// The sources that did not say what they installed. Their packages are missing here.
    #[serde(default)]
    pub unanswered: Vec<SourceKind>,
}

/// A version of Node.js or a package manager that Vite+'s shim runs from the home directory, and
/// that Vite+ has not downloaded yet: the default follows the newest release, and one came out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pending {
    pub tool: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolReport {
    pub id: String,
    pub name: String,
    pub category: Category,
    /// The source of the recommended install method on this machine. `None` when the catalog
    /// has no install method here.
    pub recipe_source: Option<SourceKind>,
    /// In PATH order. The first one on PATH is the active one.
    pub instances: Vec<Instance>,
}

/// One installation of a tool.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Instance {
    pub source: SourceKind,
    /// The version manager's name when `source` is `manager`.
    pub manager: Option<String>,
    /// The package name in the source's package manager.
    pub package: Option<String>,
    pub version: Option<String>,
    pub bin: String,
    /// Where the executable is. `None` for a package whose executable the scan did not find.
    pub path: Option<PathBuf>,
    /// PATH has the executable.
    pub on_path: bool,
    /// `path` with links resolved.
    pub real_path: Option<PathBuf>,
    /// PATH resolves the tool's command to this installation.
    pub active: bool,
    pub standing: Standing,
    /// The newest version this installation's source offers. Set by the update check.
    #[serde(default)]
    pub latest: Option<String>,
    /// The source offers a newer version than the one installed.
    #[serde(default)]
    pub outdated: bool,
    /// The source keeps this installation where it is (a crate built from a Git repository or a
    /// folder, a uv tool installed with a version constraint): Toolup offers no update for it.
    #[serde(default)]
    pub held: bool,
    /// `package` is a Homebrew cask: `brew` takes its name with `--cask`.
    #[serde(default)]
    pub cask: bool,
    /// The user's rule about its updates, while the rule is in force (`rules`): Toolup offers
    /// no update for it.
    #[serde(default)]
    pub rule: Option<Rule>,
    /// What opening it does (`open`). `None`: Toolup does not open it.
    #[serde(default)]
    pub opens: Option<Opening>,
}

impl Instance {
    pub fn place(&self) -> Place {
        Place {
            source: self.source,
            package: self.package.clone(),
            path: self.path.clone(),
        }
    }
}

/// What tells one installation of a tool from the others, from one scan to the next.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub source: SourceKind,
    pub package: Option<String>,
    pub path: Option<PathBuf>,
}

/// What Toolup may do with an installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Standing {
    /// Installed by one of the install methods the catalog offers on this machine.
    Recommended,
    /// From a source Toolup manages, and none of those methods'.
    OtherSource,
    /// Shown only: Toolup neither updates nor uninstalls it.
    ReadOnly,
}

impl Report {
    /// The name and the installations of what a request calls `id`: a tool of the catalog, or a
    /// package the catalog does not list.
    pub fn installed(&self, id: &str) -> Option<(&str, &[Instance])> {
        let tool = self.tools.iter().find(|tool| tool.id == id);
        let tool = tool.map(|tool| (tool.name.as_str(), &tool.instances[..]));
        tool.or_else(|| {
            let other = self.other(id)?;
            Some((other.name.as_str(), &other.instances[..]))
        })
    }

    /// The package the catalog does not list with this id.
    pub fn other(&self, id: &str) -> Option<&OtherPackage> {
        self.others.iter().find(|other| other.id == id)
    }

    /// Every installation, with the id of its tool or its package.
    pub(crate) fn instances_mut(&mut self) -> impl Iterator<Item = (&str, &mut Instance)> {
        let tools = self.tools.iter_mut().flat_map(|tool| {
            let id = tool.id.as_str();
            tool.instances.iter_mut().map(move |found| (id, found))
        });
        tools.chain(self.others.iter_mut().flat_map(|other| {
            let id = other.id.as_str();
            other.instances.iter_mut().map(move |found| (id, found))
        }))
    }
}

/// Scans `machine` for the tools of `catalog`. An installation the user pinned has its rule.
pub fn scan(catalog: &Catalog, machine: &Machine) -> Report {
    let limits = Limits {
        npm: sources::NPM_LIMIT,
        version: PROBE_LIMIT,
    };
    scan_within(catalog, machine, limits)
}

/// How long the programs a scan runs have to answer.
#[derive(Clone, Copy)]
struct Limits {
    /// npm, to list its packages.
    npm: Duration,
    /// A tool, to print its version.
    version: Duration,
}

/// `scan`, with other limits.
fn scan_within(catalog: &Catalog, machine: &Machine, limits: Limits) -> Report {
    let started = Instant::now();
    let layout = Layout::of(machine);
    std::thread::scope(|scope| {
        // Asking npm starts Node.js, which takes longer than reading the other sources' records,
        // and WinGet may open its source's index first. Only the last steps need their answers,
        // so they run beside them. The update check says what WinGet could not answer.
        let npm = scope.spawn(|| sources::npm(machine, &layout, limits.npm));
        let winget = scope.spawn(|| {
            let installed = winget::installed(machine).unwrap_or_default();
            winget::packages(catalog, &installed)
        });
        let packages = sources::records(&layout, machine);
        let mut unanswered = Vec::new();
        let version = limits.version;
        let (tools, packages, pending) = find(catalog, machine, &layout, packages, version, || {
            // An npm thread that panicked gave no answer either.
            let npm = npm.join().unwrap_or(sources::Npm {
                packages: Vec::new(),
                unanswered: true,
            });
            if npm.unanswered {
                unanswered.push(SourceKind::Npm);
            }
            let mut late = npm.packages;
            late.extend(winget.join().unwrap_or_default());
            late
        });
        let mut report = finish(catalog, machine, &layout, tools, packages, started);
        report.pending = pending;
        report.unanswered = unanswered;
        // The update check says so when the rules do not read.
        let _ = rules::apply(&mut report, machine);
        report
    })
}

/// Finds the catalog's tools. `late` yields the packages of sources that answer slowly: it is
/// called once the executables on PATH have been placed. `limit` is the time a tool has to print
/// its version: one that does not answer in it is asked once more, after `late`.
fn find(
    catalog: &Catalog,
    machine: &Machine,
    layout: &Layout,
    mut packages: Vec<Package>,
    limit: Duration,
    late: impl FnOnce() -> Vec<Package>,
) -> (Vec<ToolReport>, Vec<Package>, Vec<Pending>) {
    let mut found_tools: Vec<(&Tool, Vec<Instance>)> = Vec::new();
    for tool in catalog.tools() {
        let methods: Vec<&Method> = tool
            .recipes_for(machine.platform)
            .map(|recipe| &recipe.method)
            .collect();
        let mut instances = Vec::new();
        let on_path = tool
            .bins
            .iter()
            .map(|bin| (bin, machine.find_all(bin)))
            .find(|(_, paths)| !paths.is_empty());
        let mut candidates: Vec<(&String, PathBuf, bool)> = on_path
            .into_iter()
            .flat_map(|(bin, paths)| paths.into_iter().map(move |path| (bin, path, true)))
            .collect();
        // An install script may put the tool in a directory that is not on PATH, or not yet on
        // the PATH this program started with.
        for script in methods.iter().filter_map(|method| match method {
            Method::Script(script) => Some(script),
            _ => None,
        }) {
            for dir in &script.bin_dirs {
                let dir = machine.expand(dir);
                let found = tool
                    .bins
                    .iter()
                    .find_map(|bin| Some((bin, machine.executable_in(&dir, bin)?)));
                candidates.extend(found.map(|(bin, path)| (bin, path, false)));
            }
        }
        // So does Go's own package. No recipe of the catalog uses it.
        if tool.id == "go"
            && let Some(dir) = sources::go_commands(machine)
            && let Some(path) = machine.executable_in(&dir, &tool.bins[0])
        {
            candidates.push((&tool.bins[0], path, false));
        }
        // So does Vite+'s, for its shims of the tools it installs.
        if methods
            .iter()
            .any(|method| matches!(method, Method::VitePlus(_)))
        {
            let dir = vite_plus::home(machine).join("bin");
            let found = tool
                .bins
                .iter()
                .find_map(|bin| Some((bin, machine.executable_in(&dir, bin)?)));
            candidates.extend(found.map(|(bin, path)| (bin, path, false)));
        }
        // So does a cask, into Homebrew's `bin`: a window from the Dock may not have it on PATH.
        for cask in packages.iter().filter(|package| package.cask) {
            let found = sources::cask_commands(cask).and_then(|dir| {
                let mut ours = tool.bins.iter().filter(|bin| cask.bins.contains(*bin));
                ours.find_map(|bin| Some((bin, machine.executable_in(&dir, bin)?)))
            });
            candidates.extend(found.map(|(bin, path)| (bin, path, false)));
        }
        // WinGet adds the directory it links portable packages into to the PATH of programs
        // started after the install.
        if methods
            .iter()
            .any(|method| matches!(method, Method::Winget(_)))
        {
            for dir in winget::links(machine) {
                let found = tool
                    .bins
                    .iter()
                    .find_map(|bin| Some((bin, machine.executable_in(&dir, bin)?)));
                candidates.extend(found.map(|(bin, path)| (bin, path, false)));
            }
        }
        // So may Toolup: the bin directory of the binaries it installs may not be on PATH.
        if let Some(receipt) = direct::receipt(&direct::dir(machine, &tool.id)) {
            let linked = |bin: &String| {
                let is_bin = |link: &&PathBuf| {
                    let found = link
                        .parent()
                        .and_then(|dir| machine.executable_in(dir, bin));
                    found.as_ref() == Some(*link)
                };
                receipt.links.iter().find(is_bin)
            };
            let found = tool.bins.iter().find_map(|bin| Some((bin, linked(bin)?)));
            candidates.extend(found.map(|(bin, path)| (bin, path.clone(), false)));
        }
        let mut seen: Vec<PathBuf> = Vec::new();
        for (bin, path, on_path) in candidates {
            let real_path = sources::real(&path);
            if seen.contains(&real_path) {
                continue;
            }
            seen.push(real_path.clone());
            let origin = attribute(tool, &path, &real_path, machine, layout, &packages);
            instances.push(Instance {
                // Set once every tool is found: a method may depend on another tool.
                standing: Standing::ReadOnly,
                source: origin.source,
                manager: origin.manager,
                package: origin.package,
                version: origin.version,
                bin: bin.clone(),
                active: on_path && instances.is_empty(),
                path: Some(path),
                on_path,
                real_path: Some(real_path),
                latest: None,
                outdated: false,
                held: origin.held,
                cask: origin.cask,
                rule: None,
                opens: None,
            });
        }
        found_tools.push((tool, instances));
    }

    // Vite+ says which versions its shims run. A shim whose version it did not download is no
    // installation yet.
    let pending = keep_vite_plus(&mut found_tools, machine);

    // Ask the tools whose version no record gave, while the slow sources finish. A Vite+ shim
    // would download a version first: `vp env` answers for those. So would a shim of Corepack,
    // which comes with Node.js: its version stays unknown.
    let mut probes = Vec::new();
    for (tool_index, (tool, instances)) in found_tools.iter().enumerate() {
        for (index, instance) in instances.iter().enumerate() {
            let corepack = instance
                .real_path
                .as_deref()
                .and_then(bundled)
                .is_some_and(|package| package.name == "corepack");
            if instance.source == SourceKind::VitePlus || corepack {
                continue;
            }
            if let (None, Some(path)) = (&instance.version, &instance.path) {
                probes.push((tool_index, index, path.clone(), tool.version_args.clone()));
            }
        }
    }
    let unanswered = probe_versions(&mut found_tools, &probes, limit);
    packages.extend(late());
    // Just after Windows starts, every program is slow while npm starts for the first time. npm
    // has finished now, so a tool that ran past the limit can answer.
    probe_versions(&mut found_tools, &unanswered, limit);

    let mut tools = Vec::new();
    for (tool, mut instances) in found_tools {
        let ours = packages.iter().filter(|package| is_tool(tool, package));
        // On Windows npm writes a script for a command and uv copies a starter. Neither leads to
        // the package, but the record of npm or uv says where it is: the executable there is the
        // package's, also when the prefix is a Node.js that a version manager or Scoop keeps.
        let recorded = |source: SourceKind| {
            machine.platform == Platform::Windows
                && matches!(source, SourceKind::Npm | SourceKind::Uv)
        };
        for package in ours.clone().filter(|package| recorded(package.source)) {
            let started_by = |instance: &&mut Instance| {
                let command = || outside::off_path(package, &instance.bin, layout, machine);
                !recorded(instance.source)
                    && package.bins.contains(&instance.bin)
                    && command().map(|path| sources::real(&path)) == instance.real_path
            };
            for instance in instances.iter_mut().filter(started_by) {
                instance.source = package.source;
                instance.manager = None;
                instance.package = Some(package.name.clone());
                // An update replaces the version on record. The command may print another one:
                // Yarn and pnpm run the version that the directory they start in asks for.
                instance.version = package.version.clone().or(instance.version.take());
                instance.held = package.held;
            }
        }
        // The app of a cask may update itself, so its command says its version first.
        for package in ours.clone().filter(|package| package.cask) {
            let of_cask = |instance: &&mut Instance| {
                instance.cask && instance.package.as_deref() == Some(&package.name)
            };
            for instance in instances.iter_mut().filter(of_cask) {
                instance.version = instance.version.take().or_else(|| package.version.clone());
            }
        }
        // WinGet says where the installers of its packages put them (Git for Windows in
        // `Program Files\Git`): an executable there of unknown origin is the package's. Where
        // WinGet does not know, the package claims one in the directories installers use.
        let placed = |package: &&Package| package.location.as_deref().map(sources::real);
        let installers: Vec<PathBuf> = winget::installer_dirs(machine)
            .iter()
            .map(|dir| sources::real(dir))
            .collect();
        for package in ours
            .clone()
            .filter(|package| package.source == SourceKind::Winget)
        {
            let claimed = match placed(&package) {
                Some(location) => vec![location],
                None => installers.clone(),
            };
            let inside = |instance: &&mut Instance| {
                instance.source == SourceKind::Unknown
                    && instance
                        .real_path
                        .as_ref()
                        .is_some_and(|real| claimed.iter().any(|dir| real.starts_with(dir)))
            };
            for instance in instances.iter_mut().filter(inside) {
                instance.source = package.source;
                instance.package = Some(package.name.clone());
                instance.version = instance.version.take().or_else(|| package.version.clone());
            }
        }
        // Packages of this tool that a package manager has and PATH does not show.
        for package in ours {
            let listed = |instance: &Instance| {
                instance.source == package.source
                    && instance.package.as_deref() == Some(&package.name)
            };
            if !instances.iter().any(listed) {
                // The source's directory of commands may have it, off the PATH this program
                // started with.
                let bin = &tool.bins[0];
                let path = outside::off_path(package, bin, layout, machine);
                instances.push(Instance {
                    standing: Standing::ReadOnly,
                    source: package.source,
                    manager: None,
                    package: Some(package.name.clone()),
                    version: package.version.clone(),
                    bin: bin.clone(),
                    active: false,
                    real_path: path.as_deref().map(sources::real),
                    path,
                    on_path: false,
                    latest: None,
                    outdated: false,
                    held: package.held,
                    cask: package.cask,
                    rule: None,
                    opens: None,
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
            recipe_source: None,
            instances,
        });
    }

    // The methods a tool is offered depend on the tools found: Node.js has one method once
    // Vite+ is installed.
    let found: Vec<String> = tools.iter().map(|tool| tool.id.clone()).collect();
    let installed = |id: &str| found.iter().any(|found| found == id);
    let forbidden = vite_plus::forbidden(machine);
    for report in &mut tools {
        let Some(tool) = catalog.tool(&report.id) else {
            continue;
        };
        let offered = tool.offered(machine.platform, &installed, forbidden);
        report.recipe_source = offered.first().and_then(|recipe| recipe.method.kind());
        for instance in &mut report.instances {
            instance.standing = standing(&offered, instance);
            instance.opens = open::opening(&tool.name, tool.terminal, instance, machine.platform);
        }
    }

    tools.sort_by_key(|tool| tool.name.to_lowercase());
    (tools, packages, pending)
}

/// The installations of Node.js and the package managers that Vite+ keeps: the version its shim
/// runs from the home directory, once Vite+ has downloaded it, and whether the user set an exact
/// default, as `vp env` says. A shim whose version is not downloaded goes, and so the tool is not
/// installed: the report says which version it would download. Vite+'s `npm` without an npm of
/// Vite+'s own runs the npm that comes with Vite+'s Node.js: that one belongs to the Node.js.
/// While the shims run another Node.js first (`vp env off node`), the next installation on PATH
/// is the one that runs.
fn keep_vite_plus(found_tools: &mut [(&Tool, Vec<Instance>)], machine: &Machine) -> Vec<Pending> {
    let kept = |instance: &Instance| instance.source == SourceKind::VitePlus;
    let shim = found_tools.iter().find_map(|(_, instances)| {
        let found = instances.iter().find(|instance| kept(instance));
        found?.path.clone()
    });
    let Some(shim) = shim else {
        return Vec::new();
    };
    // Vite+ answers for the tools whose shim the scan found, and for Node.js, whose npm Vite+'s
    // `npm` may run.
    let mut components = vec![Component::Node];
    for (tool, instances) in found_tools.iter() {
        let component = component(tool, machine.platform);
        if let Some(component) = component.filter(|_| instances.iter().any(kept))
            && !components.contains(&component)
        {
            components.push(component);
        }
    }
    // `None` when `vp` does not answer: the installations stay, of an unknown version.
    let Some(state) = vite_plus::beside(machine, &shim)
        .and_then(|vp| vite_plus::state(&vp, machine, &components))
    else {
        return Vec::new();
    };
    let mut pending = Vec::new();
    for (tool, instances) in found_tools.iter_mut() {
        let Some(component) = component(tool, machine.platform) else {
            continue;
        };
        if !instances.iter().any(kept) {
            continue;
        }
        let current = state.current(component);
        let node = state.current(Component::Node);
        let bundled = match current {
            Some(current) => current.bundled(),
            None => state.listed(component).is_empty(),
        };
        if component == Component::Npm && bundled {
            let with_node = node
                .filter(|_| !state.system_first())
                .and_then(vite_plus::Current::npm);
            match with_node {
                Some(version) => {
                    for instance in instances.iter_mut().filter(|instance| kept(instance)) {
                        instance.source = SourceKind::Manager;
                        instance.manager = Some(NODE.to_string());
                        instance.version = Some(version.clone());
                    }
                }
                None => drop_shims(instances),
            }
            continue;
        }
        match current {
            Some(current) if current.installed => {}
            // The shim would download this version first.
            Some(current) => {
                let runs = match component {
                    Component::Node => !state.system_first(),
                    _ => current.mode != "system_first",
                };
                if runs && current.version != "unknown" {
                    pending.push(Pending {
                        tool: tool.id.clone(),
                        version: current.version.clone(),
                    });
                }
                drop_shims(instances);
                continue;
            }
            // Without an answer, a shim with nothing downloaded behind it is no installation.
            None if state.listed(component).is_empty() => {
                drop_shims(instances);
                continue;
            }
            None => {}
        }
        let version = current.map(|current| current.version.clone());
        let mut handed_over = false;
        for instance in instances.iter_mut().filter(|instance| kept(instance)) {
            instance.version = version.clone();
            instance.held = state.held(component);
            if component == Component::Node && state.system_first() && instance.active {
                instance.active = false;
                handed_over = true;
            }
        }
        if handed_over {
            let other = |instance: &&mut Instance| !kept(instance) && instance.on_path;
            match instances.iter_mut().find(other) {
                Some(other) => other.active = true,
                // No other Node.js on PATH: the shims fall back to Vite+'s.
                None => {
                    if let Some(kept) = instances.iter_mut().find(|instance| kept(instance)) {
                        kept.active = true;
                    }
                }
            }
        }
    }
    pending.sort_by(|a, b| a.tool.cmp(&b.tool));
    pending
}

/// Takes Vite+'s shims out of a tool's installations: the next one on PATH runs.
fn drop_shims(instances: &mut Vec<Instance>) {
    instances.retain(|instance| instance.source != SourceKind::VitePlus);
    if let Some(first) = instances.iter_mut().find(|instance| instance.on_path) {
        first.active = true;
    }
}

/// What Vite+ installs of `tool` on `platform`, when a method of the tool goes through Vite+.
fn component(tool: &Tool, platform: Platform) -> Option<Component> {
    tool.recipes_for(platform)
        .find_map(|recipe| match &recipe.method {
            Method::VitePlus(vite) => Some(vite.component),
            _ => None,
        })
}

fn finish(
    catalog: &Catalog,
    machine: &Machine,
    layout: &Layout,
    tools: Vec<ToolReport>,
    packages: Vec<Package>,
    started: Instant,
) -> Report {
    let strays = outside::strays(&tools, &packages, catalog.tools(), layout, machine);
    // A cask is an app. Only the commands the catalog lists are tools.
    let listed = |package: &Package| {
        package.cask || catalog.tools().iter().any(|tool| is_tool(tool, package))
    };
    let others = outside::packages(packages, listed, layout, machine);

    Report {
        platform: machine.platform,
        home: machine.home.clone(),
        findings: diagnose::findings(&tools),
        tools,
        others,
        strays,
        elapsed_ms: started.elapsed().as_millis() as u64,
        checked: false,
        problems: Vec::new(),
        pending: Vec::new(),
        unanswered: Vec::new(),
    }
}

/// Whether `package` installs `tool`: a recipe of the tool names it, or it ships the tool's
/// executable.
fn is_tool(tool: &Tool, package: &Package) -> bool {
    let named = |method: &Method| {
        method.kind() == Some(package.source)
            && method.package() == Some(&package.name)
            && method.is_cask() == package.cask
    };
    tool.recipes.iter().any(|recipe| named(&recipe.method)) || package.bins.contains(&tool.bins[0])
}

/// Whether an installation is one of the `offered` methods'.
fn standing(offered: &[&Recipe], instance: &Instance) -> Standing {
    if !instance.source.is_managed() {
        return Standing::ReadOnly;
    }
    let same_package = |method: &Method| match (method.package(), instance.package.as_deref()) {
        (Some(expected), Some(found)) => expected == found && method.is_cask() == instance.cask,
        _ => true,
    };
    let by = |recipe: &&Recipe| {
        recipe.method.kind() == Some(instance.source) && same_package(&recipe.method)
    };
    match offered.iter().any(by) {
        true => Standing::Recommended,
        false => Standing::OtherSource,
    }
}

struct Origin {
    source: SourceKind,
    manager: Option<String>,
    package: Option<String>,
    version: Option<String>,
    held: bool,
    cask: bool,
}

impl Origin {
    fn of(source: SourceKind) -> Origin {
        Origin {
            source,
            manager: None,
            package: None,
            version: None,
            held: false,
            cask: false,
        }
    }
}

/// Version managers, and what the paths of the executables they keep contain.
pub(crate) const MANAGERS: &[(&str, &[&str])] = &[
    // Vite+ on macOS and Linux, before 0.3.0 there, and on Windows.
    (
        "vp",
        &[
            "/.local/share/vite-plus/",
            "/.vite-plus/",
            "/AppData/Local/vite-plus/",
        ],
    ),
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
    let dir = path.parent().map(sources::real);
    // npm links the commands of a package into its own prefix, also when the prefix is a Node.js
    // that a version manager keeps. A link from anywhere else is judged by where it lies first:
    // a version manager's shim may end in a package that is the manager itself, and a Homebrew
    // formula (gemini-cli, nx) may keep an npm package inside its keg.
    let npm = npm_package(real_path);
    let linked_by_npm = |package: &&NpmPackage| {
        let prefix = &package.prefix;
        dir.as_ref()
            .is_some_and(|dir| *dir == prefix.join("bin") || dir == prefix)
    };
    if let Some(package) = npm.as_ref().filter(linked_by_npm) {
        return package.origin();
    }
    // Vite+ installs Node.js and package managers for the catalog: Toolup updates those. `VP_HOME`
    // may put its shims anywhere.
    if component(tool, machine.platform).is_some() && vite_plus::shim(machine, path).is_some() {
        return Origin::of(SourceKind::VitePlus);
    }
    let texts = [slashes(path), slashes(real_path)];
    for (manager, markers) in MANAGERS {
        // A manager keeps its own executable among its shims (`vp` in Vite+'s bin). That one is
        // the tool itself, and where it came from decides how it updates.
        if tool.bins.iter().any(|bin| bin == manager) {
            continue;
        }
        if markers
            .iter()
            .any(|marker| texts.iter().any(|text| text.contains(marker)))
        {
            // Vite+ installs Node.js and package managers for the catalog: Toolup updates those.
            if *manager == "vp" && component(tool, machine.platform).is_some() {
                return Origin::of(SourceKind::VitePlus);
            }
            return Origin {
                manager: Some(manager.to_string()),
                ..Origin::of(SourceKind::Manager)
            };
        }
    }

    // npm and Corepack come with Node.js. The commands they provide (`npm`, Corepack's `yarn`)
    // belong to that Node.js, whoever installed it: removing them would take Node.js along.
    if let Some(package) = bundled(real_path) {
        return Origin {
            manager: Some(NODE.to_string()),
            version: (package.name == "npm").then(|| package.version()).flatten(),
            ..Origin::of(SourceKind::Manager)
        };
    }
    if real_path.starts_with(&layout.toolup_data) {
        // The receipt has the version as the release names it.
        let receipt = direct::receipt(&layout.toolup_data.join("tools").join(&tool.id));
        let current =
            |receipt: &direct::Receipt| real_path.starts_with(sources::real(&receipt.dir));
        return Origin {
            version: receipt.filter(current).map(|receipt| receipt.version),
            ..Origin::of(SourceKind::Direct)
        };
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
    // A cask links the command of its app into the prefix's `bin`. The app lies outside.
    let command = path.file_name().unwrap_or_default().to_string_lossy();
    let linked_by = |package: &&Package| sources::links(package, &command, dir.as_deref());
    if let Some(package) = packages.iter().find(linked_by) {
        return Origin {
            package: Some(package.name.clone()),
            cask: true,
            ..Origin::of(SourceKind::Homebrew)
        };
    }
    if let Some(package) = npm {
        return package.origin();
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
            held: package.is_some_and(|package| package.held),
            ..Origin::of(SourceKind::Uv)
        };
    }
    // Scoop keeps an app in its own root, and a shim in `shims` for each of its commands.
    if let Some(app) = scoop::app_of(machine, path, real_path) {
        return Origin {
            package: app.name,
            version: app.version,
            ..Origin::of(SourceKind::Scoop)
        };
    }
    // WinGet keeps a portable package in a directory named by its id, and links its commands
    // into a Links directory.
    if let Some(id) = winget::portable(machine, real_path) {
        return Origin {
            package: Some(id),
            ..Origin::of(SourceKind::Winget)
        };
    }
    let Some(dir) = dir else {
        return Origin::of(SourceKind::Unknown);
    };
    if winget::links(machine)
        .iter()
        .any(|links| sources::real(links) == dir)
    {
        return Origin {
            package: winget::portable_of(machine, tool),
            ..Origin::of(SourceKind::Winget)
        };
    }
    let bin = path.file_stem().unwrap_or_default().to_string_lossy();
    if dir == layout.cargo_home.join("bin")
        && let Some(package) = packages.iter().find(|package| {
            package.source == SourceKind::Cargo && package.bins.iter().any(|b| *b == bin)
        })
    {
        return Origin {
            package: Some(package.name.clone()),
            version: package.version.clone(),
            held: package.held,
            ..Origin::of(SourceKind::Cargo)
        };
    }
    let script = tool.recipe_from(machine.platform, SourceKind::Script);
    if let Some(Method::Script(script)) = script.map(|recipe| &recipe.method)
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

/// A global npm package, placed by the path of one of its files.
pub(crate) struct NpmPackage {
    pub name: String,
    /// npm's prefix: the directory that holds `lib/node_modules` (`node_modules` on Windows).
    pub prefix: PathBuf,
    /// The package's own directory.
    dir: PathBuf,
}

impl NpmPackage {
    fn origin(&self) -> Origin {
        Origin {
            package: Some(self.name.clone()),
            version: self.version(),
            ..Origin::of(SourceKind::Npm)
        }
    }

    fn version(&self) -> Option<String> {
        let manifest = std::fs::read_to_string(self.dir.join("package.json")).ok()?;
        let manifest: serde_json::Value = serde_json::from_str(&manifest).ok()?;
        manifest["version"].as_str().map(str::to_string)
    }
}

/// The source the scan names for npm and Corepack's commands, which come with Node.js.
pub(crate) const NODE: &str = "Node.js";

/// The global npm package that owns `real_path`: `lib/node_modules/<package>` or a file under it
/// (`node_modules/<package>` in npm's directory on Windows). npm and corepack come with Node.js,
/// so the commands they provide (corepack's `pnpm`) belong to that Node.js: see [`bundled`].
pub(crate) fn npm_package(real_path: &Path) -> Option<NpmPackage> {
    global_package(real_path).filter(|package| !matches!(package.name.as_str(), "npm" | "corepack"))
}

/// npm or Corepack, which come with Node.js, when they own `real_path`.
fn bundled(real_path: &Path) -> Option<NpmPackage> {
    global_package(real_path).filter(|package| matches!(package.name.as_str(), "npm" | "corepack"))
}

fn global_package(real_path: &Path) -> Option<NpmPackage> {
    let parts: Vec<String> = real_path
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    let at = parts.iter().position(|part| part == "node_modules")?;
    let under_lib = at > 0 && parts[at - 1] == "lib";
    let in_npm_dir = at > 0 && parts[at - 1].eq_ignore_ascii_case("npm");
    let name = parts.get(at + 1)?;
    let (name, length) = match name.starts_with('@') {
        true => (format!("{name}/{}", parts.get(at + 2)?), 2),
        false => (name.clone(), 1),
    };
    let global = under_lib || in_npm_dir;
    if !global || parts.len() < at + 1 + length {
        return None;
    }
    Some(NpmPackage {
        name,
        prefix: parts[..at - usize::from(under_lib)].iter().collect(),
        dir: parts[..=at + length].iter().collect(),
    })
}

pub(crate) fn slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// A tool to ask for its version: its index, the index of its installation, the executable and
/// the version arguments.
type Probe = (usize, usize, PathBuf, Vec<String>);

/// Runs each tool with its version arguments, a few at a time, and sets the version it prints.
/// Returns the probes that got no answer within `limit`. A tool that ended without printing a
/// version did answer.
fn probe_versions(
    found_tools: &mut [(&Tool, Vec<Instance>)],
    probes: &[Probe],
    limit: Duration,
) -> Vec<Probe> {
    let next = AtomicUsize::new(0);
    let found_tools = Mutex::new(found_tools);
    let unanswered = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..PROBES.min(probes.len()) {
            scope.spawn(|| {
                while let Some(probe) = probes.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let (tool, instance, path, args) = probe;
                    let Some(output) = process::run(path, args, limit) else {
                        unanswered.lock().unwrap().push(probe.clone());
                        continue;
                    };
                    let version = version::extract(&output.stdout)
                        .or_else(|| version::extract(&output.stderr));
                    found_tools.lock().unwrap()[*tool].1[*instance].version = version;
                }
            });
        }
    });
    unanswered.into_inner().unwrap()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::machine::Arch;
    #[cfg(unix)]
    use crate::winget::Installed;

    /// A command that prints nothing, so the scan learns no version from it.
    fn executable(path: &Path) {
        script(path, "exit 0", "@exit /b 0");
    }

    /// A command that runs `sh` here and `batch` on Windows.
    fn script(path: &Path, sh: &str, batch: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = match cfg!(windows) {
            true => format!("{batch}\r\n"),
            false => format!("#!/bin/sh\n{sh}\n"),
        };
        std::fs::write(path, text).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    /// A Windows machine with `path` on PATH.
    fn windows(home: PathBuf, path: Vec<PathBuf>) -> Machine {
        Machine {
            platform: Platform::Windows,
            arch: Arch::X64,
            home,
            path,
            pathext: vec![".exe".to_string(), ".cmd".to_string()],
            env: BTreeMap::new(),
        }
    }

    fn package(source: SourceKind, name: &str, bin: &str, location: PathBuf) -> Package {
        std::fs::create_dir_all(&location).unwrap();
        Package {
            source,
            name: name.to_string(),
            version: Some("1.2.3".to_string()),
            bins: vec![bin.to_string()],
            requested: true,
            held: false,
            cask: false,
            location: Some(location),
            installed_at: None,
            needs: Vec::new(),
        }
    }

    /// Source, package, path, on PATH, active: what the scan says of each installation of `id`.
    type Found = (SourceKind, Option<String>, Option<PathBuf>, bool, bool);

    fn installations(
        machine: &Machine,
        id: &str,
        records: Vec<Package>,
        late: Vec<Package>,
    ) -> Vec<Found> {
        let layout = Layout::of(machine);
        let (tools, _, _) = find(
            Catalog::builtin(),
            machine,
            &layout,
            records,
            PROBE_LIMIT,
            || late,
        );
        let tool = tools.iter().find(|tool| tool.id == id).unwrap();
        let instances = tool.instances.iter();
        instances
            .map(|i| {
                let package = i.package.clone();
                (i.source, package, i.path.clone(), i.on_path, i.active)
            })
            .collect()
    }

    #[test]
    fn a_script_npm_wrote_into_its_prefix_on_windows_is_the_packages() {
        // On Windows npm writes `gemini.cmd` into its prefix. It is no link, so its path does not
        // lead to the package.
        let root = tempfile::tempdir().unwrap();
        let prefix = root.path().join("npm-prefix");
        let gemini = prefix.join("gemini.cmd");
        executable(&gemini);
        let name = "@google/gemini-cli";
        let modules = prefix.join("node_modules");
        let npm = || {
            let location = modules.join("@google").join("gemini-cli");
            vec![package(SourceKind::Npm, name, "gemini", location)]
        };
        let machine = windows(root.path().join("home"), vec![prefix.clone()]);
        let from_npm = |on_path: bool, active: bool| {
            let (package, path) = (Some(name.to_string()), Some(gemini.clone()));
            (SourceKind::Npm, package, path, on_path, active)
        };
        assert_eq!(
            installations(&machine, "gemini-cli", Vec::new(), npm()),
            [from_npm(true, true)]
        );

        // A `gemini` elsewhere on PATH is not npm's, and shadows the one that is.
        let scripts = root.path().join("scripts");
        let own = scripts.join("gemini.cmd");
        executable(&own);
        let machine = windows(root.path().join("home"), vec![scripts, prefix.clone()]);
        assert_eq!(
            installations(&machine, "gemini-cli", Vec::new(), npm()),
            [
                (SourceKind::Unknown, None, Some(own), true, true),
                from_npm(true, false)
            ]
        );
    }

    #[test]
    fn npms_record_on_windows_says_the_version_and_that_a_package_is_held() {
        // The command may run another version than the one npm installed, as Yarn and pnpm do in
        // a project that names one. An update replaces the one npm installed.
        let root = tempfile::tempdir().unwrap();
        let prefix = root.path().join("npm-prefix");
        script(&prefix.join("gemini.cmd"), "echo 9.9.9", "@echo 9.9.9");
        let location = prefix.join("node_modules").join("@google/gemini-cli");
        let mut linked = package(SourceKind::Npm, "@google/gemini-cli", "gemini", location);
        linked.held = true;
        let machine = windows(root.path().join("home"), vec![prefix]);
        let layout = Layout::of(&machine);
        let catalog = Catalog::builtin();
        let (tools, _, _) = find(catalog, &machine, &layout, Vec::new(), PROBE_LIMIT, || {
            vec![linked]
        });
        let gemini = tools.iter().find(|tool| tool.id == "gemini-cli").unwrap();
        let found: Vec<_> = gemini
            .instances
            .iter()
            .map(|i| (i.source, i.version.as_deref(), i.held))
            .collect();
        assert_eq!(found, [(SourceKind::Npm, Some("1.2.3"), true)]);
    }

    #[test]
    fn npm_on_windows_has_its_scripts_in_a_node_that_something_else_keeps() {
        // fnm's Node.js and Scoop's are npm's prefix too. `node.exe` there is theirs, also when
        // the npm package `node` is installed.
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        let fnm = home.join("AppData").join("Local/fnm_multishells/1_2");
        let scoop = home.join("scoop").join("apps/nodejs/26.1.0");
        let sources = [(&fnm, SourceKind::Manager), (&scoop, SourceKind::Scoop)];
        for (prefix, keeper) in sources {
            let (node, yarn) = (prefix.join("node.exe"), prefix.join("yarn.cmd"));
            executable(&node);
            executable(&yarn);
            let modules = prefix.join("node_modules");
            let npm = || {
                ["node", "yarn"]
                    .map(|name| package(SourceKind::Npm, name, name, modules.join(name)))
                    .to_vec()
            };
            let machine = windows(home.clone(), vec![prefix.clone()]);
            let app = (keeper == SourceKind::Scoop).then(|| "nodejs".to_string());
            assert_eq!(
                installations(&machine, "node", Vec::new(), npm()),
                [
                    (keeper, app, Some(node), true, true),
                    (
                        SourceKind::Npm,
                        Some("node".to_string()),
                        None,
                        false,
                        false
                    )
                ]
            );
            let name = Some("yarn".to_string());
            assert_eq!(
                installations(&machine, "yarn", Vec::new(), npm()),
                [(SourceKind::Npm, name, Some(yarn), true, true)]
            );
        }
    }

    #[test]
    fn the_starter_uv_copies_on_windows_is_the_packages() {
        // uv copies a small program into `~/.local/bin` for each command of a tool.
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        let bin = home.join(".local/bin");
        let starter = bin.join("pre-commit.exe");
        executable(&starter);
        let mut machine = windows(home, vec![bin]);
        let tools = root.path().join("uv-tools");
        machine
            .env
            .insert("UV_TOOL_DIR".to_string(), tools.display().to_string());
        let location = tools.join("pre-commit");
        let records = vec![package(
            SourceKind::Uv,
            "pre-commit",
            "pre-commit",
            location,
        )];
        let name = Some("pre-commit".to_string());
        assert_eq!(
            installations(&machine, "pre-commit", records, Vec::new()),
            [(SourceKind::Uv, name, Some(starter), true, true)]
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_report_says_when_npm_did_not_answer() {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        script(&bin.join("npm"), "sleep 2; echo '{}'", "");
        script(&bin.join("rg"), "echo ripgrep 15.1.0", "");
        let machine = Machine {
            platform: Platform::Linux,
            pathext: Vec::new(),
            env: BTreeMap::from([(
                "HOMEBREW_PREFIX".to_string(),
                root.path().join("brew").display().to_string(),
            )]),
            ..windows(root.path().join("home"), vec![bin])
        };
        let catalog = Catalog::builtin();
        let scan = |npm: Duration| {
            let version = PROBE_LIMIT;
            scan_within(catalog, &machine, Limits { npm, version })
        };
        let report = scan(Duration::from_millis(100));
        assert_eq!(report.unanswered, [SourceKind::Npm]);
        // The rest of the scan stands.
        assert!(report.tools.iter().any(|tool| tool.id == "ripgrep"));
        let report = scan(Duration::from_secs(60));
        assert_eq!(report.unanswered, []);
    }

    /// What a scan reads as the version of the `rg` that runs `sh`, beside an npm that runs `npm`.
    /// A tool has 2 s to print its version. Also gives how many times the scan ran `rg`.
    #[cfg(unix)]
    fn version_of(sh: &str, npm: &str) -> (Option<String>, usize) {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        script(&bin.join("npm"), npm, "");
        let asked = format!("echo asked >> \"$0.asked\"\n{sh}");
        script(&bin.join("rg"), &asked, "");
        let machine = Machine {
            platform: Platform::Linux,
            pathext: Vec::new(),
            env: BTreeMap::from([(
                "HOMEBREW_PREFIX".to_string(),
                root.path().join("brew").display().to_string(),
            )]),
            ..windows(root.path().join("home"), vec![bin.clone()])
        };
        let limits = Limits {
            npm: Duration::from_secs(60),
            version: Duration::from_secs(2),
        };
        let report = scan_within(Catalog::builtin(), &machine, limits);
        let ripgrep = report.tools.iter().find(|tool| tool.id == "ripgrep");
        let version = ripgrep.unwrap().instances[0].version.clone();
        let asked = std::fs::read_to_string(bin.join("rg.asked")).unwrap();
        (version, asked.lines().count())
    }

    #[cfg(unix)]
    #[test]
    fn a_tool_too_slow_while_npm_starts_still_has_a_version() {
        // The first scan after Windows starts: each program takes long until npm has started.
        let npm = "sleep 3; : > \"$0.started\"; echo '{}'";
        let rg = "[ -e \"$(dirname \"$0\")/npm.started\" ] || exec sleep 60\necho ripgrep 15.1.0";
        assert_eq!(version_of(rg, npm), (Some("15.1.0".to_string()), 2));
    }

    #[cfg(unix)]
    #[test]
    fn a_tool_that_hangs_holds_the_scan_twice_and_one_without_a_version_once() {
        let started = Instant::now();
        assert_eq!(version_of("exec sleep 60", "echo '{}'"), (None, 2));
        assert!(started.elapsed() < Duration::from_secs(30));
        assert_eq!(version_of("echo ripgrep", "echo '{}'"), (None, 1));
    }

    #[cfg(unix)]
    #[test]
    fn an_app_of_scoop_is_found_through_its_shim() {
        let root = tempfile::tempdir().unwrap();
        let base = sources::real(root.path());
        let home = base.join("home");
        let shims = home.join("scoop/shims");
        let rg = home.join("scoop/apps/ripgrep/15.1.0/rg.exe");
        executable(&rg);
        executable(&shims.join("rg.exe"));
        let shim = format!("path = \"{}\"\nargs = \n", rg.display());
        std::fs::write(shims.join("rg.shim"), shim).unwrap();
        let machine = Machine {
            platform: Platform::Windows,
            arch: Arch::X64,
            home,
            path: vec![shims.clone()],
            pathext: vec![".exe".to_string()],
            env: BTreeMap::new(),
        };
        let catalog = Catalog::builtin();
        let (tools, _, _) = find(
            catalog,
            &machine,
            &Layout::of(&machine),
            Vec::new(),
            PROBE_LIMIT,
            Vec::new,
        );
        let ripgrep = tools.iter().find(|tool| tool.id == "ripgrep").unwrap();
        let found: Vec<_> = ripgrep
            .instances
            .iter()
            .map(|i| (i.source, i.package.as_deref(), i.version.as_deref()))
            .collect();
        assert_eq!(
            found,
            [(SourceKind::Scoop, Some("ripgrep"), Some("15.1.0"))]
        );
    }

    #[cfg(unix)]
    #[test]
    fn what_an_installer_from_winget_put_in_place_is_the_packages() {
        // A Windows machine like GitHub's runner: Git for Windows and the GitHub CLI's MSI in
        // Program Files, and ripgrep from Chocolatey. WinGet reports Git with the directory its
        // installer recorded, and the GitHub CLI and ripgrep without one.
        let root = tempfile::tempdir().unwrap();
        let base = sources::real(root.path());
        let program_files = base.join("Program Files");
        let chocolatey = base.join("ProgramData/chocolatey/bin");
        let git = program_files.join("Git/cmd/git.exe");
        let gh = program_files.join("GitHub CLI/gh.exe");
        let rg = chocolatey.join("rg.exe");
        for path in [&git, &gh, &rg] {
            executable(path);
        }
        let machine = Machine {
            platform: Platform::Windows,
            arch: Arch::X64,
            home: base.join("home"),
            path: [&git, &gh, &rg]
                .map(|path| path.parent().unwrap().to_path_buf())
                .to_vec(),
            pathext: vec![".exe".to_string()],
            env: BTreeMap::from([
                (
                    "LOCALAPPDATA".to_string(),
                    base.join("Local").display().to_string(),
                ),
                // As Git Bash passes it, and CI runs the scan from Git Bash.
                (
                    "PROGRAMFILES".to_string(),
                    program_files.display().to_string(),
                ),
            ]),
        };
        let reported = |id: &str, location: Option<PathBuf>| Installed {
            id: id.to_string(),
            version: Some("1.0".to_string()),
            newer: None,
            location,
        };
        let installed = [
            reported("Git.Git", Some(program_files.join("Git"))),
            reported("GitHub.cli", None),
            reported("BurntSushi.ripgrep.MSVC", None),
        ];
        let catalog = Catalog::builtin();
        let (tools, _, _) = find(
            catalog,
            &machine,
            &Layout::of(&machine),
            Vec::new(),
            PROBE_LIMIT,
            || winget::packages(catalog, &installed),
        );
        let found = |id: &str| -> Vec<(SourceKind, Option<String>, Option<PathBuf>)> {
            let tool = tools.iter().find(|tool| tool.id == id).unwrap();
            let instances = tool.instances.iter();
            instances
                .map(|i| (i.source, i.package.clone(), i.path.clone()))
                .collect()
        };
        let winget = |id: &str, path: Option<&PathBuf>| {
            (SourceKind::Winget, Some(id.to_string()), path.cloned())
        };
        assert_eq!(found("git"), [winget("Git.Git", Some(&git))]);
        assert_eq!(found("gh"), [winget("GitHub.cli", Some(&gh))]);
        // Chocolatey's directory is not one an installer puts a program in.
        assert_eq!(
            found("ripgrep"),
            [
                (SourceKind::Unknown, None, Some(rg.clone())),
                winget("BurntSushi.ripgrep.MSVC", None)
            ]
        );
    }
}
