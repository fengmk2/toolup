//! The one change Toolup makes outside its own directories: a line in the configuration of the
//! user's shell that puts the bin directory of the binaries it installs on PATH. A plan shows
//! the file and the line before a task adds them. The task adds them once, under a comment that
//! says what added them, and a user who said no is not asked to say it again.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::catalog::Platform;
use crate::machine::Machine;
use crate::{sources, store};

/// The comment above the line.
pub const MARK: &str = "# Added by Toolup: the commands of the tools it installed";

/// A line that puts a directory on PATH, and the file it goes to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathLine {
    /// The directory that PATH does not have.
    pub dir: PathBuf,
    /// The configuration file of the user's shell.
    pub file: PathBuf,
    pub line: String,
    /// The plan adds the line. `false` when the user said no, for this plan or an earlier one.
    pub add: bool,
}

/// Whether PATH has `dir`.
pub fn on_path(machine: &Machine, dir: &Path) -> bool {
    let dir = sources::real(dir);
    machine.path.iter().any(|entry| sources::real(entry) == dir)
}

/// The line that puts the bin directory of Toolup's own installs on PATH. `None` when PATH has
/// the directory, when the shell's configuration has the line already (a new terminal has the
/// directory then), for a shell Toolup does not know, and on Windows, where PATH is a setting of
/// the user's account that this version does not change.
pub fn offer(machine: &Machine) -> Option<PathLine> {
    let dir = machine.bin_dir();
    if on_path(machine, &dir) {
        return None;
    }
    let (file, line) = line_for(machine, &dir)?;
    if has_line(&file, &line) {
        return None;
    }
    Some(PathLine {
        dir,
        file,
        line,
        add: !declined(machine),
    })
}

/// Whether the configuration of the user's shell has the line: a new terminal has the bin
/// directory on PATH, also when this program was started without it.
pub fn configured(machine: &Machine) -> bool {
    let line = line_for(machine, &machine.bin_dir());
    line.is_some_and(|(file, line)| has_line(&file, &line))
}

/// The configuration file of the user's shell, and the line that puts `dir` on PATH there.
fn line_for(machine: &Machine, dir: &Path) -> Option<(PathBuf, String)> {
    if machine.platform == Platform::Windows {
        return None;
    }
    let home = &machine.home;
    let named = match dir.strip_prefix(home) {
        Ok(inside) => format!("$HOME/{}", inside.display()),
        Err(_) => dir.display().to_string(),
    };
    // The name goes between double quotes as it is.
    let plain = |c: char| c.is_alphanumeric() || "/._-+ ".contains(c);
    if !named.trim_start_matches("$HOME").chars().all(plain) {
        return None;
    }
    let shell = Path::new(machine.var("SHELL")?).file_name()?.to_str()?;
    let export = format!("export PATH=\"{named}:$PATH\"");
    let (file, line) = match shell {
        "zsh" => {
            let dir = machine.var("ZDOTDIR").map(PathBuf::from);
            (dir.unwrap_or_else(|| home.clone()).join(".zshrc"), export)
        }
        // A terminal on macOS starts bash as a login shell, which does not read `.bashrc`.
        "bash" if machine.platform == Platform::Macos => (home.join(".bash_profile"), export),
        "bash" => (home.join(".bashrc"), export),
        "fish" => {
            let config = machine.var("XDG_CONFIG_HOME").map(PathBuf::from);
            let config = config.unwrap_or_else(|| home.join(".config"));
            let file = config.join("fish/conf.d/toolup.fish");
            (file, format!("fish_add_path -g \"{named}\""))
        }
        _ => return None,
    };
    Some((file, line))
}

fn has_line(file: &Path, line: &str) -> bool {
    let text = fs::read_to_string(file).unwrap_or_default();
    text.lines().any(|found| found.trim() == line)
}

/// Adds `line` at the end of `file`, under the comment that marks it. `false` when the file has
/// the line already. The file is added to, not written anew: it may be a link into a directory
/// where the user keeps their configuration.
pub fn add(file: &Path, line: &str) -> std::io::Result<bool> {
    if has_line(file, line) {
        return Ok(false);
    }
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    let before = fs::read(file).unwrap_or_default();
    let gap = match before.last() {
        None => "",
        Some(b'\n') => "\n",
        Some(_) => "\n\n",
    };
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)?;
    file.write_all(format!("{gap}{MARK}\n{line}\n").as_bytes())?;
    file.sync_all()?;
    Ok(true)
}

fn settings(machine: &Machine) -> PathBuf {
    machine.data_dir().join("settings.json")
}

const DECLINED: &str = "path_declined";

/// Whether the user said no to the line before.
pub fn declined(machine: &Machine) -> bool {
    let text = fs::read_to_string(settings(machine)).unwrap_or_default();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    json[DECLINED].as_bool() == Some(true)
}

/// Keeps the user's answer to an offer, so that the next plan starts from it.
pub fn remember(machine: &Machine, offer: &PathLine) -> std::io::Result<()> {
    if declined(machine) == !offer.add {
        return Ok(());
    }
    let file = settings(machine);
    let text = fs::read_to_string(&file).unwrap_or_default();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    let mut settings = json.as_object().cloned().unwrap_or_default();
    settings.insert(DECLINED.to_string(), (!offer.add).into());
    let text = serde_json::to_string_pretty(&settings)?;
    store::save(&file, &text)
}
