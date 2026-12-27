//! Opening an installed tool: its app when it is one, or its command in a terminal window when the
//! catalog says the command is a session to work in. macOS only so far.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde::{Deserialize, Serialize};

use crate::catalog::{Catalog, Platform};
use crate::machine::Machine;
use crate::scan::{Instance, Report};
use crate::{process, store};

/// macOS's own opener. A window from the Dock has a short PATH, so it is named in full.
const OPENER: &str = "/usr/bin/open";

/// What opening an installation does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "with", rename_all = "lowercase")]
pub enum Opening {
    /// Opens the app at `path`, a bundle.
    App { path: PathBuf },
    /// Runs the command in a new terminal window.
    Terminal,
}

/// The installation a request to open names, by its place in the report.
#[derive(Debug, Clone, Deserialize)]
pub struct Request {
    pub tool: String,
    pub instance: usize,
}

/// What opening `instance` of the tool or package `name` does. `terminal`: the catalog says its
/// command is a session. `None`: Toolup does not open it.
pub(crate) fn opening(
    name: &str,
    terminal: bool,
    instance: &Instance,
    platform: Platform,
) -> Option<Opening> {
    if platform != Platform::Macos {
        return None;
    }
    let command = instance.path.as_ref()?;
    // The outermost bundle: an app keeps helper apps inside its own. A command of another app's
    // is not that app: Xcode's `git` does not open Xcode.
    let bundle = instance.real_path.as_ref().and_then(|real| {
        let bundles = real.ancestors().filter(|dir| {
            dir.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("app"))
        });
        bundles.last()
    });
    let own = |bundle: &&Path| {
        let stem = bundle.file_stem().unwrap_or_default().to_string_lossy();
        instance.cask || stem.eq_ignore_ascii_case(name)
    };
    if let Some(bundle) = bundle.filter(own) {
        return Some(Opening::App {
            path: bundle.to_path_buf(),
        });
    }
    (terminal && command.is_absolute()).then_some(Opening::Terminal)
}

/// Opens the installation `request` names. Returns once macOS took the request, not when the tool
/// ends.
pub fn open(
    catalog: &Catalog,
    machine: &Machine,
    report: &Report,
    request: &Request,
) -> Result<(), String> {
    open_by(Path::new(OPENER), catalog, machine, report, request)
}

fn open_by(
    opener: &Path,
    catalog: &Catalog,
    machine: &Machine,
    report: &Report,
    request: &Request,
) -> Result<(), String> {
    let id = &request.tool;
    let (name, instances) = report
        .installed(id)
        .ok_or_else(|| format!("`{id}` is not installed"))?;
    let instance = instances
        .get(request.instance)
        .ok_or_else(|| format!("`{id}` has no such installation"))?;
    let terminal = catalog.tool(id).is_some_and(|tool| tool.terminal);
    let target = match opening(name, terminal, instance, machine.platform) {
        Some(Opening::App { path }) => path,
        Some(Opening::Terminal) => {
            let command = instance.path.as_deref().unwrap_or(Path::new(""));
            write_script(machine, &instance.bin, command)?
        }
        None => return Err(format!("Toolup does not open `{id}`")),
    };
    let output = process::command(opener)
        .arg(&target)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("{}: {error}", opener.display()))?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    Err(match said.trim() {
        "" => format!("{}: {}", opener.display(), output.status),
        said => said.to_string(),
    })
}

/// Writes the script that runs `command`, and returns where it is. macOS opens a `.command` file in
/// the user's terminal: Terminal, or the one the user made the default for such files. Asking
/// Terminal through AppleScript instead would need the user's permission to control it.
fn write_script(machine: &Machine, bin: &str, command: &Path) -> Result<PathBuf, String> {
    let command = command
        .to_str()
        .ok_or_else(|| format!("{}: the path is not UTF-8", command.display()))?;
    // The window's title shows the file's name.
    let name: String = bin
        .chars()
        .map(|c| if c == '/' { '-' } else { c })
        .collect();
    let file = machine.data_dir().join(format!("open/{name}.command"));
    let failed = |error: std::io::Error| format!("{}: {error}", file.display());
    store::save_private(&file, &script(command)).map_err(failed)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let owner_runs = std::fs::Permissions::from_mode(0o700);
        std::fs::set_permissions(&file, owner_runs).map_err(failed)?;
    }
    Ok(file)
}

/// The terminal starts the user's shell first, so the command has the PATH the user's shell sets.
fn script(command: &str) -> String {
    let quoted = command.replace('\'', r"'\''");
    format!("#!/bin/sh\n# Written by Toolup.\ncd ~ || exit\nexec '{quoted}'\n")
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::catalog::{Category, SourceKind};
    use crate::machine::Arch;
    use crate::scan::{Standing, ToolReport};
    use std::os::unix::fs::PermissionsExt;

    fn instance(path: &Path, real_path: &Path) -> Instance {
        Instance {
            source: SourceKind::Unknown,
            manager: None,
            package: None,
            version: None,
            bin: "claude".to_string(),
            path: Some(path.to_path_buf()),
            on_path: true,
            real_path: Some(real_path.to_path_buf()),
            active: true,
            standing: Standing::ReadOnly,
            latest: None,
            outdated: false,
            held: false,
            cask: false,
            rule: None,
            opens: None,
        }
    }

    fn at(path: &str) -> Instance {
        instance(Path::new("/opt/homebrew/bin/tool"), Path::new(path))
    }

    fn app(path: &str) -> Option<Opening> {
        Some(Opening::App { path: path.into() })
    }

    #[test]
    fn a_command_inside_its_own_app_opens_the_app() {
        let codiff = at("/Applications/Codiff.app/Contents/Resources/app/bin/codiff-app");
        let opens = |name, terminal, instance: &Instance| {
            opening(name, terminal, instance, Platform::Macos)
        };
        assert_eq!(
            opens("Codiff", false, &codiff),
            app("/Applications/Codiff.app")
        );
        // The app comes before the terminal, and the outer app before a helper inside it.
        let helper = at("/Applications/Codiff.app/Contents/Helper.app/Contents/MacOS/codiff");
        assert_eq!(
            opens("codiff", true, &helper),
            app("/Applications/Codiff.app")
        );
        // A cask's app may have another name than the package.
        let mut code = at("/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code");
        assert_eq!(opens("visual-studio-code", false, &code), None);
        code.cask = true;
        assert_eq!(
            opens("visual-studio-code", false, &code),
            app("/Applications/Visual Studio Code.app")
        );
        // Xcode's git is not Xcode.
        let git = at("/Applications/Xcode.app/Contents/Developer/usr/bin/git");
        assert_eq!(opens("Git", false, &git), None);
    }

    #[test]
    fn the_catalog_says_which_commands_open_in_a_terminal() {
        let claude = at("/Users/dev/.local/share/claude/versions/2.1.337");
        let on = |terminal, platform| opening("Claude Code", terminal, &claude, platform);
        assert_eq!(on(true, Platform::Macos), Some(Opening::Terminal));
        assert_eq!(on(false, Platform::Macos), None);
        assert_eq!(on(true, Platform::Linux), None);
        assert_eq!(on(true, Platform::Windows), None);
        // A package whose command the scan did not find has nothing to run.
        let mut lost = claude.clone();
        lost.path = None;
        assert_eq!(opening("Claude Code", true, &lost, Platform::Macos), None);

        let terminal = |id: &str| Catalog::builtin().tool(id).unwrap().terminal;
        assert!(terminal("claude-code") && terminal("gemini-cli"));
        assert!(!terminal("ripgrep") && !terminal("codiff"));
    }

    fn executable(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// A Mac in a temporary directory, whose opener writes down what it was given.
    #[test]
    fn opening_hands_macos_a_script_that_runs_that_installation_at_home() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().canonicalize().unwrap();
        let home = base.join("home");
        std::fs::create_dir_all(&home).unwrap();
        // A path a shell would take apart.
        let claude = base.join("it's $HOME; a dir/claude");
        executable(
            &claude,
            "#!/bin/sh\necho \"ran in $(pwd) with $# arguments\"\n",
        );
        let opener = base.join("open");
        let given = base.join("given");
        executable(
            &opener,
            &format!("#!/bin/sh\nprintf %s \"$1\" > '{}'\n", given.display()),
        );
        let machine = Machine {
            platform: Platform::Macos,
            arch: Arch::Arm64,
            home: home.clone(),
            path: Vec::new(),
            pathext: Vec::new(),
            env: Default::default(),
        };
        let mut report: Report = serde_json::from_value(serde_json::json!({
            "platform": "macos", "home": home, "elapsed_ms": 0, "tools": [], "others": [],
            "strays": [], "findings": []
        }))
        .unwrap();
        report.tools.push(ToolReport {
            id: "claude-code".to_string(),
            name: "Claude Code".to_string(),
            category: Category::Ai,
            recipe_source: None,
            instances: vec![instance(&claude, &claude)],
        });
        let ask = |opener: &Path, tool: &str, instance: usize| {
            let request = Request {
                tool: tool.to_string(),
                instance,
            };
            open_by(opener, Catalog::builtin(), &machine, &report, &request)
        };

        ask(&opener, "claude-code", 0).unwrap();
        let script = PathBuf::from(std::fs::read_to_string(&given).unwrap());
        assert_eq!(script, home.join(".local/share/toolup/open/claude.command"));
        let mode = std::fs::metadata(&script).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        let ran = std::process::Command::new(&script)
            .env("HOME", &home)
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&ran.stdout),
            format!("ran in {} with 0 arguments\n", home.display())
        );

        assert!(ask(&opener, "claude-code", 1).is_err());
        assert!(ask(&opener, "ripgrep", 0).is_err());
        // What the opener says reaches the user.
        let refusing = base.join("refusing");
        executable(&refusing, "#!/bin/sh\necho 'no application' >&2\nexit 1\n");
        assert_eq!(
            ask(&refusing, "claude-code", 0),
            Err("no application".to_string())
        );
    }
}
