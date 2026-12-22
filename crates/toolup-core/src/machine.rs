//! What the scan reads from the machine: its platform, the home directory, PATH and the
//! environment. Tests build a `Machine` over a temporary directory.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::catalog::Platform;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Arch {
    X64,
    Arm64,
}

#[derive(Debug, Clone)]
pub struct Machine {
    pub platform: Platform,
    pub arch: Arch,
    pub home: PathBuf,
    /// The directories of PATH, in order.
    pub path: Vec<PathBuf>,
    /// The extensions Windows tries for a command, lowercase, with the dot.
    pub pathext: Vec<String>,
    pub env: BTreeMap<String, String>,
}

impl Machine {
    /// The machine this program runs on.
    pub fn current() -> Machine {
        let env: BTreeMap<String, String> = std::env::vars().collect();
        let platform = Platform::current();
        let home = env.get(if platform == Platform::Windows {
            "USERPROFILE"
        } else {
            "HOME"
        });
        let pathext = env
            .get("PATHEXT")
            .map_or(".com;.exe;.bat;.cmd", String::as_str);
        Machine {
            platform,
            arch: if cfg!(target_arch = "aarch64") {
                Arch::Arm64
            } else {
                Arch::X64
            },
            home: home.map(PathBuf::from).unwrap_or_default(),
            path: std::env::var_os("PATH")
                .map(|path| std::env::split_paths(&path).collect())
                .unwrap_or_default(),
            pathext: pathext
                .split(';')
                .filter(|ext| !ext.is_empty())
                .map(str::to_ascii_lowercase)
                .collect(),
            env,
        }
    }

    pub fn var(&self, name: &str) -> Option<&str> {
        // Windows takes a variable's name in any case, and Git Bash passes some in upper case.
        let any_case = || match self.platform {
            Platform::Windows => self
                .env
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(name)),
            _ => None,
        };
        let value = self
            .env
            .get(name)
            .or_else(|| any_case().map(|(_, value)| value));
        value.map(String::as_str).filter(|value| !value.is_empty())
    }

    /// Where Toolup keeps what it remembers on this machine: the history of its tasks, the user's
    /// rules about updates, and the binaries it installed itself.
    pub fn data_dir(&self) -> PathBuf {
        if self.platform != Platform::Windows {
            return self.home.join(".local/share/toolup");
        }
        let local = self.var("LOCALAPPDATA").map(PathBuf::from);
        local
            .unwrap_or_else(|| self.home.join("AppData").join("Local"))
            .join("toolup")
    }

    /// Where the commands of the binaries Toolup installs itself go. On Windows it is a directory
    /// of Toolup's own: nothing else keeps commands in one place there.
    pub fn bin_dir(&self) -> PathBuf {
        match self.platform {
            Platform::Windows => self.data_dir().join("bin"),
            _ => self.home.join(".local/bin"),
        }
    }

    /// Replaces a leading `~` with the home directory and `%NAME%` with that variable.
    /// `%USERPROFILE%` is the home directory, and `%HOMEBREW_PREFIX%` [`Machine::homebrew_prefix`].
    pub fn expand(&self, template: &str) -> PathBuf {
        let home = self.home.to_string_lossy();
        let mut text = match template.strip_prefix('~') {
            Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
                format!("{home}{rest}")
            }
            _ => template.to_string(),
        };
        while let Some(start) = text.find('%') {
            let Some(length) = text[start + 1..].find('%') else {
                break;
            };
            let name = &text[start + 1..start + 1 + length];
            let value = match name {
                "USERPROFILE" => home.to_string(),
                "HOMEBREW_PREFIX" => self
                    .homebrew_prefix()
                    .map(|prefix| prefix.display().to_string())
                    .unwrap_or_default(),
                _ => self.var(name).unwrap_or_default().to_string(),
            };
            text.replace_range(start..start + length + 2, &value);
        }
        PathBuf::from(text)
    }

    /// Where Homebrew is: `HOMEBREW_PREFIX`, which `brew shellenv` sets in a shell, else the
    /// prefix Homebrew's installer picks on this machine. A window started from the Dock has no
    /// shell's variables.
    pub fn homebrew_prefix(&self) -> Option<PathBuf> {
        if let Some(prefix) = self.var("HOMEBREW_PREFIX") {
            return Some(PathBuf::from(prefix));
        }
        let prefix = match (self.platform, self.arch) {
            (Platform::Macos, Arch::Arm64) => "/opt/homebrew",
            (Platform::Macos, Arch::X64) => "/usr/local",
            (Platform::Linux, _) => "/home/linuxbrew/.linuxbrew",
            (Platform::Windows, _) => return None,
        };
        Some(PathBuf::from(prefix))
    }

    /// Every place on PATH that has the executable `bin`, in PATH order.
    pub fn find_all(&self, bin: &str) -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = Vec::new();
        for dir in &self.path {
            let candidate = self.executable_in(dir, bin);
            if let Some(path) = candidate
                && !found.contains(&path)
            {
                found.push(path);
            }
        }
        found
    }

    /// The executables in `dir`, by the name a shell takes, in the order of their names. A file
    /// whose name starts with a dot is none.
    pub fn executables(&self, dir: &Path) -> Vec<(String, PathBuf)> {
        let windows = self.platform == Platform::Windows;
        let mut found: Vec<(String, PathBuf)> = Vec::new();
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(file) = entry.file_name().into_string() else {
                continue;
            };
            let name = match windows {
                false => Some(file.as_str()),
                true => self.pathext.iter().find_map(|ext| {
                    let at = file.len().checked_sub(ext.len())?;
                    let (name, end) = file.split_at_checked(at)?;
                    end.eq_ignore_ascii_case(ext).then_some(name)
                }),
            };
            let Some(name) = name.filter(|name| !name.is_empty() && !name.starts_with('.')) else {
                continue;
            };
            // On Windows one command may have a script for each shell.
            if let Some(path) = self.executable_in(dir, name)
                && !found.iter().any(|(known, _)| known == name)
            {
                found.push((name.to_string(), path));
            }
        }
        found.sort();
        found
    }

    /// The executable `bin` in `dir`, if it is there.
    pub fn executable_in(&self, dir: &Path, bin: &str) -> Option<PathBuf> {
        if self.platform != Platform::Windows {
            let path = dir.join(bin);
            return is_executable(&path).then_some(path);
        }
        // The files in WindowsApps with no content point to the Microsoft Store: `python.exe`
        // there opens the Store when Python is not installed.
        let store_aliases =
            dir.ends_with("Microsoft/WindowsApps") || dir.ends_with("Microsoft\\WindowsApps");
        self.pathext
            .iter()
            .map(|ext| dir.join(format!("{bin}{ext}")))
            .find(|path| {
                path.metadata().is_ok_and(|metadata| {
                    metadata.is_file() && !(store_aliases && metadata.len() == 0)
                })
            })
    }
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

/// How the Toolup at `exe` was installed, judged by where it lies: Homebrew keeps a formula in
/// `Cellar/toolup/<version>`, Scoop an app in `scoop/apps/toolup/<version>` (the desktop app in
/// `toolup-app`), and the install scripts unpack the terminal app into `toolup/self`. `None` for
/// any other copy, such as one from a release.
pub fn installed_by(exe: &Path) -> Option<crate::SourceKind> {
    let parts: Vec<String> = exe
        .components()
        .map(|part| part.as_os_str().to_string_lossy().to_lowercase())
        .collect();
    let follows = |first: &str, second: &str| {
        parts
            .windows(2)
            .any(|pair| pair[0] == first && pair[1] == second)
    };
    let scoop = parts.iter().any(|part| part == "scoop");
    if follows("cellar", "toolup") {
        Some(crate::SourceKind::Homebrew)
    } else if scoop && (follows("apps", "toolup") || follows("apps", "toolup-app")) {
        Some(crate::SourceKind::Scoop)
    } else if parts.len() >= 3 && follows("toolup", "self") && parts[parts.len() - 2] == "self" {
        Some(crate::SourceKind::Script)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine(platform: Platform) -> Machine {
        Machine {
            platform,
            arch: Arch::Arm64,
            home: PathBuf::from("/home/ada"),
            path: Vec::new(),
            pathext: vec![".exe".to_string(), ".cmd".to_string()],
            env: BTreeMap::from([(
                "LOCALAPPDATA".to_string(),
                "C:/Users/ada/AppData/Local".to_string(),
            )]),
        }
    }

    #[test]
    fn windows_names_a_variable_in_any_case() {
        // Git Bash passes `ProgramFiles` to the programs it starts as `PROGRAMFILES`.
        let mut windows = machine(Platform::Windows);
        let program_files = "C:/Program Files".to_string();
        windows
            .env
            .insert("PROGRAMFILES".to_string(), program_files.clone());
        assert_eq!(windows.var("ProgramFiles"), Some("C:/Program Files"));
        assert_eq!(
            windows.var("LocalAppData"),
            Some("C:/Users/ada/AppData/Local")
        );
        // Elsewhere a variable's name is case-sensitive.
        let mut linux = machine(Platform::Linux);
        linux.env.insert("PROGRAMFILES".to_string(), program_files);
        assert_eq!(linux.var("ProgramFiles"), None);
    }

    #[test]
    fn expands_the_home_directory_and_variables() {
        let machine = machine(Platform::Linux);
        assert_eq!(
            machine.expand("~/.local/bin"),
            PathBuf::from("/home/ada/.local/bin")
        );
        assert_eq!(machine.expand("~"), PathBuf::from("/home/ada"));
        assert_eq!(machine.expand("~user/bin"), PathBuf::from("~user/bin"));
        assert_eq!(
            machine.expand("%USERPROFILE%/.local/bin"),
            PathBuf::from("/home/ada/.local/bin")
        );
        assert_eq!(
            machine.expand("%LOCALAPPDATA%/pnpm"),
            PathBuf::from("C:/Users/ada/AppData/Local/pnpm")
        );
        assert_eq!(machine.expand("%MISSING%/x"), PathBuf::from("/x"));
    }

    #[test]
    fn homebrew_is_where_its_installer_puts_it_unless_the_shell_says_otherwise() {
        let on = |platform, arch| {
            let machine = Machine {
                arch,
                ..machine(platform)
            };
            machine.expand("%HOMEBREW_PREFIX%/bin")
        };
        assert_eq!(
            on(Platform::Macos, Arch::Arm64),
            PathBuf::from("/opt/homebrew/bin")
        );
        assert_eq!(
            on(Platform::Macos, Arch::X64),
            PathBuf::from("/usr/local/bin")
        );
        assert_eq!(
            on(Platform::Linux, Arch::X64),
            PathBuf::from("/home/linuxbrew/.linuxbrew/bin")
        );
        let mut machine = machine(Platform::Macos);
        machine
            .env
            .insert("HOMEBREW_PREFIX".to_string(), "/Users/ada/brew".to_string());
        assert_eq!(
            machine.expand("%HOMEBREW_PREFIX%/bin"),
            PathBuf::from("/Users/ada/brew/bin")
        );
    }

    #[test]
    fn keeps_its_data_where_the_platform_keeps_a_programs_data() {
        assert_eq!(
            machine(Platform::Macos).data_dir(),
            PathBuf::from("/home/ada/.local/share/toolup")
        );
        let mut windows = machine(Platform::Windows);
        assert_eq!(
            windows.data_dir(),
            PathBuf::from("C:/Users/ada/AppData/Local").join("toolup")
        );
        windows.env.clear();
        assert_eq!(
            windows.data_dir(),
            PathBuf::from("/home/ada")
                .join("AppData")
                .join("Local")
                .join("toolup")
        );
    }

    #[test]
    fn windows_tries_the_extensions_and_skips_store_aliases() {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        let apps = root.path().join("Microsoft/WindowsApps");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&apps).unwrap();
        std::fs::write(bin.join("pnpm.cmd"), "@echo off").unwrap();
        std::fs::write(apps.join("python.exe"), "").unwrap();
        std::fs::write(apps.join("winget.exe"), "MZ").unwrap();

        let mut machine = machine(Platform::Windows);
        machine.path = vec![apps.clone(), bin.clone()];
        assert_eq!(machine.find_all("pnpm"), [bin.join("pnpm.cmd")]);
        assert_eq!(machine.find_all("python"), Vec::<PathBuf>::new());
        assert_eq!(machine.find_all("winget"), [apps.join("winget.exe")]);
    }

    #[test]
    fn tells_how_toolup_itself_was_installed() {
        use crate::SourceKind;
        let by = |path: &str| installed_by(Path::new(path));
        assert_eq!(
            by("/opt/homebrew/Cellar/toolup/0.5.2/bin/toolup"),
            Some(SourceKind::Homebrew)
        );
        assert_eq!(
            by("/home/linuxbrew/.linuxbrew/Cellar/toolup/0.5.2/libexec/toolup"),
            Some(SourceKind::Homebrew)
        );
        assert_eq!(
            by("/Users/me/scoop/apps/toolup/0.6.0/toolup.exe"),
            Some(SourceKind::Scoop)
        );
        // The desktop app from Scoop's bucket.
        assert_eq!(
            by("/Users/me/scoop/apps/toolup-app/0.6.0/Toolup.exe"),
            Some(SourceKind::Scoop)
        );
        // install.sh and install.ps1 unpack the terminal app into <data>/toolup/self.
        assert_eq!(
            by("/home/me/.local/share/toolup/self/toolup"),
            Some(SourceKind::Script)
        );
        assert_eq!(
            by("/Users/me/AppData/Local/toolup/self/toolup.exe"),
            Some(SourceKind::Script)
        );
        // install.sh --app puts the desktop app beside it: that one updates itself.
        assert_eq!(by("/home/me/.local/share/toolup/app/Toolup"), None);
        assert_eq!(by("/Users/me/.local/bin/toolup"), None);
        assert_eq!(by("/Applications/Toolup.app/Contents/MacOS/Toolup"), None);
    }
}
