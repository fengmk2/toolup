//! WinGet, the package manager that comes with Windows: where it keeps the portable packages it
//! installs, what the exit codes of its command mean, and what it reports as installed through
//! its COM interface (`com`, Windows only).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::catalog::{Catalog, Method, Platform, SourceKind, Tool};
use crate::machine::Machine;
use crate::sources::{self, Package};

#[cfg(windows)]
#[allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    dead_code,
    clippy::all
)]
#[rustfmt::skip]
mod bindings;
#[cfg(windows)]
mod com;

/// The `winget` source as WinGet names it in the directory of a portable package:
/// `<package id>_Microsoft.Winget.Source_8wekyb3d8bbwe`.
const SOURCE_ID: &str = "Microsoft.Winget.Source_8wekyb3d8bbwe";

/// Microsoft's command that registers App Installer, which brings `winget` and its COM interface,
/// for the current user. Windows registers it at the first sign-in, and sometimes not in time.
pub const REGISTER: &str = "Add-AppxPackage -RegisterByFamilyName -MainPackage Microsoft.DesktopAppInstaller_8wekyb3d8bbwe";

/// Where WinGet keeps portable packages and links their commands: the user's directory, then the
/// machine's.
fn roots(machine: &Machine) -> Vec<PathBuf> {
    let user = machine.var("LOCALAPPDATA").map(|local| {
        let local = Path::new(local);
        local.join("Microsoft").join("WinGet")
    });
    let machine_wide = ["ProgramFiles", "ProgramFiles(x86)"]
        .into_iter()
        .filter_map(|name| Some(Path::new(machine.var(name)?).join("WinGet")));
    user.into_iter().chain(machine_wide).collect()
}

/// The directories WinGet links the commands of portable packages into. WinGet adds the user's one
/// to the PATH of new programs, not to the PATH of a program that runs already.
pub fn links(machine: &Machine) -> Vec<PathBuf> {
    if machine.platform != Platform::Windows {
        return Vec::new();
    }
    roots(machine)
        .into_iter()
        .map(|root| root.join("Links"))
        .collect()
}

/// The directories installers put programs in: Program Files, and the user's own Programs
/// directory. WinGet reports a package an MSI installed without its directory when the MSI
/// records none, as the GitHub CLI's does.
pub fn installer_dirs(machine: &Machine) -> Vec<PathBuf> {
    let local = machine
        .var("LOCALAPPDATA")
        .map(|local| Path::new(local).join("Programs"));
    ["ProgramFiles", "ProgramFiles(x86)"]
        .into_iter()
        .filter_map(|name| Some(PathBuf::from(machine.var(name)?)))
        .chain(local)
        .collect()
}

/// The WinGet id of the portable package `real_path` lies in: WinGet keeps each one in a directory
/// `Packages/<id>_<source>`.
pub fn portable(machine: &Machine, real_path: &Path) -> Option<String> {
    if machine.platform != Platform::Windows {
        return None;
    }
    roots(machine).iter().find_map(|root| {
        let packages = sources::real(&root.join("Packages"));
        let inside = real_path.strip_prefix(packages).ok()?;
        let dir = inside.components().next()?.as_os_str().to_str()?;
        let id = dir.strip_suffix(SOURCE_ID)?.strip_suffix('_')?;
        Some(id.to_string())
    })
}

/// The tool's WinGet package, when the directory WinGet keeps it in as a portable package is
/// there. A command in a Links directory that is not a link to its package (a copy, or a hard
/// link) is placed by this.
pub fn portable_of(machine: &Machine, tool: &Tool) -> Option<String> {
    let id = recipe_package(tool, machine.platform)?;
    let dir = format!("{id}_{SOURCE_ID}");
    roots(machine)
        .iter()
        .any(|root| root.join("Packages").join(&dir).is_dir())
        .then(|| id.to_string())
}

/// The package the tool's WinGet recipe installs on `platform`.
fn recipe_package(tool: &Tool, platform: Platform) -> Option<&str> {
    match &tool.recipe(platform)?.method {
        Method::Winget(package) => Some(&package.package),
        _ => None,
    }
}

/// The `winget` command. App Installer puts it in the user's WindowsApps directory as an app
/// execution alias, an empty file that the PATH search skips with the Microsoft Store's aliases.
pub fn command(machine: &Machine) -> Option<PathBuf> {
    let on_path = machine.find_all("winget").into_iter().next();
    on_path.or_else(|| {
        let local = Path::new(machine.var("LOCALAPPDATA")?);
        let alias = local
            .join("Microsoft")
            .join("WindowsApps")
            .join("winget.exe");
        alias.symlink_metadata().is_ok().then_some(alias)
    })
}

/// Why a task found no `winget` command.
pub fn missing() -> String {
    format!(
        "`winget` was not found: App Installer, which brings it, is not installed or not \
         registered for this user. To register it, run in PowerShell: {REGISTER}"
    )
}

/// What an exit code of the `winget` command means, for the codes a task meets: `Ok` with a line
/// when the task still did what it was for, `Err` with why it failed. The command ends with an
/// HRESULT, from WinGet's list of return codes
/// (winget-cli, `doc/windows/package-manager/winget/returnCodes.md`).
pub fn ended(code: i32) -> Option<Result<&'static str, &'static str>> {
    Some(match code as u32 {
        0x8A15_002B => Ok("WinGet has no newer version of the package than the one installed."),
        0x8A15_0109 => Ok("Restart Windows to finish the installation."),
        0x8A15_0010 => Err(
            "no installer of the package fits this machine. Toolup asks for one that installs \
             for the current user.",
        ),
        0x8A15_0014 => Err("WinGet found no installed package with this id."),
        0x8A15_0041 => Err(
            "the package asks you to accept its agreements, and Toolup accepts none for you. \
             Run the command in a terminal to read them.",
        ),
        0x8A15_0046 => Err(
            "a WinGet source asks you to accept its agreements, and Toolup accepts none for you.",
        ),
        0x8A15_0068 => {
            Err("the package is pinned in WinGet (`winget pin`), which holds its version.")
        }
        0x8A15_007D => Err(
            "WinGet changes no package installed for the user from a program that runs as \
             administrator. Start Toolup without administrator rights.",
        ),
        0x8A15_008E => Err(
            "the newer version installs another way than the installed one. Uninstall the \
             package, then install it again.",
        ),
        0x8A15_0101 => Err("the program is running. Close it, then try again."),
        0x8A15_0102 => Err("another installation is running. Try again when it ends."),
        _ => return None,
    })
}

/// A package WinGet reports as installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    /// The package's id in the `winget` source (`Git.Git`). A program the source does not know
    /// has an id of WinGet's own (`ARP\Machine\X64\...`).
    pub id: String,
    pub version: Option<String>,
    /// The version the `winget` source would install, when it is newer than the installed one.
    pub newer: Option<String>,
    /// Where the installer put the program, as Windows records it.
    pub location: Option<PathBuf>,
}

/// What WinGet reports as installed, each package matched against the `winget` source. Only
/// Windows answers; elsewhere the list is empty.
pub fn installed(machine: &Machine) -> Result<Vec<Installed>, String> {
    if machine.platform != Platform::Windows {
        return Ok(Vec::new());
    }
    read()
}

#[cfg(windows)]
fn read() -> Result<Vec<Installed>, String> {
    // COM starts once per thread, and the thread that calls this may have started it otherwise.
    std::thread::scope(|scope| scope.spawn(com::installed).join())
        .unwrap_or_else(|_| Err("reading WinGet's packages stopped unexpectedly".to_string()))
}

#[cfg(not(windows))]
fn read() -> Result<Vec<Installed>, String> {
    Ok(Vec::new())
}

/// The catalog's packages among `installed`. WinGet reports every program on the machine, the
/// browsers and office suites too: Toolup keeps the ones a WinGet recipe names.
pub fn packages(catalog: &Catalog, installed: &[Installed]) -> Vec<Package> {
    let recipes: Vec<&str> = catalog
        .tools()
        .iter()
        .flat_map(|tool| &tool.recipes)
        .filter_map(|recipe| match &recipe.method {
            Method::Winget(package) => Some(package.package.as_str()),
            _ => None,
        })
        .collect();
    installed
        .iter()
        .filter_map(|package| {
            // WinGet matches ids without regard to case.
            let id = recipes
                .iter()
                .find(|id| id.eq_ignore_ascii_case(&package.id))?;
            Some(Package {
                source: SourceKind::Winget,
                name: id.to_string(),
                version: package.version.clone(),
                bins: Vec::new(),
                requested: true,
                held: false,
                cask: false,
                location: package.location.clone(),
                installed_at: None,
                needs: Vec::new(),
            })
        })
        .collect()
}

/// The packages WinGet can update, by id, with the version it would install.
pub fn outdated(machine: &Machine) -> Result<BTreeMap<String, String>, String> {
    let installed = installed(machine)?;
    Ok(installed
        .into_iter()
        .filter_map(|package| Some((package.id, package.newer?)))
        .collect())
}

/// The directories of a program WinGet placed at `location` that may hold its commands: the
/// location itself, and its `bin` and `cmd` directories (Git for Windows keeps `git.exe` in
/// `cmd`).
pub fn command_dirs(location: &Path) -> [PathBuf; 3] {
    [
        location.to_path_buf(),
        location.join("bin"),
        location.join("cmd"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::Arch;

    fn windows(local: &Path) -> Machine {
        Machine {
            platform: Platform::Windows,
            arch: Arch::X64,
            home: local.join("home"),
            path: Vec::new(),
            pathext: vec![".exe".to_string()],
            env: BTreeMap::from([("LOCALAPPDATA".to_string(), local.display().to_string())]),
        }
    }

    #[test]
    fn a_portable_package_is_known_by_its_directory() {
        let root = tempfile::tempdir().unwrap();
        let local = sources::real(root.path());
        let machine = windows(&local);
        let packages = local.join("Microsoft/WinGet/Packages");
        let jq = packages.join("jqlang.jq_Microsoft.Winget.Source_8wekyb3d8bbwe/jq.exe");
        let rg = packages.join(
            "BurntSushi.ripgrep.MSVC_Microsoft.Winget.Source_8wekyb3d8bbwe/ripgrep-16.0.0-x86_64-pc-windows-msvc/rg.exe",
        );
        for path in [&jq, &rg] {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        }
        assert_eq!(portable(&machine, &jq).as_deref(), Some("jqlang.jq"));
        assert_eq!(
            portable(&machine, &rg).as_deref(),
            Some("BurntSushi.ripgrep.MSVC")
        );
        // A package from another source, and a file outside the packages.
        let other = packages.join("Some.Tool_Another.Source/tool.exe");
        assert_eq!(portable(&machine, &other), None);
        assert_eq!(portable(&machine, &local.join("jq.exe")), None);
        // Only on Windows.
        let mac = Machine {
            platform: Platform::Macos,
            ..machine.clone()
        };
        assert_eq!(portable(&mac, &jq), None);
        assert_eq!(
            links(&machine),
            [local.join("Microsoft").join("WinGet").join("Links")]
        );
    }

    #[test]
    fn the_exit_codes_a_task_meets_say_what_happened() {
        // `winget upgrade` with nothing newer: the package is as new as WinGet has it.
        assert!(matches!(ended(0x8A15_002B_u32 as i32), Some(Ok(_))));
        assert!(
            matches!(ended(-1978335212), Some(Err(text)) if text.contains("no installed package"))
        );
        assert!(
            matches!(ended(0x8A15_007D_u32 as i32), Some(Err(text)) if text.contains("administrator"))
        );
        assert_eq!(ended(1), None);
    }

    #[test]
    fn of_what_winget_reports_the_catalog_keeps_its_own_packages() {
        let installed = [
            Installed {
                id: "git.git".to_string(),
                version: Some("2.56.1.2".to_string()),
                newer: Some("2.57.0".to_string()),
                location: Some(PathBuf::from("C:/Program Files/Git")),
            },
            Installed {
                id: "Mozilla.Firefox".to_string(),
                version: Some("140.0".to_string()),
                newer: None,
                location: None,
            },
            Installed {
                id: r"ARP\Machine\X64\Git_is1".to_string(),
                version: None,
                newer: None,
                location: None,
            },
        ];
        let packages = packages(Catalog::builtin(), &installed);
        let found: Vec<_> = packages
            .iter()
            .map(|package| (package.name.as_str(), package.version.as_deref()))
            .collect();
        assert_eq!(found, [("Git.Git", Some("2.56.1.2"))]);
        assert_eq!(
            packages[0].location.as_deref(),
            Some(Path::new("C:/Program Files/Git"))
        );
    }
}
