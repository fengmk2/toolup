//! Installing, updating and uninstalling: what would run, and running it.
//!
//! A [`Plan`] lists the commands and the deletions of one action on one tool, so the interface
//! can show them before anything runs. [`Tasks`] runs plans and keeps what each one printed. The
//! tasks of one source run one at a time, in the order they were added: package managers do not
//! take two commands at once. Tasks of different sources run side by side. A task that ended
//! goes to the history ([`crate::history`]), and [`again`] asks for a failed one once more.
//!
//! An official binary has no command to run: Toolup downloads, verifies and places it itself
//! ([`crate::direct`]), as one step of a plan. When PATH does not have the directory its command
//! goes to, the plan offers the line that puts it there ([`crate::shell`]), and the request says
//! whether the user took the offer.
//!
//! The user's settings ([`crate::settings`]) shape a plan and its run. A command that installs
//! from a registry whose mirror is on names the mirror, in its arguments or its variables, so the
//! plan shows it. Every command runs with the proxy the user set.
//!
//! A migration replaces an installation from another source by the catalog's own. It installs
//! first, checks that the new installation is there and runs, and only then uninstalls the old
//! one through the source it came from. When the install fails, the old installation stays.
//!
//! A package the catalog does not list ([`crate::outside`]) has no install method. Toolup updates
//! and uninstalls it through its source, and leaves one that another package needs.
//!
//! A tool may have several install methods on a platform ([`methods`]): Node.js, pnpm and Bun
//! through Vite+, or another. The request names the one the user picked. The method through Vite+
//! installs Vite+ first when the machine does not have it.

use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::account_path;
use crate::catalog::{self, Catalog, Method, Recipe, SourceKind, Tool};
use crate::direct::{self, Download, Stop, Unfit};
use crate::history::{self, History, Record};
use crate::latest::Web;
use crate::machine::Machine;
use crate::manifest;
use crate::outside::OtherPackage;
use crate::scan::{self, Instance, Place, Report, Standing, ToolReport};
use crate::settings::{MIRRORS, Mirrors, Settings};
use crate::shell::{self, PathLine};
use crate::vite_plus;
use crate::{latest, process, scoop, sources, version, winget};

/// How long a command gets to end after it was asked to, before it is killed.
const GRACE: Duration = Duration::from_secs(5);
/// How long a new installation gets to print its version.
const VERIFY_LIMIT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Install,
    Update,
    Uninstall,
    /// Install the catalog's way, then uninstall one installation from another source.
    Migrate,
}

/// What the user asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub action: Action,
    /// The tool's id, or the id of a package the catalog does not list (`homebrew:wget`).
    pub tool: String,
    /// Which installation of the tool, by its place in the report. Not for an install.
    #[serde(default)]
    pub instance: Option<usize>,
    /// The user's answer to the plan's offer to put the bin directory on PATH. `None`: as the
    /// user answered the last time, and yes before the first answer.
    #[serde(default)]
    pub path: Option<bool>,
    /// The install method the user picked, by its place in the tool's `recipes`. For an install
    /// or a migration. `None`: the recommended one.
    #[serde(default)]
    pub recipe: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Step {
    /// A command, run without a shell. `env`: variables the command gets beside the ones of
    /// this program, which point a package manager at a mirror.
    Run {
        program: String,
        args: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        env: Vec<(String, String)>,
        /// The directory of a package manager that PATH does not have, which the command gets
        /// first in its PATH. An npm script starts with `#!/usr/bin/env node`, and the `node` it
        /// was installed with sits in that directory.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        first_in_path: Option<PathBuf>,
    },
    /// A file or a directory to delete.
    Remove { path: PathBuf },
    /// A check that the catalog's installation of the tool is there and prints its version. The
    /// task stops when it is not: in a migration this stands between the install and the
    /// uninstall. The last check of a plan also says what PATH resolves the tool's command to.
    Verify { last: bool },
    /// An official binary: Toolup downloads the release file, compares its SHA-256, unpacks it
    /// and links its executables, in place of the version it installed before.
    Direct(Download),
    /// A line to add to the configuration of the user's shell, which puts the bin directory of
    /// the official binaries on PATH.
    Path { file: PathBuf, line: String },
    /// On Windows: the bin directory of the official binaries, to put first in the PATH of the
    /// user's account.
    #[serde(rename = "account_path")]
    AccountPath { dir: PathBuf },
}

impl Step {
    /// The step as one line: the command as a shell would take it, the path to delete, or the
    /// address of the release file to download.
    pub fn line(&self) -> String {
        match self {
            Step::Run {
                program, args, env, ..
            } => {
                let set = env
                    .iter()
                    .map(|(name, value)| format!("{name}={}", quote(value)));
                let words = std::iter::once(program).chain(args).map(|word| quote(word));
                set.chain(words).collect::<Vec<_>>().join(" ")
            }
            Step::Remove { path } => path.display().to_string(),
            Step::Verify { .. } => "check the new installation".to_string(),
            Step::Direct(download) => download.url(),
            Step::Path { file, line } => format!("{line} >> {}", file.display()),
            Step::AccountPath { dir } => {
                format!("{} first in Path of {}", dir.display(), account_path::SHOWN)
            }
        }
    }
}

fn quote(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_./:=@%+,~\\".contains(c);
    if !word.is_empty() && word.chars().all(plain) {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

/// Everything one action on one tool does, in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub tool: String,
    pub name: String,
    pub action: Action,
    /// The source whose commands run. Tasks of one source run one at a time.
    pub source: SourceKind,
    pub steps: Vec<Step>,
    /// Paths the commands delete, as the catalog says, for the user to read before the task
    /// starts. The task itself deletes the paths of its `Remove` steps only.
    #[serde(default)]
    pub also_deletes: Vec<PathBuf>,
    /// The installation a migration replaces.
    #[serde(default)]
    pub replaces: Option<Replaced>,
    /// The installation the plan updates, uninstalls or replaces. `None` for an install.
    #[serde(default)]
    pub target: Option<Place>,
    /// PATH does not have the directory the plan links a command into. This is the line that
    /// puts it there, and whether the plan adds it.
    #[serde(default)]
    pub path: Option<PathLine>,
    /// The proxy the user set, without its login: the plan's commands and downloads go through
    /// it.
    #[serde(default)]
    pub proxy: Option<String>,
    /// The install method of an install or a migration, by its place in the tool's `recipes`.
    #[serde(default)]
    pub recipe: Option<usize>,
}

impl Plan {
    /// The sources whose commands the plan runs: its own, and for a migration the one that
    /// uninstalls the old installation.
    fn sources(&self) -> Vec<SourceKind> {
        let old = self.replaces.as_ref().filter(|old| old.removed);
        let old = old.map(|old| old.source).filter(|old| *old != self.source);
        std::iter::once(self.source).chain(old).collect()
    }
}

/// The installation a migration replaces.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Replaced {
    pub source: SourceKind,
    pub path: Option<PathBuf>,
    /// The plan uninstalls it through its source. `false` for an installation of unknown origin:
    /// it stays, and the task says where it is.
    pub removed: bool,
}

/// Why Toolup does not offer an action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "reason", rename_all = "kebab-case")]
pub enum Refusal {
    /// The catalog has no such tool.
    UnknownTool,
    /// The catalog has no install method for the tool on this platform.
    NoRecipe,
    /// The install method needs a newer version of Toolup.
    NeedsNewerApp,
    /// The catalog took the install method back, and `why` says what for. Toolup installs and
    /// updates nothing by it. What is installed can still be uninstalled.
    Withdrawn { why: catalog::Text },
    /// The tool is installed the catalog's way already.
    AlreadyInstalled,
    /// These tools have to be installed first.
    Requires { tools: Vec<String> },
    /// The report has no such installation.
    NoInstance,
    /// Toolup shows this installation and does not manage it.
    ReadOnly,
    /// The installation does not follow the registry's latest version: a crate built from a Git
    /// repository or a folder, a uv tool installed with a version constraint.
    Held,
    /// This version of Toolup does not run this source's commands yet.
    SourceNotReady { source: SourceKind },
    /// A migration would install into the directory the old installation has its command in, and
    /// uninstalling the old one afterwards would take the new command with it.
    SamePlace,
    /// The user pinned the installation, or skipped the version the update would install.
    ByRule,
    /// Something Toolup did not put there is where the tool's command would go.
    InTheWay { path: PathBuf },
    /// The request names an install method that this machine is not offered.
    NotOffered,
    /// Vite+ keeps this Node.js or package manager and downloads it again when a shim runs:
    /// `vp env off` prefers another one, and uninstalling Vite+ removes it.
    KeptByVitePlus,
    /// These installed packages need it, so its source does not uninstall it.
    NeededBy { packages: Vec<String> },
    /// The catalog does not have the package, and the user's list does not name it.
    NotOnList,
}

/// The install methods Toolup offers for `tool` on `machine`, the recommended one first. A method
/// through Vite+ is the only one once Vite+ is installed ([`Tool::offered`]).
pub fn methods<'a>(tool: &'a Tool, machine: &Machine, report: &Report) -> Vec<&'a Recipe> {
    let installed = |id: &str| report.tools.iter().any(|found| found.id == id);
    tool.offered(machine.platform, &installed, vite_plus::forbidden(machine))
}

/// The steps of `request`, or why there are none. `report` is the scan the request refers to.
pub fn plan(
    catalog: &Catalog,
    machine: &Machine,
    report: &Report,
    request: &Request,
) -> Result<Plan, Refusal> {
    let other = report.other(&request.tool);
    // Toolup installs a package the catalog does not have when the user's list names it.
    let outside = match request.action {
        Action::Install if request.tool.contains(':') => {
            let list = manifest::keep::current(machine).list;
            Some(manifest::wanted(list.as_ref(), &request.tool).ok_or(Refusal::NotOnList)?)
        }
        _ => other.map(OtherPackage::as_tool),
    };
    let tool = catalog
        .tool(&request.tool)
        .or(outside.as_ref())
        .ok_or(Refusal::UnknownTool)?;
    plan_for(catalog, machine, report, request, tool)
}

/// The plan that installs `tool` by the method on offer. `tool` may be a package the catalog does
/// not have.
pub(crate) fn install(
    catalog: &Catalog,
    machine: &Machine,
    report: &Report,
    tool: &Tool,
) -> Result<Plan, Refusal> {
    let request = Request {
        action: Action::Install,
        tool: tool.id.clone(),
        instance: None,
        path: None,
        recipe: None,
    };
    plan_for(catalog, machine, report, &request, tool)
}

fn plan_for(
    catalog: &Catalog,
    machine: &Machine,
    report: &Report,
    request: &Request,
    tool: &Tool,
) -> Result<Plan, Refusal> {
    let other = report.other(&tool.id);
    let found = report.tools.iter().find(|found| found.id == tool.id);
    let settings = Settings::load(machine);
    let offered = methods(tool, machine, report);
    let installs = matches!(request.action, Action::Install | Action::Migrate);
    let recipe = match request.recipe.filter(|_| installs) {
        None => offered.first().copied(),
        Some(index) => Some(
            offered
                .iter()
                .copied()
                .find(|recipe| tool.index_of(recipe) == Some(index))
                .ok_or(Refusal::NotOffered)?,
        ),
    };
    let planner = Planner {
        catalog,
        tool,
        recipe,
        found,
        report,
        machine,
        mirrors: settings.mirrors,
    };
    let instance = || {
        let instances = report.installed(&tool.id).map(|(_, instances)| instances);
        request
            .instance
            .and_then(|index| instances?.get(index))
            .ok_or(Refusal::NoInstance)
    };
    let mut plan = Plan {
        tool: tool.id.clone(),
        name: tool.name.clone(),
        action: request.action,
        source: SourceKind::Unknown,
        steps: Vec::new(),
        also_deletes: Vec::new(),
        replaces: None,
        target: None,
        path: None,
        proxy: None,
        recipe: recipe
            .filter(|_| installs)
            .and_then(|recipe| tool.index_of(recipe)),
    };
    match request.action {
        Action::Install => (plan.source, plan.steps) = planner.install()?,
        Action::Update | Action::Uninstall => {
            let update = request.action == Action::Update;
            let instance = instance()?;
            if update && instance.rule.is_some() {
                return Err(Refusal::ByRule);
            }
            if let Some(other) = other
                && !update
                && !other.needed_by.is_empty()
            {
                let packages = other.needed_by.clone();
                return Err(Refusal::NeededBy { packages });
            }
            // An update of the catalog's own installation runs the method the catalog took back.
            if update && instance.standing == Standing::Recommended {
                planner.not_withdrawn(instance.source)?;
            }
            plan.target = Some(instance.place());
            (plan.source, plan.steps, plan.also_deletes) =
                planner.through_source(instance, update)?;
        }
        Action::Migrate => {
            let old = instance()?;
            plan.target = Some(old.place());
            (plan.source, plan.steps) = planner.install()?;
            // An installation of unknown origin has no source to uninstall it through.
            let uninstall = match old.source {
                SourceKind::Unknown => None,
                _ => Some(planner.through_source(old, false)?),
            };
            if uninstall.is_some() && planner.installs_beside(old) {
                return Err(Refusal::SamePlace);
            }
            plan.replaces = Some(Replaced {
                source: old.source,
                path: old.path.clone(),
                removed: uninstall.is_some(),
            });
            plan.steps.push(Step::Verify {
                last: uninstall.is_none(),
            });
            if let Some((_, steps, also_deletes)) = uninstall {
                plan.steps.extend(steps);
                plan.steps.push(Step::Verify { last: true });
                plan.also_deletes = also_deletes;
            }
        }
    }
    // A command the plan links is of use once PATH has its directory.
    let download = |step: &Step| matches!(step, Step::Direct(_));
    if let Some(at) = plan.steps.iter().position(download)
        && let Some(mut offer) = shell::offer(machine)
    {
        offer.add = request.path.unwrap_or(offer.add);
        if offer.add {
            let step = match (offer.file.clone(), offer.line.clone()) {
                (Some(file), Some(line)) => Step::Path { file, line },
                _ => Step::AccountPath {
                    dir: offer.dir.clone(),
                },
            };
            plan.steps.insert(at + 1, step);
        }
        plan.path = Some(offer);
    }
    let reaches_out = |step: &Step| matches!(step, Step::Run { .. } | Step::Direct(_));
    if plan.steps.iter().any(reaches_out) {
        plan.proxy = settings.proxy_shown();
    }
    Ok(plan)
}

/// What a plan is made from.
/// The request that asks once more for what `plan` did, on the installations of `report`.
/// `None` when the report no longer has the installation the plan worked on.
pub fn again(plan: &Plan, report: &Report) -> Option<Request> {
    let instance = match (&plan.target, plan.action) {
        (None, Action::Install) => None,
        (None, _) => return None,
        (Some(target), _) => {
            let (_, instances) = report.installed(&plan.tool)?;
            let same = |instance: &Instance| instance.place() == *target;
            Some(instances.iter().position(same)?)
        }
    };
    Some(Request {
        action: plan.action,
        tool: plan.tool.clone(),
        instance,
        path: None,
        recipe: plan.recipe,
    })
}

struct Planner<'a> {
    catalog: &'a Catalog,
    tool: &'a Tool,
    /// The install method the request asks for, among the ones offered on this machine.
    recipe: Option<&'a Recipe>,
    /// What the scan found of the tool.
    found: Option<&'a ToolReport>,
    report: &'a Report,
    machine: &'a Machine,
    /// The mirrors the user turned on.
    mirrors: Mirrors,
}

impl<'a> Planner<'a> {
    fn run(&self, program: &str, args: &[&str]) -> Step {
        let (program, first_in_path) = manager(program, self.report, self.machine);
        Step::Run {
            program,
            args: args.iter().map(|arg| arg.to_string()).collect(),
            env: Vec::new(),
            first_in_path,
        }
    }

    /// A `brew` command for a formula or a cask. One that downloads runs with the mirror of
    /// Homebrew's formula list and its bottles.
    fn brew(&self, verb: &str, package: &str, cask: bool) -> Step {
        let mut args = vec![verb];
        args.extend(cask.then_some("--cask"));
        args.push(package);
        let mut step = self.run("brew", &args);
        if let Step::Run { env, .. } = &mut step
            && verb != "uninstall"
        {
            *env = self.mirrors.homebrew_env();
        }
        step
    }

    /// The tool's method that installs from `source`: the one an installation from there updates
    /// and uninstalls by, whichever method the machine is offered.
    fn recipe_from(&self, source: SourceKind) -> Option<&'a Recipe> {
        self.tool.recipe_from(self.machine.platform, source)
    }

    /// Refuses when the catalog took back the method of `source`.
    fn not_withdrawn(&self, source: SourceKind) -> Result<(), Refusal> {
        match self
            .recipe_from(source)
            .and_then(|recipe| recipe.withdrawn.as_ref())
        {
            Some(why) => Err(Refusal::Withdrawn { why: why.clone() }),
            None => Ok(()),
        }
    }

    /// `cargo install` also moves an installed crate to the newest version. It builds the crate
    /// with the features it was installed with.
    fn cargo_install(&self, name: &str) -> Step {
        let recipe = self
            .recipe_from(SourceKind::Cargo)
            .map(|recipe| &recipe.method);
        let locked = match recipe {
            Some(Method::Cargo(package)) if package.package == name => package.locked,
            // Some crates refuse a build with other versions than their author released, such as
            // cargo-nextest. cargo only warns about a crate that has no lock file.
            _ => self.catalog.tool(&self.tool.id).is_none(),
        };
        let mirror = self.mirrors.cargo_args();
        let features = sources::cargo_features(&sources::Layout::of(self.machine), name);
        let mut args = vec!["install"];
        args.extend(mirror.iter().map(String::as_str));
        args.extend(locked.then_some("--locked"));
        args.extend(features.iter().map(String::as_str));
        args.push(name);
        self.run("cargo", &args)
    }

    /// `uv tool install` or `uv tool upgrade`, on a Python that uv manages, from the index the
    /// settings and the tool's own record lead to. Without `--managed-python` uv takes the
    /// system's Python, and macOS's own 3.9 is too old for current tools: pre-commit stops at
    /// 4.3.0 on it. An upgrade keeps the environment's Python, so it also takes `--python 3`,
    /// which moves an environment built on the system's Python to the managed one. A tool the
    /// catalog does not list may need the Python it has, so its environment stays as it is.
    fn uv_tool(&self, verb: &str, package: &str) -> Step {
        let layout = sources::Layout::of(self.machine);
        let recorded = sources::uv_index(&layout, package);
        let index = self.mirrors.uv_args(recorded.as_deref());
        let mut args = vec!["tool", verb];
        if self.report.other(&self.tool.id).is_none() {
            args.push("--managed-python");
            if verb == "upgrade" {
                args.extend(["--python", "3"]);
            }
        }
        args.extend(index.iter().map(String::as_str));
        args.push(package);
        self.run("uv", &args)
    }

    /// A `winget` command on one package of the `winget` source, which asks nothing on the way.
    /// An install asks for the installer that installs for the current user, which needs no
    /// administrator rights. An update or an uninstall finds the package in whatever scope it is.
    /// Toolup accepts no agreement for the user: the `winget` source has none.
    fn winget(&self, verb: &str, id: &str) -> Step {
        let mut args = vec![verb, "--id", id, "--exact", "--source", "winget"];
        if verb == "install" {
            args.extend(["--scope", "user"]);
        }
        args.extend(["--silent", "--disable-interactivity"]);
        self.run("winget", &args)
    }

    /// The download of an official binary, as a step.
    fn direct(&self, recipe: &catalog::Direct) -> Result<Step, Refusal> {
        let download = direct::download(self.tool, recipe, self.machine);
        download.map(Step::Direct).map_err(|unfit| match unfit {
            Unfit::NoAsset => Refusal::NoRecipe,
            Unfit::Format => Refusal::NeedsNewerApp,
            Unfit::InTheWay(path) => Refusal::InTheWay { path },
        })
    }

    /// The catalog's install method, as steps.
    /// The catalog's install method on this platform, unless the catalog took it back.
    fn in_force(&self) -> Result<&Recipe, Refusal> {
        let recipe = self.recipe.ok_or(Refusal::NoRecipe)?;
        match &recipe.withdrawn {
            Some(why) => Err(Refusal::Withdrawn { why: why.clone() }),
            None => Ok(recipe),
        }
    }

    fn install(&self) -> Result<(SourceKind, Vec<Step>), Refusal> {
        let recipe = self.in_force()?;
        let recommended = |instance: &Instance| instance.standing == Standing::Recommended;
        if self
            .found
            .is_some_and(|found| found.instances.iter().any(recommended))
            || self.report.other(&self.tool.id).is_some()
        {
            return Err(Refusal::AlreadyInstalled);
        }
        let has = |id: &String| self.report.tools.iter().any(|found| found.id == *id);
        let mut missing: Vec<String> = recipe
            .requires
            .iter()
            .filter(|id| !has(id))
            .cloned()
            .collect();
        // The method through Vite+ installs Vite+ first, by Vite+'s own method.
        let mut first = Vec::new();
        if matches!(recipe.method, Method::VitePlus(_))
            && let Some(at) = missing.iter().position(|id| id == "vite-plus")
        {
            missing.remove(at);
            first = self.vite_plus_first()?;
        }
        if !missing.is_empty() {
            return Err(Refusal::Requires { tools: missing });
        }
        Ok(match &recipe.method {
            Method::VitePlus(vite) => {
                let vp = vite_plus::command(self.machine, self.report);
                let component = vite.component;
                first.push(self.run_as(&vp, &["env", "on", component.as_str()]));
                first.push(self.run_as(&vp, &["env", "install", component.install_arg()]));
                if let Some(default) = component.default_arg() {
                    first.push(self.run_as(&vp, &["env", "default", default]));
                }
                (SourceKind::VitePlus, first)
            }
            Method::Script(script) => {
                // You install this tool by hand: Toolup only updates it.
                let install = script.install.as_deref().ok_or(Refusal::NoRecipe)?;
                (
                    SourceKind::Script,
                    commands(install, self.tool, None, self.machine),
                )
            }
            Method::Homebrew(package) => (
                SourceKind::Homebrew,
                vec![self.brew("install", &package.package, package.cask)],
            ),
            Method::Winget(package) => (
                SourceKind::Winget,
                vec![self.winget("install", &package.package)],
            ),
            Method::Scoop(package) => {
                let mut steps = Vec::new();
                let name = match &package.bucket {
                    Some(bucket) => {
                        if !scoop::has_bucket(self.machine, bucket) {
                            steps.push(self.run("scoop", &["bucket", "add", bucket]));
                        }
                        format!("{bucket}/{}", package.package)
                    }
                    None => package.package.clone(),
                };
                steps.push(self.run("scoop", &["install", &name]));
                (SourceKind::Scoop, steps)
            }
            Method::Npm(package) => {
                let registry = self.mirrors.npm_args();
                let mut args = vec!["install", "-g"];
                args.extend(registry.iter().map(String::as_str));
                args.push(&package.package);
                (SourceKind::Npm, vec![self.run("npm", &args)])
            }
            Method::Cargo(package) => (
                SourceKind::Cargo,
                vec![self.cargo_install(&package.package)],
            ),
            Method::Uv(package) => (
                SourceKind::Uv,
                vec![self.uv_tool("install", &package.package)],
            ),
            Method::Direct(recipe) => (SourceKind::Direct, vec![self.direct(recipe)?]),
            Method::Unsupported | Method::Unavailable => return Err(Refusal::NoRecipe),
            Method::NeedsNewerApp { .. } => return Err(Refusal::NeedsNewerApp),
        })
    }

    /// The steps that install Vite+ by its own method, before a method through Vite+ runs.
    fn vite_plus_first(&self) -> Result<Vec<Step>, Refusal> {
        let missing = || Refusal::Requires {
            tools: vec!["vite-plus".to_string()],
        };
        let tool = self.catalog.tool("vite-plus").ok_or_else(missing)?;
        let planner = Planner {
            catalog: self.catalog,
            tool,
            recipe: methods(tool, self.machine, self.report).first().copied(),
            found: None,
            report: self.report,
            machine: self.machine,
            mirrors: self.mirrors,
        };
        // A method of Vite+ that Toolup cannot run leaves the user to install Vite+ first.
        planner
            .install()
            .map(|(_, steps)| steps)
            .map_err(|_| missing())
    }

    /// A command named as it is, by its full path or its bare name.
    fn run_as(&self, program: &str, args: &[&str]) -> Step {
        Step::Run {
            program: program.to_string(),
            args: args.iter().map(|arg| arg.to_string()).collect(),
            env: Vec::new(),
            first_in_path: None,
        }
    }

    /// An update or an uninstall of `instance`, through the source it came from: the source, the
    /// steps, and the paths the catalog says the commands delete.
    fn through_source(
        &self,
        instance: &Instance,
        update: bool,
    ) -> Result<(SourceKind, Vec<Step>, Vec<PathBuf>), Refusal> {
        let package = || instance.package.as_deref().ok_or(Refusal::NoInstance);
        if update && instance.held {
            return Err(Refusal::Held);
        }
        let mut also_deletes = Vec::new();
        let steps = match instance.source {
            SourceKind::Homebrew => {
                let verb = if update { "upgrade" } else { "uninstall" };
                vec![self.brew(verb, package()?, instance.cask)]
            }
            SourceKind::Npm => {
                let package = package()?;
                // Without a prefix npm works in the prefix of the Node.js that PATH resolves,
                // which may not be the one this package sits in.
                let prefix = instance.real_path.as_deref().and_then(scan::npm_package);
                let prefix = prefix.map(|found| found.prefix.display().to_string());
                let latest = format!("{package}@latest");
                let registry = match update {
                    true => self.mirrors.npm_args(),
                    false => Vec::new(),
                };
                let mut args = vec![if update { "install" } else { "uninstall" }, "-g"];
                args.extend(registry.iter().map(String::as_str));
                if let Some(prefix) = &prefix {
                    args.extend(["--prefix", prefix]);
                }
                args.push(if update { &latest } else { package });
                vec![self.run("npm", &args)]
            }
            SourceKind::Cargo => vec![match update {
                true => self.cargo_install(package()?),
                false => self.run("cargo", &["uninstall", package()?]),
            }],
            SourceKind::Uv => vec![match update {
                true => self.uv_tool("upgrade", package()?),
                false => self.run("uv", &["tool", "uninstall", package()?]),
            }],
            SourceKind::Script => {
                // The scan calls an installation the script's only when a recipe here is a
                // script, so anything else is a report that does not fit this catalog.
                let recipe = self.recipe_from(SourceKind::Script);
                let Some(Method::Script(script)) = recipe.map(|recipe| &recipe.method) else {
                    return Err(Refusal::ReadOnly);
                };
                if update {
                    commands(&script.update, self.tool, Some(instance), self.machine)
                } else if script.uninstall.is_empty() && script.remove.is_empty() {
                    // A tool you install by hand is yours to uninstall.
                    return Err(Refusal::NoRecipe);
                } else {
                    let uninstall = &script.uninstall;
                    let mut steps = commands(uninstall, self.tool, Some(instance), self.machine);
                    let told = script.uninstall_deletes.iter();
                    also_deletes = told.map(|path| self.machine.expand(path)).collect();
                    steps.extend(script.remove.iter().map(|path| Step::Remove {
                        path: self.machine.expand(path),
                    }));
                    steps
                }
            }
            SourceKind::Winget => {
                let verb = if update { "upgrade" } else { "uninstall" };
                vec![self.winget(verb, package()?)]
            }
            SourceKind::Scoop => {
                let verb = if update { "update" } else { "uninstall" };
                vec![self.run("scoop", &[verb, package()?])]
            }
            // A shim downloads a removed version again at its next run.
            SourceKind::VitePlus if !update => return Err(Refusal::KeptByVitePlus),
            SourceKind::VitePlus => {
                let recipe = self.recipe_from(SourceKind::VitePlus);
                let Some(Method::VitePlus(vite)) = recipe.map(|recipe| &recipe.method) else {
                    return Err(Refusal::NoRecipe);
                };
                let shim = instance.path.as_deref();
                let vp = shim.and_then(|shim| vite_plus::beside(self.machine, shim));
                let vp = vp.map_or_else(
                    || vite_plus::command(self.machine, self.report),
                    |vp| vp.display().to_string(),
                );
                vec![self.run_as(&vp, &["env", "install", vite.component.install_arg()])]
            }
            source if !source.is_managed() => return Err(Refusal::ReadOnly),
            SourceKind::Direct if update => {
                // The recipe says which releases the installation follows. A catalog that no
                // longer installs the tool this way leaves nothing to follow.
                let recipe = self.recipe_from(SourceKind::Direct);
                let Some(Method::Direct(recipe)) = recipe.map(|recipe| &recipe.method) else {
                    return Err(Refusal::NoRecipe);
                };
                also_deletes.extend(direct::replaced(self.machine, &self.tool.id));
                vec![self.direct(recipe)?]
            }
            SourceKind::Direct => {
                let paths = direct::removes(self.machine, &self.tool.id, instance);
                if paths.is_empty() {
                    return Err(Refusal::NoInstance);
                }
                paths
                    .into_iter()
                    .map(|path| Step::Remove { path })
                    .collect()
            }
            source => return Err(Refusal::SourceNotReady { source }),
        };
        Ok((instance.source, steps, also_deletes))
    }

    /// Whether the recipe's script puts the tool into the directory `old` has its command in.
    /// The source of `old` deletes that command when it uninstalls, whatever it is by then.
    fn installs_beside(&self, old: &Instance) -> bool {
        let Some(Method::Script(script)) = self.recipe.map(|recipe| &recipe.method) else {
            return false;
        };
        let dir = old
            .path
            .as_deref()
            .and_then(Path::parent)
            .map(sources::real);
        dir.is_some_and(|dir| {
            let mut bin_dirs = script.bin_dirs.iter();
            bin_dirs.any(|bin_dir| sources::real(&self.machine.expand(bin_dir)) == dir)
        })
    }
}

/// The tools whose installation provides a package manager's command.
const PROVIDERS: &[(&str, &str)] = &[("npm", "node"), ("cargo", "rustup"), ("uv", "uv")];

/// How a step names a package manager's command: by its bare name when PATH has it. An install
/// script may have put it where the PATH this program started with does not look, so the command
/// beside an installation the scan found is next, by its full path. When no installation has it
/// beside its path, the directory of the resolved path is last: Homebrew may link `rustup` alone
/// into the prefix's `bin` and leave `cargo` in the keg the link points to. A command found off
/// PATH comes with its directory, the `first_in_path` of the step.
fn manager(program: &str, report: &Report, machine: &Machine) -> (String, Option<PathBuf>) {
    let beside = || {
        let (_, provider) = PROVIDERS.iter().find(|(command, _)| *command == program)?;
        let found = report.tools.iter().find(|tool| tool.id == *provider)?;
        let instances = &found.instances;
        let paths = instances.iter().map(|instance| &instance.path);
        let real_paths = instances.iter().map(|instance| &instance.real_path);
        let mut dirs = paths
            .chain(real_paths)
            .filter_map(|path| path.as_deref()?.parent());
        dirs.find_map(|dir| machine.executable_in(dir, program))
    };
    let off_path = match machine.find_all(program).is_empty() {
        true => beside(),
        false => None,
    };
    match off_path {
        Some(path) => (
            path.display().to_string(),
            path.parent().map(Path::to_path_buf),
        ),
        None => (program.to_string(), None),
    }
}

/// A recipe's commands as steps. A command that starts with one of the tool's own executables
/// (`uv self update`) runs the executable of `instance`: PATH may resolve the bare name to another
/// installation of the tool.
fn commands(
    commands: &[Vec<String>],
    tool: &Tool,
    instance: Option<&Instance>,
    machine: &Machine,
) -> Vec<Step> {
    let own = |program: &String| {
        let path = instance?.path.as_ref()?;
        if !tool.bins.contains(program) {
            return None;
        }
        let beside = if *program == instance?.bin {
            Some(path.clone())
        } else {
            machine.executable_in(path.parent()?, program)
        };
        Some(beside?.display().to_string())
    };
    commands
        .iter()
        .filter_map(|command| {
            let (program, args) = command.split_first()?;
            Some(Step::Run {
                program: own(program).unwrap_or_else(|| program.clone()),
                args: args.to_vec(),
                env: Vec::new(),
                first_in_path: None,
            })
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// Waiting for another task of the same source to end.
    Queued,
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

impl Status {
    pub fn is_over(self) -> bool {
        !matches!(self, Status::Queued | Status::Running)
    }
}

/// How a plan ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub status: Status,
    /// Why it failed.
    pub message: Option<String>,
}

/// Runs the steps of `plan` in order and stops at the first one that fails. Every command and
/// every line a command prints goes to `line`. Setting `cancel` stops the running command.
pub fn run(
    plan: &Plan,
    catalog: &Catalog,
    machine: &Machine,
    web: &dyn Web,
    cancel: &AtomicBool,
    line: &mut dyn FnMut(String),
) -> Outcome {
    let failed = |message: String| Outcome {
        status: Status::Failed,
        message: Some(message),
    };
    // The proxy as it is set now: a task may have waited for its turn.
    let settings = Settings::load(machine);
    let reaches_out = |step: &Step| matches!(step, Step::Run { .. } | Step::Direct(_));
    if let Some(proxy) = settings.proxy_shown()
        && plan.steps.iter().any(reaches_out)
    {
        line(format!("through the proxy {proxy}"));
    }
    for step in &plan.steps {
        if cancel.load(Ordering::Relaxed) {
            return Outcome {
                status: Status::Cancelled,
                message: None,
            };
        }
        match step {
            Step::Run {
                program,
                args,
                env,
                first_in_path,
            } => {
                line(format!("$ {}", step.line()));
                let mut set = settings.proxy_env();
                set.extend(env.iter().cloned());
                let first = first_in_path.as_deref();
                match execute(program, args, &set, first, machine, cancel, line) {
                    Ok(Ended::Succeeded) => {}
                    Ok(Ended::Cancelled) => {
                        return Outcome {
                            status: Status::Cancelled,
                            message: None,
                        };
                    }
                    Ok(Ended::Failed(status)) => {
                        let command = step.line();
                        // `winget` ends with an HRESULT, some of which a task expects.
                        let code = status.code().filter(|_| is_winget(program));
                        match code.map(|code| (code, winget::ended(code))) {
                            Some((_, Some(Ok(said)))) => {
                                line(said.to_string());
                                continue;
                            }
                            Some((code, Some(Err(why)))) => {
                                return failed(format!(
                                    "`{command}` ended with 0x{:08X}: {why}",
                                    code as u32
                                ));
                            }
                            Some((code, None)) => {
                                return failed(format!(
                                    "`{command}` ended with 0x{:08X}",
                                    code as u32
                                ));
                            }
                            None => {}
                        }
                        // A mirror may be behind its registry, or lack a file.
                        let mirror = MIRRORS.iter().find(|mirror| command.contains(mirror.url));
                        let hint = mirror.map(|mirror| {
                            format!(
                                ". It used the mirror {}, which may be behind the official \
                                 registry: the settings can leave this mirror out.",
                                mirror.url
                            )
                        });
                        return failed(format!(
                            "`{command}` ended with {status}{}",
                            hint.unwrap_or_default()
                        ));
                    }
                    Err(message) => return failed(message),
                }
            }
            Step::Remove { path } => {
                if !removable(machine, path) {
                    return failed(format!(
                        "{} is not deep enough inside the home directory, so it was left alone",
                        path.display()
                    ));
                }
                match remove(path) {
                    Ok(true) => line(format!("removed {}", path.display())),
                    Ok(false) => line(format!("{} was not there", path.display())),
                    Err(error) => {
                        return failed(format!("{} was not removed: {error}", path.display()));
                    }
                }
            }
            Step::Verify { last } => {
                if let Err(message) = verify(plan, *last, catalog, machine, line) {
                    return failed(message);
                }
            }
            Step::Direct(download) => match direct::install(download, web, cancel, line) {
                Ok(()) => {
                    // The last check of a migration says the same, with what PATH resolves.
                    let dir = machine.bin_dir();
                    let adds =
                        |step: &Step| matches!(step, Step::Path { .. } | Step::AccountPath { .. });
                    if plan.action != Action::Migrate
                        && !plan.steps.iter().any(adds)
                        && !shell::on_path(machine, &dir)
                        && !shell::configured(machine)
                    {
                        line(format!(
                            "{} is not on PATH: a shell finds the command once PATH has it.",
                            dir.display()
                        ));
                    }
                }
                Err(Stop::Cancelled) => {
                    return Outcome {
                        status: Status::Cancelled,
                        message: None,
                    };
                }
                Err(Stop::Failed(message)) => return failed(message),
            },
            Step::Path { file, line: text } => match shell::add(file, text) {
                Ok(true) => line(format!(
                    "added to {}: {text}. A new terminal has the directory on PATH.",
                    file.display()
                )),
                Ok(false) => line(format!("{} has the line already", file.display())),
                Err(error) => {
                    return failed(format!(
                        "{} is installed. {} was not changed ({error}): add this line to it \
                         yourself: {text}",
                        plan.name,
                        file.display()
                    ));
                }
            },
            Step::AccountPath { dir } => match shell::add_to_account(machine) {
                Ok(true) => line(format!(
                    "put {} first in the Path of your account. A new terminal has it on PATH.",
                    dir.display()
                )),
                Ok(false) => line(format!(
                    "the Path of your account has {} already",
                    dir.display()
                )),
                Err(error) => {
                    return failed(format!(
                        "{} is installed. The Path of your account was not changed ({error}): \
                         add {} to it yourself",
                        plan.name,
                        dir.display()
                    ));
                }
            },
        }
    }
    Outcome {
        status: Status::Succeeded,
        message: None,
    }
}

/// Checks that the catalog's installation of the plan's tool is there and prints its version,
/// and says where it is. The last check of a plan also says what PATH resolves the tool's command
/// to, and names the old installation that a migration could not remove.
fn verify(
    plan: &Plan,
    last: bool,
    catalog: &Catalog,
    machine: &Machine,
    line: &mut dyn FnMut(String),
) -> Result<(), String> {
    let name = &plan.name;
    let old = plan.replaces.as_ref();
    // Before the old installation is uninstalled, a failed check leaves it in place.
    let uninstalled = last && old.is_some_and(|old| old.removed);
    let kept = match (uninstalled, old) {
        (false, Some(_)) => " The old installation was left as it is.",
        _ => "",
    };
    let tool = catalog
        .tool(&plan.tool)
        .ok_or_else(|| format!("the catalog has no tool `{}`", plan.tool))?;
    let report = scan::scan(catalog, machine);
    let found = report.tools.iter().find(|found| found.id == plan.tool);
    let instances = found
        .map(|found| found.instances.as_slice())
        .unwrap_or_default();
    let recommended = |instance: &&Instance| instance.standing == Standing::Recommended;
    let Some(new) = instances.iter().find(recommended) else {
        // The new installation may be there: its source gave the scan no answer.
        if report.unanswered.contains(&plan.source) {
            let source = serde_json::to_value(plan.source).unwrap_or_default();
            let source = source.as_str().unwrap_or_default();
            return Err(format!(
                "{source} did not say what it installed, so Toolup does not know whether {name} \
                 is there.{kept}"
            ));
        }
        return Err(match uninstalled {
            true => format!(
                "{name} is gone: removing the old installation took the new one with it. \
                 Install {name} again."
            ),
            false => format!(
                "the install commands ended, and {name} is not where the catalog's install \
                 method puts it.{kept}"
            ),
        });
    };
    let Some(path) = &new.path else {
        // A package its package manager lists, with no command on PATH: the record stands.
        let version = new.version.as_deref().unwrap_or("of an unknown version");
        line(format!(
            "{name} {version} is installed. Its command is not on PATH."
        ));
        return Ok(());
    };
    // A Vite+ shim would run, and first download, the version a project directory asks for:
    // `vp env current` gave the scan its version.
    let version = match new.source {
        SourceKind::VitePlus => new.version.clone().ok_or_else(|| {
            format!("`vp env current` did not say which {name} Vite+ downloaded.{kept}")
        })?,
        _ => {
            let output = process::run(path, &tool.version_args, VERIFY_LIMIT);
            let version = output.and_then(|output| {
                version::extract(&output.stdout).or_else(|| version::extract(&output.stderr))
            });
            version.ok_or_else(|| {
                let (path, args) = (path.display(), tool.version_args.join(" "));
                format!("`{path} {args}` did not print a version.{kept}")
            })?
        }
    };
    line(format!(
        "{name} {version} is installed at {}",
        path.display()
    ));
    if !last {
        return Ok(());
    }

    let bin = &new.bin;
    let first = instances.iter().find(|instance| instance.active);
    match (new.active, first.and_then(|first| first.path.as_ref())) {
        (true, _) => line(format!("PATH resolves `{bin}` to it.")),
        (false, Some(first)) => line(format!(
            "PATH still resolves `{bin}` to {}, which comes first.",
            first.display()
        )),
        (false, None) => {
            let dir = path.parent().unwrap_or(path).display();
            line(format!(
                "{dir} is not on the PATH Toolup started with. A new terminal may have it. If it \
                 does not, add {dir} to PATH."
            ));
        }
    }
    if let Some(Replaced {
        path: Some(stays),
        removed: false,
        ..
    }) = old
    {
        line(format!(
            "{} stays: Toolup does not know how it was installed. Remove it yourself.",
            stays.display()
        ));
    }
    Ok(())
}

enum Ended {
    Succeeded,
    Failed(std::process::ExitStatus),
    Cancelled,
}

/// Runs `program` with the machine's environment and PATH, then `env`. `first_in_path` goes
/// before the machine's PATH: the directory of a package manager that PATH does not have.
fn execute(
    program: &str,
    args: &[String],
    env: &[(String, String)],
    first_in_path: Option<&Path>,
    machine: &Machine,
    cancel: &AtomicBool,
    line: &mut dyn FnMut(String),
) -> Result<Ended, String> {
    let named_by_path = Path::new(program).components().count() > 1;
    let on_path = || machine.find_all(program).into_iter().next();
    // Homebrew may be installed and not on the PATH this program started with.
    let beside_the_cellar = || (program == "brew").then(|| latest::brew(machine)).flatten();
    // The PATH search skips the alias App Installer makes for `winget`.
    let alias = || {
        (program == "winget")
            .then(|| winget::command(machine))
            .flatten()
    };
    // Scoop's installer puts its shims on the PATH of the account, which this program may have
    // started before.
    let scoop_shim = || {
        (program == "scoop")
            .then(|| scoop::command(machine))
            .flatten()
    };
    let resolved = match named_by_path {
        true => PathBuf::from(program),
        false => on_path()
            .or_else(beside_the_cellar)
            .or_else(alias)
            .or_else(scoop_shim)
            .ok_or_else(|| match program {
                "winget" => winget::missing(),
                "scoop" => scoop::missing(),
                _ => format!("`{program}` was not found on PATH"),
            })?,
    };
    let mut command = process::command(&resolved);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // The command sees the machine's environment, PATH included.
    command.env_clear().envs(&machine.env);
    if is_windows_powershell(&resolved) {
        let vars = machine.env.iter();
        for (name, value) in vars.filter(|(name, _)| name.eq_ignore_ascii_case("PSModulePath")) {
            match without_powershell_7(value) {
                Some(value) => command.env(name, value),
                None => command.env_remove(name),
            };
        }
    }
    let dirs = first_in_path
        .into_iter()
        .chain(machine.path.iter().map(PathBuf::as_path));
    if let Ok(path) = std::env::join_paths(dirs) {
        command.env("PATH", path);
    }
    // The user's proxy, and the mirror of the step.
    command.envs(env.iter().map(|(name, value)| (name, value)));
    // A group of its own, so that cancelling also ends what the command started.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command
        .spawn()
        .map_err(|error| format!("`{program}` did not start: {error}"))?;

    let (sender, lines) = mpsc::channel();
    let pipes: [Option<Box<dyn Read + Send>>; 2] = [
        child.stdout.take().map(|pipe| Box::new(pipe) as _),
        child.stderr.take().map(|pipe| Box::new(pipe) as _),
    ];
    for pipe in pipes.into_iter().flatten() {
        let sender = sender.clone();
        std::thread::spawn(move || forward(pipe, &sender));
    }
    drop(sender);

    let mut exited: Option<Instant> = None;
    loop {
        match lines.recv_timeout(Duration::from_millis(100)) {
            Ok(text) => {
                line(text);
                continue;
            }
            // Both pipes closed: the command and everything it started have ended.
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
        if cancel.load(Ordering::Relaxed) {
            stop(&mut child);
            return Ok(Ended::Cancelled);
        }
        // A process the command left behind may hold the pipes open. Do not wait for it.
        if let Ok(Some(_)) = child.try_wait() {
            let since = *exited.get_or_insert_with(Instant::now);
            if since.elapsed() > Duration::from_millis(500) {
                break;
            }
        }
    }
    let status = child
        .wait()
        .map_err(|error| format!("`{program}` was lost: {error}"))?;
    Ok(if status.success() {
        Ended::Succeeded
    } else {
        Ended::Failed(status)
    })
}

/// Whether `program` is Windows PowerShell 5.1, `powershell.exe`, and not PowerShell 7, `pwsh`.
fn is_windows_powershell(program: &Path) -> bool {
    program
        .file_stem()
        .is_some_and(|stem| stem.eq_ignore_ascii_case("powershell"))
}

/// `PSModulePath` without the module directories of PowerShell 7, or `None` when nothing is left.
/// A PowerShell 7 terminal puts them first, and Windows PowerShell 5.1 then fails to load its own
/// modules. They are the directories with a component named `PowerShell`, such as
/// `C:\Program Files\PowerShell\7\Modules`, and `WindowsPowerShell` ones stay.
fn without_powershell_7(value: &str) -> Option<String> {
    let kept: Vec<&str> = value
        .split(';')
        .filter(|dir| !dir.is_empty())
        .filter(|dir| {
            !dir.split(['\\', '/'])
                .any(|part| part.eq_ignore_ascii_case("PowerShell"))
        })
        .collect();
    (!kept.is_empty()).then(|| kept.join(";"))
}

/// Sends what `pipe` prints, line by line. A carriage return ends a line too: progress output
/// rewrites one line with it.
fn forward(mut pipe: impl Read, sender: &Sender<String>) {
    let mut pending = Vec::new();
    let mut buffer = [0u8; 4096];
    let send = |pending: &mut Vec<u8>| {
        let text = plain(&String::from_utf8_lossy(pending));
        pending.clear();
        let text = text.trim_end();
        text.is_empty() || is_progress(text) || sender.send(text.to_string()).is_ok()
    };
    loop {
        let read = match pipe.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(read) => read,
        };
        for &byte in &buffer[..read] {
            match byte {
                b'\n' | b'\r' => {
                    if !send(&mut pending) {
                        return;
                    }
                }
                byte => pending.push(byte),
            }
        }
    }
    send(&mut pending);
}

/// A frame of a spinner or a progress bar, which `winget` 1.28 and older draw also when their
/// output goes to a pipe: a line of `-\|/`, or one with the blocks of a bar.
fn is_progress(text: &str) -> bool {
    let text = text.trim();
    text.chars().all(|c| "-\\|/".contains(c)) || text.contains(['█', '▒'])
}

/// Whether a step's program is WinGet's command.
fn is_winget(program: &str) -> bool {
    let stem = Path::new(program).file_stem();
    stem.is_some_and(|stem| stem.eq_ignore_ascii_case("winget"))
}

/// `text` without the escape sequences terminals take for colors and cursor moves.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        match chars.next() {
            // CSI: ends with a letter or one of `@` to `~`.
            Some('[') => {
                chars.by_ref().find(|c| ('@'..='~').contains(c));
            }
            // OSC: ends with BEL, or with ESC and a backslash.
            Some(']') => {
                let mut previous = ' ';
                for c in chars.by_ref() {
                    if c == '\u{7}' || (previous == '\u{1b}' && c == '\\') {
                        break;
                    }
                    previous = c;
                }
            }
            _ => {}
        }
    }
    out
}

/// Ends the command and what it started: asks first, kills after [`GRACE`].
fn stop(child: &mut Child) {
    #[cfg(unix)]
    {
        let group = -(child.id() as i32);
        // SAFETY: `kill` takes plain integers. The group is the one `execute` made for this child.
        unsafe { libc::kill(group, libc::SIGTERM) };
        let asked = Instant::now();
        while asked.elapsed() < GRACE && !matches!(child.try_wait(), Ok(Some(_))) {
            std::thread::sleep(Duration::from_millis(50));
        }
        // SAFETY: as above.
        unsafe { libc::kill(group, libc::SIGKILL) };
    }
    #[cfg(windows)]
    {
        let _ = GRACE;
        let _ = process::command("taskkill")
            .args(["/PID", &child.id().to_string(), "/T", "/F"])
            .output();
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Whether a task may delete `path`: deep enough inside one of the user's own directories. The
/// catalog's check allows only such paths. This looks again at the path after the machine's
/// variables went into it: a variable that is not set leaves a path like `/pnpm`.
fn removable(machine: &Machine, path: &Path) -> bool {
    let plain = path.is_absolute()
        && path
            .components()
            .all(|part| !matches!(part, Component::ParentDir | Component::CurDir));
    plain
        && catalog::REMOVABLE_ROOTS.iter().any(|(root, levels)| {
            let root = machine.expand(root);
            let inside = root
                .is_absolute()
                .then(|| path.strip_prefix(&root).ok())
                .flatten();
            inside.is_some_and(|inside| inside.components().count() >= *levels)
        })
}

/// Deletes the file or the directory at `path`. A link is deleted, not what it points to.
/// `false` when nothing was there.
fn remove(path: &Path) -> std::io::Result<bool> {
    let Ok(metadata) = path.symlink_metadata() else {
        return Ok(false);
    };
    if metadata.is_dir() {
        std::fs::remove_dir_all(path)?
    } else {
        std::fs::remove_file(path)?
    }
    Ok(true)
}

/// What happened to the tasks, in order. The interface reads these from where it left off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "event", rename_all = "lowercase")]
pub enum Event {
    /// A task was added. `lines` are its steps as text.
    Task {
        id: u32,
        plan: Box<Plan>,
        lines: Vec<String>,
    },
    Status {
        id: u32,
        status: Status,
        message: Option<String>,
        /// When, in seconds since 1970.
        at: u64,
        /// The task's record in the history, once the task is over and the record is written.
        file: Option<PathBuf>,
    },
    /// A command of the task, or a line a command printed.
    Line { id: u32, text: String },
}

/// The tasks of this run of the app.
#[derive(Default)]
pub struct Tasks {
    state: Mutex<State>,
    changed: Condvar,
    /// Where a task goes when it ends. `None`: nowhere.
    history: Option<History>,
}

#[derive(Default)]
struct State {
    events: Vec<Event>,
    /// The task with id `n` is at `n - 1`.
    tasks: Vec<Entry>,
}

struct Entry {
    plan: Plan,
    /// The sources whose commands the task runs.
    sources: Vec<SourceKind>,
    status: Status,
    cancel: Arc<AtomicBool>,
    /// When the task was added, in seconds since 1970.
    added: u64,
}

impl Tasks {
    /// The tasks of the app. They go to the history of this machine's user.
    pub fn global() -> &'static Arc<Tasks> {
        static TASKS: OnceLock<Arc<Tasks>> = OnceLock::new();
        TASKS.get_or_init(|| Arc::new(Tasks::keeping(History::of(&Machine::current()))))
    }

    /// Tasks that go to `history` when they end.
    pub fn keeping(history: History) -> Tasks {
        Tasks {
            history: Some(history),
            ..Tasks::default()
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `start_with` the catalog built into the app.
    pub fn start(self: &Arc<Self>, plan: Plan, machine: Machine) -> u32 {
        self.start_with(plan, machine, Arc::new(Catalog::builtin().clone()))
    }

    /// Adds a task that runs `plan` on `machine`, and returns its id. It starts once the tasks
    /// that were added before it and run commands of one of its sources are over. `catalog` is
    /// the one the plan was made from: a check in the plan reads it.
    pub fn start_with(
        self: &Arc<Self>,
        plan: Plan,
        machine: Machine,
        catalog: Arc<Catalog>,
    ) -> u32 {
        let (id, cancel) = {
            let mut state = self.state();
            let id = state.tasks.len() as u32 + 1;
            let cancel = Arc::new(AtomicBool::new(false));
            let added = history::seconds();
            state.tasks.push(Entry {
                plan: plan.clone(),
                sources: plan.sources(),
                status: Status::Queued,
                cancel: Arc::clone(&cancel),
                added,
            });
            let lines = plan.steps.iter().map(Step::line).collect();
            state.events.push(Event::Task {
                id,
                plan: Box::new(plan.clone()),
                lines,
            });
            state.events.push(Event::Status {
                id,
                status: Status::Queued,
                message: None,
                at: added,
                file: None,
            });
            (id, cancel)
        };
        self.changed.notify_all();

        let tasks = Arc::clone(self);
        std::thread::spawn(move || {
            if !tasks.wait_for_turn(id) {
                return;
            }
            let web = latest::web(&machine);
            let said = &mut |text| tasks.push(Event::Line { id, text });
            let outcome = run(&plan, &catalog, &machine, &*web, &cancel, said);
            tasks.set(id, outcome.status, outcome.message);
        });
        id
    }

    /// Waits until no earlier task that shares a source is left, then marks the task as running.
    /// `false` when the task was cancelled while it waited.
    fn wait_for_turn(&self, id: u32) -> bool {
        let index = id as usize - 1;
        let mut state = self.state();
        loop {
            let (earlier, task) = state.tasks.split_at(index);
            if task[0].status.is_over() {
                return false;
            }
            let shares = |earlier: &&Entry| {
                let mut sources = earlier.sources.iter();
                sources.any(|source| task[0].sources.contains(source))
            };
            if !earlier
                .iter()
                .filter(shares)
                .any(|earlier| !earlier.status.is_over())
            {
                break;
            }
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        state.tasks[index].status = Status::Running;
        state.events.push(Event::Status {
            id,
            status: Status::Running,
            message: None,
            at: history::seconds(),
            file: None,
        });
        drop(state);
        self.changed.notify_all();
        true
    }

    /// Stops the task: a waiting one never starts, a running one has its command ended.
    pub fn cancel(&self, id: u32) {
        let waiting = {
            let state = self.state();
            let Some(entry) = (id as usize)
                .checked_sub(1)
                .and_then(|index| state.tasks.get(index))
            else {
                return;
            };
            entry.cancel.store(true, Ordering::Relaxed);
            entry.status == Status::Queued
        };
        if waiting {
            self.set(id, Status::Cancelled, None);
        }
    }

    /// The events after the first `cursor` ones, and the cursor to ask with next. Waits up to
    /// `wait` for an event when there is none yet.
    pub fn events(&self, cursor: usize, wait: Duration) -> (usize, Vec<Event>) {
        let deadline = Instant::now() + wait;
        let mut state = self.state();
        while state.events.len() <= cursor {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            state = self
                .changed
                .wait_timeout(state, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        let from = cursor.min(state.events.len());
        (state.events.len(), state.events[from..].to_vec())
    }

    fn push(&self, event: Event) {
        self.state().events.push(event);
        self.changed.notify_all();
    }

    /// Moves the task to `status`. `false` when the task is over already. A task that ends goes
    /// to the history first, so the event that says it ended names its record.
    fn set(&self, id: u32, status: Status, message: Option<String>) -> bool {
        let at = history::seconds();
        let record = {
            let mut state = self.state();
            let Some(entry) = state.tasks.get_mut(id as usize - 1) else {
                return false;
            };
            if entry.status.is_over() {
                return false;
            }
            entry.status = status;
            let (plan, added) = (entry.plan.clone(), entry.added);
            let printed = |event: &Event| match event {
                Event::Line { id: of, text } if *of == id => Some(text.clone()),
                _ => None,
            };
            status.is_over().then(|| Record {
                steps: plan.steps.iter().map(Step::line).collect(),
                plan,
                status,
                message: message.clone(),
                output: state.events.iter().filter_map(printed).collect(),
                added,
                ended: at,
            })
        };
        let saved = record
            .as_ref()
            .zip(self.history.as_ref())
            .map(|(record, history)| history.add(record));
        let mut state = self.state();
        if let Some(Err(error)) = &saved {
            let text = format!("Toolup could not write this task to its history: {error}");
            state.events.push(Event::Line { id, text });
        }
        state.events.push(Event::Status {
            id,
            status,
            message,
            at,
            file: saved.and_then(Result::ok),
        });
        drop(state);
        self.changed.notify_all();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_reads_as_a_shell_line() {
        let run = |words: &[&str]| Step::Run {
            program: words[0].to_string(),
            args: words[1..].iter().map(|word| word.to_string()).collect(),
            env: Vec::new(),
            first_in_path: None,
        };
        assert_eq!(
            run(&["brew", "upgrade", "node@24"]).line(),
            "brew upgrade node@24"
        );
        assert_eq!(
            run(&[
                "sh",
                "-c",
                "curl -LsSf https://astral.sh/uv/install.sh | sh"
            ])
            .line(),
            "sh -c 'curl -LsSf https://astral.sh/uv/install.sh | sh'"
        );
        assert_eq!(run(&["echo", "it's", ""]).line(), r"echo 'it'\''s' ''");
        // A variable of the step stands before the command, as a shell takes it.
        let mirrored = Step::Run {
            program: "brew".to_string(),
            args: vec!["install".to_string(), "fd".to_string()],
            env: vec![(
                "HOMEBREW_BOTTLE_DOMAIN".to_string(),
                "https://mirror.example/b b".to_string(),
            )],
            first_in_path: None,
        };
        assert_eq!(
            mirrored.line(),
            "HOMEBREW_BOTTLE_DOMAIN='https://mirror.example/b b' brew install fd"
        );
    }

    #[test]
    fn output_loses_its_terminal_escapes() {
        assert_eq!(plain("\u{1b}[1;32m==>\u{1b}[0m Pouring"), "==> Pouring");
        assert_eq!(
            plain("\u{1b}]8;;https://brew.sh\u{7}brew.sh\u{1b}]8;;\u{7}"),
            "brew.sh"
        );
        assert_eq!(plain("plain"), "plain");
    }

    #[test]
    fn a_task_deletes_only_inside_the_users_directories() {
        // Absolute paths as the system that runs the test writes them: Windows takes a path
        // for absolute only with its drive.
        let (home, elsewhere) = if cfg!(windows) {
            (r"C:\Users\ada", r"C:\Program Files\uv\uv.exe")
        } else {
            ("/home/ada", "/usr/local/bin/uv")
        };
        let machine = Machine {
            platform: catalog::Platform::Linux,
            arch: crate::machine::Arch::X64,
            home: PathBuf::from(home),
            path: Vec::new(),
            pathext: Vec::new(),
            env: std::collections::BTreeMap::new(),
        };
        let ok = |below: &str| removable(&machine, &machine.home.join(below));
        assert!(ok(".local/bin/uv"));
        assert!(ok(".local/share/claude"));
        assert!(!ok(".local"));
        assert!(!removable(&machine, &machine.home));
        assert!(!ok(".local/../../etc/passwd"));
        assert!(!removable(&machine, Path::new(elsewhere)));
        assert!(!removable(&machine, Path::new(".local/bin/uv")));
        // Without a home directory `~` expands to nothing, and nothing may be deleted.
        let homeless = Machine {
            home: PathBuf::new(),
            ..machine.clone()
        };
        assert!(!removable(&homeless, Path::new("/.local/bin/uv")));
    }

    #[test]
    fn a_spinner_and_a_progress_bar_are_no_lines_of_output() {
        for frame in ["-", "\\", "|", "/", "  ██████████▒▒▒▒▒  1.00 MB / 2.00 MB"]
        {
            assert!(is_progress(frame), "{frame}");
        }
        for line in [
            "Found jq [jqlang.jq] Version 1.8.2",
            "Successfully installed",
        ] {
            assert!(!is_progress(line), "{line}");
        }
        let alias = "C:/Users/ada/AppData/Local/Microsoft/WindowsApps/winget.exe";
        assert!(is_winget("winget") && is_winget(alias));
        assert!(!is_winget("brew"));
    }

    #[cfg(windows)]
    #[test]
    fn a_command_a_task_runs_opens_no_window() {
        use crate::process::console;
        const NAME: &str = "tasks::tests::a_command_a_task_runs_opens_no_window";
        match std::env::var(console::PART).as_deref() {
            Ok("tool") => print!("{}", console::window()),
            Ok("app") => {
                let tool = std::env::current_exe().unwrap();
                let env = [(console::PART.to_string(), "tool".to_string())];
                let mut said = String::new();
                let ended = execute(
                    &tool.to_string_lossy(),
                    &console::args(NAME),
                    &env,
                    None,
                    &Machine::current(),
                    &AtomicBool::new(false),
                    &mut |line| said.push_str(&line),
                );
                assert!(matches!(ended, Ok(Ended::Succeeded)), "{said}");
                print!("{said}");
            }
            _ => assert_eq!(console::as_the_app(NAME), "[no window]"),
        }
    }
}
