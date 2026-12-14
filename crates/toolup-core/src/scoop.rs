//! Scoop, a package manager for Windows that installs into the user's own directory and needs no
//! administrator rights. Its root is `SCOOP`, else `%USERPROFILE%\scoop`. `apps\<app>\<version>`
//! holds a version and `apps\<app>\current` leads to the one in use, with the manifest it was
//! installed from and an `install.json` that names its bucket. `shims` holds a small program per
//! command, with a `.shim` file beside it that names the executable it starts. A bucket is a Git
//! repository in `buckets\<bucket>`, with a manifest per app.
//!
//! Toolup reads the apps of the user's root. Apps installed for all users (`scoop install -g`)
//! need administrator rights to change, and the scan leaves them to their owner.

use std::fs;
use std::path::{Path, PathBuf};

use crate::catalog::Platform;
use crate::machine::Machine;
use crate::sources;

/// Where Scoop keeps the user's apps. `None` off Windows.
pub fn root(machine: &Machine) -> Option<PathBuf> {
    if machine.platform != Platform::Windows {
        return None;
    }
    Some(match machine.var("SCOOP") {
        Some(root) => PathBuf::from(root),
        None => machine.home.join("scoop"),
    })
}

/// An app of Scoop that an executable belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    /// `None` for a shim whose `.shim` file does not say which executable it starts.
    pub name: Option<String>,
    pub version: Option<String>,
}

/// The app of the executable found at `path`, which is `real_path` with its links resolved:
/// one inside `apps`, or a shim in `shims`.
pub fn app_of(machine: &Machine, path: &Path, real_path: &Path) -> Option<App> {
    let root = sources::real(&root(machine)?);
    let apps = root.join("apps");
    if let Some(app) = inside(&apps, real_path) {
        return Some(app);
    }
    let dir = sources::real(path.parent()?);
    if dir != root.join("shims") {
        return None;
    }
    let stem = path.file_stem()?.to_string_lossy();
    let shim = fs::read_to_string(dir.join(format!("{stem}.shim"))).unwrap_or_default();
    let target = shim.lines().find_map(shim_target);
    let app = target.and_then(|target| inside(&apps, &sources::real(Path::new(&target))));
    Some(app.unwrap_or(App {
        name: None,
        version: None,
    }))
}

/// The executable a `.shim` line names: `path = "C:\...\rg.exe"`.
fn shim_target(line: &str) -> Option<String> {
    let rest = line
        .trim()
        .strip_prefix("path")?
        .trim_start()
        .strip_prefix('=')?;
    Some(rest.trim().trim_matches('"').to_string())
}

/// The app that `apps\<app>\<version>\...` names.
fn inside(apps: &Path, path: &Path) -> Option<App> {
    let mut parts = path
        .strip_prefix(apps)
        .ok()?
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned());
    let name = parts.next()?;
    let dir = parts.next()?;
    let version = match dir.as_str() {
        "current" => manifest(&apps.join(&name).join("current").join("manifest.json")),
        _ => Some(dir),
    };
    Some(App {
        name: Some(name),
        version,
    })
}

/// The version a manifest gives.
fn manifest(file: &Path) -> Option<String> {
    let text = fs::read_to_string(file).ok()?;
    let json: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    json["version"].as_str().map(str::to_string)
}

/// The version the bucket of an installed app offers, as of the last time Scoop updated its
/// buckets (`scoop update` pulls them). `None` when the app or its bucket is not there.
pub fn latest(machine: &Machine, app: &str) -> Option<String> {
    let root = root(machine)?;
    let current = root.join("apps").join(app).join("current");
    let install = fs::read_to_string(current.join("install.json")).unwrap_or_default();
    let install: serde_json::Value = serde_json::from_str(&install).unwrap_or_default();
    let bucket = install["bucket"].as_str().unwrap_or("main");
    let bucket = root.join("buckets").join(bucket);
    // A bucket keeps its manifests in `bucket`, or at its top.
    let file = format!("{app}.json");
    [bucket.join("bucket").join(&file), bucket.join(&file)]
        .iter()
        .find_map(|file| manifest(file))
}

/// Whether the user's Scoop has the bucket.
pub fn has_bucket(machine: &Machine, bucket: &str) -> bool {
    root(machine).is_some_and(|root| root.join("buckets").join(bucket).is_dir())
}

/// Scoop's command in its own shims, for a PATH that does not have them.
pub fn command(machine: &Machine) -> Option<PathBuf> {
    let shims = root(machine)?.join("shims");
    machine.executable_in(&shims, "scoop")
}

pub fn missing() -> String {
    "`scoop` was not found: Scoop is not installed for this user. Its installer is at \
     https://scoop.sh"
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::Arch;

    fn windows(home: &Path) -> Machine {
        Machine {
            platform: Platform::Windows,
            arch: Arch::X64,
            home: home.to_path_buf(),
            path: Vec::new(),
            pathext: vec![".exe".to_string(), ".cmd".to_string()],
            env: Default::default(),
        }
    }

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn tells_the_app_of_an_executable_and_of_a_shim() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path().canonicalize().unwrap();
        let machine = windows(&home);
        let scoop = home.join("scoop");
        let rg = scoop.join("apps/ripgrep/15.1.0/rg.exe");
        write(&rg, "");
        write(
            &scoop.join("apps/ripgrep/current/manifest.json"),
            "\u{feff}{\"version\": \"15.1.0\"}",
        );
        let shim = scoop.join("shims/rg.exe");
        write(&shim, "");
        write(
            &scoop.join("shims/rg.shim"),
            &format!("path = \"{}\"\n", rg.display()),
        );
        let ripgrep = App {
            name: Some("ripgrep".to_string()),
            version: Some("15.1.0".to_string()),
        };
        assert_eq!(app_of(&machine, &rg, &rg), Some(ripgrep.clone()));
        assert_eq!(app_of(&machine, &shim, &shim), Some(ripgrep.clone()));
        // `current` leads to the version in use: its manifest has the version.
        let current = scoop.join("apps/ripgrep/current/rg.exe");
        assert_eq!(app_of(&machine, &current, &current), Some(ripgrep));

        // A shim that does not say what it starts is still Scoop's.
        let fd = scoop.join("shims/fd.exe");
        write(&fd, "");
        let unknown = App {
            name: None,
            version: None,
        };
        assert_eq!(app_of(&machine, &fd, &fd), Some(unknown));

        let elsewhere = home.join("bin/rg.exe");
        write(&elsewhere, "");
        assert_eq!(app_of(&machine, &elsewhere, &elsewhere), None);
        // Off Windows there is no Scoop.
        let linux = Machine {
            platform: Platform::Linux,
            ..machine
        };
        assert_eq!(app_of(&linux, &rg, &rg), None);
    }

    #[test]
    fn reads_the_latest_version_from_the_apps_bucket() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path().canonicalize().unwrap();
        let root = home.join("custom-scoop");
        let mut machine = windows(&home);
        machine
            .env
            .insert("SCOOP".to_string(), root.display().to_string());
        let current = root.join("apps");
        write(
            &current.join("ripgrep/current/install.json"),
            r#"{"bucket": "main"}"#,
        );
        write(
            &root.join("buckets/main/bucket/ripgrep.json"),
            r#"{"version": "15.2.0"}"#,
        );
        write(
            &current.join("bat/current/install.json"),
            r#"{"bucket": "extras"}"#,
        );
        write(
            &root.join("buckets/extras/bat.json"),
            r#"{"version": "0.26.0"}"#,
        );
        assert_eq!(latest(&machine, "ripgrep").as_deref(), Some("15.2.0"));
        assert_eq!(latest(&machine, "bat").as_deref(), Some("0.26.0"));
        assert_eq!(latest(&machine, "fd"), None);
        assert!(has_bucket(&machine, "extras") && !has_bucket(&machine, "versions"));
    }

    #[test]
    fn reads_the_executable_a_shim_names() {
        assert_eq!(
            shim_target(r#"path = "C:\Users\me\scoop\apps\ripgrep\current\rg.exe""#).as_deref(),
            Some(r"C:\Users\me\scoop\apps\ripgrep\current\rg.exe")
        );
        assert_eq!(shim_target("args = --color"), None);
    }
}
