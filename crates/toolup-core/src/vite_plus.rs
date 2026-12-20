//! Node.js and package managers through Vite+: where `vp` is, and what `vp env` says it keeps.
//!
//! Vite+ puts shims named `node`, `npm`, `pnpm`, `yarn`, `bun` and others into its `bin` directory. A shim runs
//! the version the directory it runs in asks for, and downloads that version first when it is
//! missing. So Toolup never runs a shim to learn a version: it asks `vp env`, from the home
//! directory, where Vite+ uses its global default.
//!
//! `vp env current` says which version the shims run there and whether Vite+ downloaded it. Toolup
//! goes by that. `vp env list` shows every version Vite+ keeps, the Node.js and pnpm its install
//! script used for Vite+'s own package among them, and does not say how each one came
//! (voidzero-dev/vite-plus#3847): Toolup reads only which version it marks as the default. Since
//! Vite+ 1.11 a default that follows releases (`lts`, `latest`) marks the version it selects too,
//! so `vp env default` tells Toolup whether the user set that exact version.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;

use crate::catalog::{Component, Platform};
use crate::machine::Machine;
use crate::process;
use crate::scan::Report;

/// How long `vp env` gets to answer. It may read Node.js's list of releases first.
const LIMIT: Duration = Duration::from_secs(20);

/// Whether the machine sets `VP_ENV_FORBIDDEN=1`, under which `vp env` installs nothing.
pub fn forbidden(machine: &Machine) -> bool {
    machine.var("VP_ENV_FORBIDDEN") == Some("1")
}

/// Vite+'s own directory: `VP_HOME`, else where its install script puts it.
pub fn home(machine: &Machine) -> PathBuf {
    if let Some(home) = machine.var("VP_HOME") {
        return PathBuf::from(home);
    }
    match machine.platform {
        Platform::Windows => machine.expand("%LOCALAPPDATA%\\vite-plus"),
        _ => machine.home.join(".local/share/vite-plus"),
    }
}

/// How a step names `vp`: by its bare name when PATH has it, else the `vp` of the installation the
/// scan found, else where Vite+'s install script puts it. A plan that installs Vite+ first runs
/// `vp` before any PATH has it.
pub fn command(machine: &Machine, report: &Report) -> String {
    if !machine.find_all("vp").is_empty() {
        return "vp".to_string();
    }
    let found = report.tools.iter().find(|tool| tool.id == "vite-plus");
    let path = found.and_then(|tool| {
        tool.instances
            .iter()
            .find_map(|instance| instance.path.clone())
    });
    let path = path.unwrap_or_else(|| {
        let name = match machine.platform {
            Platform::Windows => "vp.exe",
            _ => "vp",
        };
        home(machine).join("bin").join(name)
    });
    path.display().to_string()
}

/// The `vp` of the shim at `path`, when `path` lies in a `bin` directory of Vite+: its own, or where
/// its install script put one before 0.3.0 or on Windows.
pub fn shim(machine: &Machine, path: &Path) -> Option<PathBuf> {
    let dir = path.parent()?;
    let text = dir
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();
    let ends = [
        "/.local/share/vite-plus/bin",
        "/.vite-plus/bin",
        "/appdata/local/vite-plus/bin",
    ];
    let ours = dir == home(machine).join("bin") || ends.iter().any(|end| text.ends_with(end));
    if !ours {
        return None;
    }
    beside(machine, path)
}

/// The `vp` of a shim in Vite+'s `bin` directory: the one beside it, else the executable the shim
/// links to, which is `vp` itself.
pub fn beside(machine: &Machine, shim: &Path) -> Option<PathBuf> {
    let linked = || {
        let real = std::fs::canonicalize(shim).ok()?;
        let stem = real.file_stem()?.to_string_lossy().to_ascii_lowercase();
        (stem == "vp").then_some(real)
    };
    machine.executable_in(shim.parent()?, "vp").or_else(linked)
}

/// One version `vp env list` shows. `default`: the user's default selects this version, as that
/// exact version (`vp env default 24.24.0`) or, since Vite+ 1.11, as a release line it follows
/// (`lts`, `npm@latest`). Before 1.11 only an exact default marked one.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Listed {
    pub version: String,
    #[serde(default)]
    pub default: bool,
}

/// The `source` of `vp env current npm` when the user set no npm of Vite+'s own: Vite+'s `npm`
/// runs the npm that comes with its Node.js.
const BUNDLED_NPM: &str = "Node.js bundled npm";

/// What `vp env current` says the home directory runs of Node.js or a package manager.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Current {
    /// `unknown` for the npm that comes with a Node.js Vite+ has not downloaded.
    pub version: String,
    /// Downloaded already. A shim downloads it at its next run when it is not.
    #[serde(default)]
    pub installed: bool,
    /// `managed`: the shims run Vite+'s Node.js. `system_first`: they run another one found on
    /// PATH first, as `vp env off node` asks.
    #[serde(default)]
    pub mode: String,
    /// Why this version: `lts`, `default`, `registry fallback`, or [`BUNDLED_NPM`].
    #[serde(default)]
    pub source: String,
    /// Where that Node.js's `node` lies, downloaded or not. A package manager has none.
    #[serde(default)]
    pub bin_path: Option<PathBuf>,
}

impl Current {
    /// The npm that comes with Vite+'s Node.js, and no npm of Vite+'s own.
    pub fn bundled(&self) -> bool {
        self.source == BUNDLED_NPM
    }

    /// The version of the npm that comes with this Node.js, once it is downloaded. Vite+'s `npm`
    /// runs that one while the user has no npm of Vite+'s own.
    pub fn npm(&self) -> Option<String> {
        let node = self.bin_path.as_deref().filter(|_| self.installed)?;
        let dir = node.parent()?;
        // `bin/node` and `lib/node_modules`, or `node.exe` beside `node_modules` on Windows.
        let packages = match dir.file_name().is_some_and(|name| name == "bin") {
            true => dir.parent()?.join("lib/node_modules"),
            false => dir.join("node_modules"),
        };
        let text = std::fs::read_to_string(packages.join("npm/package.json")).ok()?;
        let manifest: serde_json::Value = serde_json::from_str(&text).ok()?;
        manifest["version"].as_str().map(str::to_string)
    }
}

/// What Vite+ keeps.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct State {
    pub node: Vec<Listed>,
    pub npm: Vec<Listed>,
    pub pnpm: Vec<Listed>,
    pub yarn: Vec<Listed>,
    pub bun: Vec<Listed>,
    /// What `vp env current` said of each component the scan asked about. One it left out did
    /// not answer.
    pub current: Vec<(Component, Current)>,
    /// What `vp env default` printed of each component the scan asked about whose listed versions
    /// include a default: the version or release line the user set (`24.24.0`, `lts`, `latest`),
    /// or `None` when the user set none. One it left out printed no line Toolup reads.
    pub defaults: Vec<(Component, Option<String>)>,
}

impl State {
    pub fn listed(&self, component: Component) -> &[Listed] {
        match component {
            Component::Node => &self.node,
            Component::Npm => &self.npm,
            Component::Pnpm => &self.pnpm,
            Component::Yarn => &self.yarn,
            Component::Bun => &self.bun,
        }
    }

    /// What the home directory runs of `component`, as `vp env current` said.
    pub fn current(&self, component: Component) -> Option<&Current> {
        let found = self.current.iter().find(|(asked, _)| *asked == component);
        found.map(|(_, current)| current)
    }

    /// The user set an exact default, which Toolup leaves as it is: `vp env list` marks a version
    /// as the default and `vp env default` names that version. When `vp env default` printed no
    /// line Toolup reads, the mark decides alone: Vite+ before 1.11 marked only exact defaults.
    pub fn held(&self, component: Component) -> bool {
        let mut marked = self
            .listed(component)
            .iter()
            .filter(|listed| listed.default);
        let said = self.defaults.iter().find(|(asked, _)| *asked == component);
        match said {
            Some((_, Some(selector))) => marked.any(|listed| listed.version == *selector),
            Some((_, None)) => false,
            None => marked.next().is_some(),
        }
    }

    /// The shims run another Node.js found on PATH before Vite+'s.
    pub fn system_first(&self) -> bool {
        self.current(Component::Node)
            .is_some_and(|current| current.mode == "system_first")
    }
}

/// Runs `vp env <args> --json` from the home directory and reads what it prints.
fn ask<T: for<'de> Deserialize<'de>>(
    vp: &Path,
    machine: &Machine,
    args: &[&str],
) -> Result<T, String> {
    let mut words: Vec<String> = ["env"]
        .iter()
        .chain(args)
        .map(|word| word.to_string())
        .collect();
    words.push("--json".to_string());
    let shown = words.join(" ");
    let output = process::run_in(vp, &words, &[], Some(&machine.home), LIMIT)
        .ok_or_else(|| format!("`vp {shown}` did not start or did not end in time"))?;
    serde_json::from_str(&output.stdout).map_err(|_| {
        let said = output.stderr.trim();
        match said.is_empty() {
            true => format!("`vp {shown}` printed no JSON"),
            false => format!("`vp {shown}`: {said}"),
        }
    })
}

/// What Vite+ keeps, as `vp env list` says, and what `vp env current` says the home directory
/// runs of each of `components`. `None` when `vp env list` does not answer.
pub fn state(vp: &Path, machine: &Machine, components: &[Component]) -> Option<State> {
    #[derive(Deserialize)]
    struct List {
        #[serde(default)]
        node: Vec<Listed>,
        #[serde(default)]
        package_managers: Managers,
    }
    #[derive(Deserialize, Default)]
    struct Managers {
        #[serde(default)]
        npm: Vec<Listed>,
        #[serde(default)]
        pnpm: Vec<Listed>,
        #[serde(default)]
        yarn: Vec<Listed>,
        #[serde(default)]
        bun: Vec<Listed>,
    }
    // Each answer may wait on a registry: they come at once.
    std::thread::scope(|scope| {
        let current: Vec<_> = components
            .iter()
            .map(|&component| {
                let answer = scope.spawn(move || current_of(vp, machine, component));
                (component, answer)
            })
            .collect();
        let list: List = ask(vp, machine, &["list"]).ok()?;
        let managers = list.package_managers;
        let mut state = State {
            node: list.node,
            npm: managers.npm,
            pnpm: managers.pnpm,
            yarn: managers.yarn,
            bun: managers.bun,
            current: Vec::new(),
            defaults: Vec::new(),
        };
        // Only a component with a version marked as the default can be held.
        let defaults: Vec<_> = components
            .iter()
            .filter(|&&component| state.listed(component).iter().any(|listed| listed.default))
            .map(|&component| {
                let answer = scope.spawn(move || default_of(vp, machine, component));
                (component, answer)
            })
            .collect();
        state.current = current
            .into_iter()
            .filter_map(|(component, answer)| Some((component, answer.join().ok()?.ok()?)))
            .collect();
        state.defaults = defaults
            .into_iter()
            .filter_map(|(component, answer)| Some((component, answer.join().ok().flatten()?)))
            .collect();
        Some(state)
    })
}

/// The default the user set for `component`, as `vp env default <component>` prints it from the
/// home directory. `vp env default` has no `--json`: Toolup reads its first line,
/// `Default Node.js version: lts` or `Default pnpm version: 10.34.10`. `Some(None)` when the user
/// set none (`Default pnpm version: not configured`, `No default Node.js version configured.`),
/// `None` when the first line is neither.
fn default_of(vp: &Path, machine: &Machine, component: Component) -> Option<Option<String>> {
    let words = ["env", "default", component.as_str()].map(str::to_string);
    let output = process::run_in(vp, &words, &[], Some(&machine.home), LIMIT)?;
    let name = match component {
        Component::Node => "Node.js",
        other => other.as_str(),
    };
    let line = output.stdout.lines().next()?.trim();
    if line.starts_with(&format!("No default {name} version")) {
        return Some(None);
    }
    let selector = line.strip_prefix(&format!("Default {name} version: "))?;
    // A package manager's default may end in `+<hash>`, which `vp env list` leaves out.
    let selector = selector.split('+').next().unwrap_or_default().trim();
    match selector {
        "" => None,
        "not configured" => Some(None),
        selector => Some(Some(selector.to_string())),
    }
}

/// The Node.js the home directory runs, as `vp env current` says. Its version is the newest one
/// the default allows: with the default `lts`, the newest LTS, downloaded or not.
pub fn current(vp: &Path, machine: &Machine) -> Result<Current, String> {
    current_of(vp, machine, Component::Node)
}

/// What the home directory runs of `component`, as `vp env current` says. A package manager
/// follows npm's newest release unless the user set a default: Vite+ asks the registry.
pub fn current_of(vp: &Path, machine: &Machine, component: Component) -> Result<Current, String> {
    #[derive(Deserialize)]
    struct Node {
        node: Current,
    }
    #[derive(Deserialize)]
    struct Manager {
        package_manager: Current,
    }
    match component {
        Component::Node => ask::<Node>(vp, machine, &["current"]).map(|answer| answer.node),
        other => ask::<Manager>(vp, machine, &["current", other.as_str()])
            .map(|answer| answer.package_manager),
    }
}
