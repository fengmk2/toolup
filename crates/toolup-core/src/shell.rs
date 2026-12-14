//! The one change Toolup makes outside its own directories: a line in the configuration of the
//! user's shell that puts the bin directory of the binaries it installs on PATH, or on Windows
//! the directory in the PATH of the user's account ([`account_path`]). A plan shows the file and
//! the line before a task adds them. The task adds them once, under a comment that says what
//! added them, and a user who said no is not asked to say it again. The settings page shows where
//! the directory stands with PATH, adds the line, and takes it out again.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::catalog::Platform;
use crate::machine::Machine;
use crate::settings::Settings;
use crate::{account_path, sources, store};

/// The comment above the line.
pub const MARK: &str = "# Added by Toolup: the commands of the tools it installed";

/// A line that puts a directory on PATH, and the file it goes to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathLine {
    /// The directory that PATH does not have.
    pub dir: PathBuf,
    /// The configuration file of the user's shell, and the line for it. `None` on Windows, where
    /// the directory goes into the PATH of the user's account.
    pub file: Option<PathBuf>,
    pub line: Option<String>,
    /// The plan adds the line. `false` when the user said no, for this plan or an earlier one.
    pub add: bool,
}

/// Whether PATH has `dir`.
pub fn on_path(machine: &Machine, dir: &Path) -> bool {
    let dir = sources::real(dir);
    machine.path.iter().any(|entry| sources::real(entry) == dir)
}

/// The line that puts the bin directory of Toolup's own installs on PATH. `None` when PATH has
/// the directory, when the shell's configuration or the PATH of the account has it already (a new
/// terminal has the directory then), and for a shell Toolup does not know.
pub fn offer(machine: &Machine) -> Option<PathLine> {
    let dir = machine.bin_dir();
    if on_path(machine, &dir) || configured(machine) {
        return None;
    }
    let (file, line) = match machine.platform {
        // A PATH of the account that does not read is no place to offer.
        Platform::Windows => {
            account_path::value().ok()?;
            (None, None)
        }
        _ => {
            let (file, line) = line_for(machine, &dir)?;
            (Some(file), Some(line))
        }
    };
    Some(PathLine {
        dir,
        file,
        line,
        add: !declined(machine),
    })
}

/// Whether the configuration of the user's shell has the line, or on Windows the PATH of the
/// account has the directory: a new terminal has the bin directory on PATH, also when this
/// program was started without it.
pub fn configured(machine: &Machine) -> bool {
    let dir = machine.bin_dir();
    if machine.platform == Platform::Windows {
        let value = account_path::value();
        return value.is_ok_and(|value| account_path::has(&value, &dir, machine));
    }
    let line = line_for(machine, &dir);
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

/// Takes the line out of `file`, with the comment above it and the empty line Toolup put before
/// the comment. `false` when the file does not have the line under that comment: a line the user
/// wrote is the user's. The rest of the file stays as it is, a link to the file stays a link, and
/// a file with nothing left in it goes.
pub fn remove(file: &Path, line: &str) -> std::io::Result<bool> {
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let ours = |at: &usize| lines[*at].trim() == line && lines[*at - 1].trim() == MARK;
    let Some(at) = (1..lines.len()).find(ours) else {
        return Ok(false);
    };
    let from = match at >= 2 && lines[at - 2].trim().is_empty() {
        true => at - 2,
        false => at - 1,
    };
    let rest: String = lines[..from]
        .iter()
        .chain(&lines[at + 1..])
        .copied()
        .collect();
    let linked = fs::symlink_metadata(file).is_ok_and(|metadata| metadata.is_symlink());
    if rest.is_empty() && !linked {
        fs::remove_file(file)?;
        return Ok(true);
    }
    // The new text takes the place of the file the name leads to, in one step.
    let real = fs::canonicalize(file)?;
    let name = real.file_name().unwrap_or_default().to_string_lossy();
    let draft = real.with_file_name(format!(
        ".{name}.{}.{}.tmp",
        std::process::id(),
        store::next()
    ));
    let written = fs::write(&draft, rest)
        .and_then(|()| fs::set_permissions(&draft, fs::metadata(&real)?.permissions()))
        .and_then(|()| fs::rename(&draft, &real));
    written.inspect_err(|_| {
        let _ = fs::remove_file(&draft);
    })?;
    Ok(true)
}

/// Where the bin directory stands with PATH, for the settings page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct State {
    pub dir: PathBuf,
    /// The PATH this program started with has the directory.
    pub on_path: bool,
    /// The configuration file of the user's shell and the line for it. `None` for a shell Toolup
    /// does not know, and on Windows.
    pub file: Option<PathBuf>,
    pub line: Option<String>,
    /// On Windows: the directory goes into the PATH of the user's account, which reads.
    pub account: bool,
    /// The file has the line, or the PATH of the account has the directory: a new terminal has
    /// the directory on PATH.
    pub added: bool,
    /// The line stands under Toolup's comment, or Toolup put the directory in the PATH of the
    /// account, so Toolup can take it out again.
    pub ours: bool,
}

pub fn state(machine: &Machine) -> State {
    let dir = machine.bin_dir();
    if machine.platform == Platform::Windows {
        let value = account_path::value();
        let entry = dir.display().to_string();
        let ours = value.as_ref().is_ok_and(|value| {
            Settings::load(machine).path_account && value.split(';').any(|found| found == entry)
        });
        return State {
            on_path: on_path(machine, &dir),
            account: value.is_ok(),
            added: value.is_ok_and(|value| account_path::has(&value, &dir, machine)),
            ours,
            file: None,
            line: None,
            dir,
        };
    }
    let known = line_for(machine, &dir);
    let text = known
        .as_ref()
        .and_then(|(file, _)| fs::read_to_string(file).ok())
        .unwrap_or_default();
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let line = known.as_ref().map(|(_, line)| line.as_str());
    let at = lines.iter().position(|found| Some(*found) == line);
    State {
        on_path: on_path(machine, &dir),
        dir,
        account: false,
        added: at.is_some(),
        ours: lines
            .windows(2)
            .any(|pair| pair[0] == MARK && Some(pair[1]) == line),
        file: known.as_ref().map(|(file, _)| file.clone()),
        line: known.map(|(_, line)| line),
    }
}

/// Adds the line or takes it out, as the user asked on the settings page, and keeps that as the
/// answer the next plan starts from. `false` when there was nothing to change.
pub fn set(machine: &Machine, add_it: bool) -> Result<bool, String> {
    let dir = machine.bin_dir();
    let mut settings = Settings::load(machine);
    let changed = if machine.platform == Platform::Windows {
        let changed = match add_it {
            true => account_path::add(&dir, machine)?,
            // Only an entry Toolup put there goes.
            false if settings.path_account => account_path::remove(&dir)?,
            false => false,
        };
        if changed {
            settings.path_account = add_it;
        }
        changed
    } else {
        let (file, line) = line_for(machine, &dir)
            .ok_or("Toolup does not know the configuration file of this shell")?;
        let changed = match add_it {
            true => add(&file, &line),
            false => remove(&file, &line),
        };
        changed.map_err(|error| format!("{} was not changed: {error}", file.display()))?
    };
    if settings.path_declined == add_it || changed {
        settings.path_declined = !add_it;
        let kept = settings.save(machine);
        kept.map_err(|error| format!("the answer was not kept: {error}"))?;
    }
    Ok(changed)
}

/// Puts the bin directory in the PATH of the user's account, for a task, and keeps that Toolup
/// put it there. `false` when the PATH of the account has it already.
pub fn add_to_account(machine: &Machine) -> Result<bool, String> {
    let added = account_path::add(&machine.bin_dir(), machine)?;
    if added {
        let mut settings = Settings::load(machine);
        settings.path_account = true;
        let kept = settings.save(machine);
        kept.map_err(|error| format!("the change was not kept: {error}"))?;
    }
    Ok(added)
}

/// Whether the user said no to the line before.
pub fn declined(machine: &Machine) -> bool {
    Settings::load(machine).path_declined
}

/// Keeps the user's answer to an offer, so that the next plan starts from it.
pub fn remember(machine: &Machine, offer: &PathLine) -> std::io::Result<()> {
    let mut settings = Settings::load(machine);
    if settings.path_declined == !offer.add {
        return Ok(());
    }
    settings.path_declined = !offer.add;
    settings.save(machine)
}
