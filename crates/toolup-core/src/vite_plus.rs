//! Node.js and package managers through Vite+: where `vp` is, and what `vp env` says it keeps.
//!
//! Vite+ puts shims named `node`, `npm`, `pnpm`, `yarn`, `bun` and others into its `bin` directory. A shim runs
//! the version the directory it runs in asks for, and downloads that version first when it is
//! missing. So Toolup never runs a shim to learn a version: it asks `vp env`, from the home
//! directory, where Vite+ uses its global default.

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

/// One version `vp env list` shows. `default`: the user set this exact version as the default,
/// as `vp env default 24.24.0` does. A default that follows releases (`lts`, `latest`) marks none.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Listed {
    pub version: String,
    #[serde(default)]
    pub default: bool,
}

/// The Node.js `vp env current` says the home directory runs.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Current {
    pub version: String,
    /// Downloaded already. A shim downloads it at its next run when it is not.
    #[serde(default)]
    pub installed: bool,
    /// `managed`: the shims run Vite+'s Node.js. `system_first`: they run another one found on
    /// PATH first, as `vp env off node` asks.
    #[serde(default)]
    pub mode: String,
    /// Where that Node.js's `node` lies, downloaded or not.
    #[serde(default)]
    pub bin_path: Option<PathBuf>,
}

impl Current {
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
    pub current: Option<Current>,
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

    /// The version of `component` that the home directory runs: for Node.js the one
    /// `vp env current` names once it is downloaded, else the newest one downloaded.
    pub fn version(&self, component: Component) -> Option<String> {
        if component == Component::Node
            && let Some(current) = self.current.as_ref().filter(|current| current.installed)
        {
            return Some(current.version.clone());
        }
        let listed = self.listed(component).iter().map(|listed| &listed.version);
        listed
            .max_by(|a, b| match crate::version::newer(a, b) {
                true => std::cmp::Ordering::Greater,
                false => std::cmp::Ordering::Less,
            })
            .cloned()
    }

    /// The user set an exact default, which Toolup leaves as it is.
    pub fn held(&self, component: Component) -> bool {
        self.listed(component).iter().any(|listed| listed.default)
    }

    /// The shims run another Node.js found on PATH before Vite+'s.
    pub fn system_first(&self) -> bool {
        self.current
            .as_ref()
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

/// What Vite+ keeps, as `vp env list` and `vp env current` say. `None` when `vp` does not answer.
pub fn state(vp: &Path, machine: &Machine) -> Option<State> {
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
    let list: List = ask(vp, machine, &["list"]).ok()?;
    let managers = list.package_managers;
    Some(State {
        node: list.node,
        npm: managers.npm,
        pnpm: managers.pnpm,
        yarn: managers.yarn,
        bun: managers.bun,
        current: current(vp, machine).ok(),
    })
}

/// The Node.js the home directory runs, as `vp env current` says. Its version is the newest one
/// the default allows: with the default `lts`, the newest LTS, downloaded or not.
pub fn current(vp: &Path, machine: &Machine) -> Result<Current, String> {
    #[derive(Deserialize)]
    struct Answer {
        node: Current,
    }
    ask::<Answer>(vp, machine, &["current"]).map(|answer| answer.node)
}
