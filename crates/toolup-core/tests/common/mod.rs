//! Helpers that lay out a machine in a temporary directory.
#![allow(dead_code)]

use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

/// Writes an executable that prints `output`.
pub fn executable(path: &Path, output: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, format!("#!/bin/sh\ncat <<'END'\n{output}\nEND\n")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

pub fn link(target: &Path, at: &Path) {
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    symlink(target, at).unwrap();
}

pub fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A Homebrew formula in the Cellar, with its executables linked into `bin`.
pub fn formula(brew: &Path, name: &str, keg: &str, bins: &[&str], requested: bool) {
    let dir = brew.join("Cellar").join(name).join(keg);
    write(
        &dir.join("INSTALL_RECEIPT.json"),
        &format!(r#"{{"installed_on_request": {requested}}}"#),
    );
    link(&dir, &brew.join("opt").join(name));
    for bin in bins {
        executable(
            &dir.join("bin").join(bin),
            &format!("{bin} from the Cellar"),
        );
        link(&dir.join("bin").join(bin), &brew.join("bin").join(bin));
    }
}

/// A Homebrew cask that puts `app` in place and links the command `bin` to it, with the receipt
/// Homebrew writes. `app` is in the directory for apps, outside Homebrew's prefix.
pub fn cask(brew: &Path, tap: &str, name: &str, version: &str, app: &Path, bin: &str) {
    std::fs::create_dir_all(brew.join("Cellar")).unwrap();
    let dir = brew.join("Caskroom").join(name);
    std::fs::create_dir_all(dir.join(version)).unwrap();
    let app_path = app.display();
    write(
        &dir.join(".metadata/INSTALL_RECEIPT.json"),
        &format!(
            r#"{{"installed_on_request": true, "time": 1792999080,
                "source": {{"tap": "{tap}", "version": "{version}"}},
                "uninstall_artifacts": [
                    {{"app": ["Some.app"]}},
                    {{"binary": ["{app_path}", {{"target": "{bin}"}}]}},
                    {{"zap": [{{"trash": ["~/Library/Preferences/some.plist"]}}]}}
                ]}}"#
        ),
    );
    link(app, &brew.join("bin").join(bin));
}

/// Writes an executable shell script.
pub fn script(path: &Path, body: &str) {
    write(path, &format!("#!/bin/sh\nPATH=/bin:/usr/bin\n{body}\n"));
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A `vp` that prints `version` and answers `vp env list --json` and `vp env current --json` with
/// `list` and `current`, from whatever directory it runs in. It answers no question about a
/// package manager.
pub fn vite_plus(path: &Path, version: &str, list: &str, current: &str) {
    vite_plus_with(path, version, list, current, &[]);
}

/// [`vite_plus`] that also answers `vp env current <manager> --json` for each of `managers`, with
/// the text beside the manager's name. It refuses the others, as `vp` does when it cannot reach
/// the registry.
pub fn vite_plus_with(
    path: &Path,
    version: &str,
    list: &str,
    current: &str,
    managers: &[(&str, &str)],
) {
    let answers: String = managers
        .iter()
        .map(|(manager, answer)| {
            format!("\"env current {manager} --json\") cat <<'END'\n{answer}\nEND\n;;\n")
        })
        .collect();
    script(
        path,
        &format!(
            "case \"$*\" in\n\
             \"env list --json\") cat <<'END'\n{list}\nEND\n;;\n\
             \"env current --json\") cat <<'END'\n{current}\nEND\n;;\n\
             {answers}\
             \"env current \"*) echo \"error: could not reach the registry\" >&2; exit 1 ;;\n\
             *) echo \"vp v{version}\" ;;\n\
             esac"
        ),
    );
}

/// What `vp env current <manager> --json` prints of `version`.
pub fn manager_current(manager: &str, version: &str, source: &str, installed: bool) -> String {
    format!(
        r#"{{"package_manager": {{"name": "{manager}", "version": "{version}", "source": "{source}", "installed": {installed}, "mode": "managed"}}}}"#
    )
}
