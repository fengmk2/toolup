//! Official binaries that Toolup installs itself. It downloads the release file from the tool's
//! GitHub repository, compares its SHA-256 with the one the release publishes, unpacks it into
//! Toolup's data directory and links the executables into the bin directory.
//!
//! One version of a tool is kept. `<data>/tools/<tool>/<version>/` holds the files of the
//! release, and `<data>/tools/<tool>/receipt.json` says what was installed and from where. An
//! update unpacks the new version beside the old one, moves the links over and deletes the old
//! directory. An uninstall deletes the links and the tool's directory, the receipt with it.

use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::catalog::{self, Latest, Platform, Tool};
use crate::latest::{self, Web};
use crate::machine::{Arch, Machine};
use crate::scan::Instance;
use crate::{history, store};

/// The most a release file may hold.
const DOWNLOAD_LIMIT: u64 = 1024 * 1024 * 1024;
/// The most the files of an archive may hold together, and how many there may be.
const UNPACK_LIMIT: u64 = 4 * 1024 * 1024 * 1024;
const FILE_LIMIT: usize = 100_000;
/// How often a long download says how far it is.
const PROGRESS: Duration = Duration::from_secs(3);

/// One download of a tool's release file, and where its files go. `{version}` in `tag`, `asset`,
/// `checksum` and the files of `links` stands for the latest version, which the step finds when
/// it runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Download {
    /// `owner/name` of the tool's repository on GitHub.
    pub repo: String,
    /// The release tag of a version.
    pub tag: String,
    /// The release file for this machine.
    pub asset: String,
    /// The release file that lists SHA-256 sums. `None`: the digest GitHub keeps for the asset.
    pub checksum: Option<String>,
    /// The tool's directory in Toolup's data. A version unpacks into its own directory there.
    pub dir: PathBuf,
    pub links: Vec<Link>,
}

/// A command in the bin directory: a link to an executable of the release, a copy on Windows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    pub at: PathBuf,
    /// The executable, inside the directory of its version.
    pub file: String,
}

impl Download {
    /// The address of the release file.
    pub fn url(&self) -> String {
        release_file(&self.repo, &self.tag, &self.asset)
    }
}

fn release_file(repo: &str, tag: &str, name: &str) -> String {
    format!("https://github.com/{repo}/releases/download/{tag}/{name}")
}

/// What Toolup installed of one tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Receipt {
    pub version: String,
    /// The address the release file came from.
    pub url: String,
    pub sha256: String,
    /// The directory with the files of the release.
    pub dir: PathBuf,
    /// The commands in the bin directory.
    pub links: Vec<PathBuf>,
    /// When, in seconds since 1970.
    pub installed: u64,
}

/// The directory of one tool in Toolup's data.
pub fn dir(machine: &Machine, tool: &str) -> PathBuf {
    machine.data_dir().join("tools").join(tool)
}

/// The receipt in a tool's directory. `None` when Toolup did not install the tool, or the
/// receipt does not read.
pub fn receipt(dir: &Path) -> Option<Receipt> {
    let text = fs::read_to_string(dir.join("receipt.json")).ok()?;
    serde_json::from_str(&text).ok()
}

/// Why a recipe gives no download on this machine.
pub(crate) enum Unfit {
    /// The recipe has no release file for this machine's processor.
    NoAsset,
    /// This version of Toolup does not unpack the release file.
    Format,
    /// Something Toolup did not put there has the place of a command.
    InTheWay(PathBuf),
}

enum Format {
    TarGz,
    Zip,
    /// The release file is the executable.
    Bare,
}

fn format(asset: &str) -> Option<Format> {
    const OTHERS: &[&str] = &[
        ".tar", ".xz", ".txz", ".bz2", ".tbz", ".zst", ".7z", ".gz", ".pkg", ".dmg", ".msi",
        ".deb", ".rpm", ".apk",
    ];
    let name = asset.to_ascii_lowercase();
    if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        Some(Format::TarGz)
    } else if name.ends_with(".zip") {
        Some(Format::Zip)
    } else if OTHERS.iter().any(|suffix| name.ends_with(suffix)) {
        None
    } else {
        Some(Format::Bare)
    }
}

/// Whether `asset` is an archive, with the executables at paths inside it. This version of
/// Toolup unpacks `.tar.gz` and `.zip`, and a recipe with another archive waits for a newer one.
pub(crate) fn is_archive(asset: &str) -> bool {
    !matches!(format(asset), Some(Format::Bare))
}

/// The download of `recipe` on `machine`.
pub(crate) fn download(
    tool: &Tool,
    recipe: &catalog::Direct,
    machine: &Machine,
) -> Result<Download, Unfit> {
    let arch = match machine.arch {
        Arch::X64 => "x64",
        Arch::Arm64 => "arm64",
    };
    let arch = recipe.arch.get(arch).ok_or(Unfit::NoAsset)?;
    let fill = |template: &str| template.replace("{arch}", arch);
    let asset = fill(&recipe.asset);
    let bin_dir = machine.bin_dir();
    let command = |bin: &str| match machine.platform {
        Platform::Windows => format!("{bin}.exe"),
        _ => bin.to_string(),
    };
    let links: Vec<Link> = match format(&asset).ok_or(Unfit::Format)? {
        Format::TarGz | Format::Zip => recipe
            .bins
            .iter()
            .map(|(bin, file)| Link {
                at: bin_dir.join(command(bin)),
                file: fill(file),
            })
            .collect(),
        Format::Bare => {
            let bin = command(tool.bins.first().ok_or(Unfit::NoAsset)?);
            vec![Link {
                at: bin_dir.join(&bin),
                file: bin,
            }]
        }
    };
    if links.is_empty() {
        return Err(Unfit::NoAsset);
    }
    let dir = dir(machine, &tool.id);
    if let Some(taken) = links.iter().find(|link| in_the_way(&link.at, &dir)) {
        return Err(Unfit::InTheWay(taken.at.clone()));
    }
    Ok(Download {
        repo: recipe.repo.clone(),
        tag: fill(&recipe.tag),
        checksum: recipe
            .checksum
            .as_deref()
            .map(|checksum| fill(checksum).replace("{asset}", &asset)),
        asset,
        dir,
        links,
    })
}

/// Whether Toolup put the command at `at`: a link into the tool's directory, or a path the
/// tool's receipt lists (on Windows the command is a copy).
fn ours(at: &Path, dir: &Path) -> bool {
    fs::read_link(at).is_ok_and(|target| target.starts_with(dir))
        || receipt(dir).is_some_and(|receipt| receipt.links.iter().any(|link| link == at))
}

fn in_the_way(at: &Path, dir: &Path) -> bool {
    fs::symlink_metadata(at).is_ok() && !ours(at, dir)
}

/// What an uninstall of `instance` deletes: the commands Toolup linked, and the tool's
/// directory. Empty when nothing of the tool is left.
pub(crate) fn removes(machine: &Machine, tool: &str, instance: &Instance) -> Vec<PathBuf> {
    let dir = dir(machine, tool);
    let receipt = receipt(&dir);
    let listed = receipt.into_iter().flat_map(|receipt| receipt.links);
    let mut paths: Vec<PathBuf> = Vec::new();
    for link in listed.chain(instance.path.clone()) {
        let there = fs::symlink_metadata(&link).is_ok();
        if there && ours(&link, &dir) && !paths.contains(&link) {
            paths.push(link);
        }
    }
    if fs::symlink_metadata(&dir).is_ok() {
        paths.push(dir);
    }
    paths
}

/// The directory an update replaces.
pub(crate) fn replaced(machine: &Machine, tool: &str) -> Option<PathBuf> {
    let dir = dir(machine, tool);
    let old = receipt(&dir)?.dir;
    (old.starts_with(&dir) && old.is_dir()).then_some(old)
}

/// Why an install stopped.
pub(crate) enum Stop {
    Cancelled,
    Failed(String),
}

impl From<String> for Stop {
    fn from(message: String) -> Stop {
        Stop::Failed(message)
    }
}

/// Deletes what an install leaves behind: the release file, and the directory it unpacked into
/// when that did not move to its place.
struct Staged(Vec<PathBuf>);

impl Drop for Staged {
    fn drop(&mut self) {
        for path in &self.0 {
            let _ = match fs::symlink_metadata(path) {
                Ok(found) if found.is_dir() => fs::remove_dir_all(path),
                Ok(_) => fs::remove_file(path),
                Err(_) => Ok(()),
            };
        }
    }
}

/// Installs the latest version of `download`, in place of the version that is there. Nothing of
/// the old version changes before the new one is downloaded, verified and unpacked.
pub(crate) fn install(
    download: &Download,
    web: &dyn Web,
    cancel: &AtomicBool,
    line: &mut dyn FnMut(String),
) -> Result<(), Stop> {
    let cancelled = || match cancel.load(Ordering::Relaxed) {
        true => Err(Stop::Cancelled),
        false => Ok(()),
    };
    let Download { repo, dir, .. } = download;
    let latest = Latest::Github {
        repo: repo.clone(),
        tag: download.tag.clone(),
    };
    let version = latest::upstream(&latest, web)?;
    let plain = |c: char| c.is_ascii_alphanumeric() || "._+-".contains(c);
    if version.starts_with('.') || !version.chars().all(plain) {
        return Err(format!(
            "{repo} names its latest version `{version}`, which Toolup does not take as the \
             name of a directory"
        )
        .into());
    }
    let fill = |template: &str| template.replace("{version}", &version);
    let (tag, asset) = (fill(&download.tag), fill(&download.asset));
    let url = release_file(repo, &tag, &asset);
    line(format!("the latest version is {version}"));
    if let Some(taken) = download.links.iter().find(|link| in_the_way(&link.at, dir)) {
        return Err(in_the_way_message(&taken.at).into());
    }
    let old = receipt(dir);
    cancelled()?;

    let (expected, from) = match &download.checksum {
        Some(checksum) => {
            let name = fill(checksum);
            let text = web.text(&release_file(repo, &tag, &name))?;
            let sum = sum_of(&text, &asset)
                .ok_or_else(|| format!("{name} has no SHA-256 of {asset}. {NOTHING}"))?;
            (sum, name)
        }
        None => (
            github_digest(repo, &tag, &asset, web)?,
            "GitHub's record of the release".to_string(),
        ),
    };
    cancelled()?;

    fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let unique = format!("{version}.{}.{}", std::process::id(), store::next());
    let stage = dir.join(format!(".{unique}.tmp"));
    let file = dir.join(format!(".{unique}.download"));
    // The directory moves to its place when all of it is there. The release file goes either way.
    let _staged = Staged(vec![stage.clone(), file.clone()]);
    fs::create_dir_all(&stage).map_err(|error| format!("{}: {error}", stage.display()))?;

    line(format!("downloading {url}"));
    let (size, actual) = fetch(&url, &file, web, cancel, line)?;
    if actual != expected {
        return Err(format!(
            "the SHA-256 of {asset} is {actual}, and {from} says {expected}. {NOTHING}"
        )
        .into());
    }
    line(format!("{size} bytes, SHA-256 {actual}, as {from} says"));

    match format(&asset) {
        Some(Format::TarGz) => unpack(&file, &stage, cancel)?,
        Some(Format::Zip) => unzip(&file, &stage, cancel)?,
        Some(Format::Bare) => {
            let to = stage.join(fill(&download.links[0].file));
            fs::rename(&file, &to).map_err(|error| format!("{}: {error}", to.display()))?;
        }
        None => return Err(format!("Toolup does not unpack {asset}. {NOTHING}").into()),
    }
    for link in &download.links {
        let name = fill(&link.file);
        let found = stage.join(&name);
        if !found.is_file() {
            return Err(format!("{asset} has no file {name}. {NOTHING}").into());
        }
        executable(&found).map_err(|error| format!("{}: {error}", found.display()))?;
    }
    // From here on the old version is replaced, so the task no longer stops halfway.
    cancelled()?;

    let home = dir.join(&version);
    let problem = |path: &Path| {
        let path = path.display().to_string();
        move |error: std::io::Error| format!("{path}: {error}")
    };
    if fs::symlink_metadata(&home).is_ok() {
        fs::remove_dir_all(&home).map_err(problem(&home))?;
    }
    fs::rename(&stage, &home).map_err(problem(&home))?;
    line(format!("unpacked to {}", home.display()));
    for link in &download.links {
        place(&home.join(fill(&link.file)), &link.at).map_err(problem(&link.at))?;
        line(format!("linked {}", link.at.display()));
    }
    let receipt = Receipt {
        version,
        url,
        sha256: actual,
        dir: home.clone(),
        links: download.links.iter().map(|link| link.at.clone()).collect(),
        installed: history::seconds(),
    };
    let text = serde_json::to_string_pretty(&receipt).map_err(|error| error.to_string())?;
    let record = dir.join("receipt.json");
    store::save(&record, &text).map_err(problem(&record))?;

    // What the old version left: its directory, and a command the new version no longer has.
    if let Some(old) = old {
        for link in old
            .links
            .iter()
            .filter(|link| !receipt.links.contains(link))
        {
            if fs::read_link(link).is_ok_and(|target| target.starts_with(dir)) {
                let _ = fs::remove_file(link);
            }
        }
        if old.dir != home && old.dir.starts_with(dir) && old.dir.is_dir() {
            match fs::remove_dir_all(&old.dir) {
                Ok(()) => line(format!("removed {}", old.dir.display())),
                Err(error) => line(format!("{} was not removed: {error}", old.dir.display())),
            }
        }
    }
    Ok(())
}

const NOTHING: &str = "Nothing was installed.";

fn in_the_way_message(path: &Path) -> String {
    format!(
        "{} is in the way: Toolup did not put it there. {NOTHING}",
        path.display()
    )
}

/// Writes what `url` holds to `to`, and returns its size and its SHA-256.
fn fetch(
    url: &str,
    to: &Path,
    web: &dyn Web,
    cancel: &AtomicBool,
    line: &mut dyn FnMut(String),
) -> Result<(u64, String), Stop> {
    let problem = |error: std::io::Error| format!("{}: {error}", to.display());
    let mut reader = web.open(url)?;
    let mut file = fs::File::create(to).map_err(problem)?;
    let mut sum = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    let mut size = 0u64;
    let mut said = Instant::now();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Stop::Cancelled);
        }
        let read = reader
            .read(&mut buffer)
            .map_err(|error| format!("{url}: {error}"))?;
        if read == 0 {
            break;
        }
        size += read as u64;
        if size > DOWNLOAD_LIMIT {
            return Err(format!("{url} holds more than {DOWNLOAD_LIMIT} bytes. {NOTHING}").into());
        }
        sum.update(&buffer[..read]);
        file.write_all(&buffer[..read]).map_err(problem)?;
        if said.elapsed() >= PROGRESS {
            line(format!("{} MB", size / (1024 * 1024)));
            said = Instant::now();
        }
    }
    file.sync_all().map_err(problem)?;
    Ok((size, hex(&sum.finalize())))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The SHA-256 that a file of sums gives for `asset`. A line is `<sum>  <name>`, with `*` before
/// the name of a file read in binary mode. A file for one asset may hold the sum alone.
fn sum_of(text: &str, asset: &str) -> Option<String> {
    let is_sum =
        |word: &&str| word.len() == 64 && word.bytes().all(|byte| byte.is_ascii_hexdigit());
    let lines: Vec<(&str, Option<&str>)> = text
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            Some((words.next().filter(is_sum)?, words.next()))
        })
        .collect();
    let named = |name: &str| name.trim_start_matches('*').trim_start_matches("./") == asset;
    let by_name = lines
        .iter()
        .find(|(_, name)| name.is_some_and(named))
        .map(|(sum, _)| sum);
    let alone = match lines.as_slice() {
        [(sum, None)] => Some(sum),
        _ => None,
    };
    by_name.or(alone).map(|sum| sum.to_ascii_lowercase())
}

/// The SHA-256 GitHub keeps for a release file. This is the one request to GitHub's API, which
/// takes 60 requests an hour from an address without a token. `latest::Https` sends the token in
/// `GH_TOKEN` or `GITHUB_TOKEN`.
fn github_digest(repo: &str, tag: &str, asset: &str, web: &dyn Web) -> Result<String, String> {
    let url = format!("https://api.github.com/repos/{repo}/releases/tags/{tag}");
    let text = web
        .text(&url)
        .map_err(|error| format!("GitHub did not give the SHA-256 of {asset}: {error}"))?;
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    let assets = json["assets"].as_array();
    let found = assets.and_then(|assets| assets.iter().find(|file| file["name"] == asset));
    let found = found.ok_or_else(|| format!("the release {tag} of {repo} has no {asset}"))?;
    let digest = found["digest"]
        .as_str()
        .and_then(|digest| digest.strip_prefix("sha256:"));
    digest
        .filter(|sum| sum.len() == 64 && sum.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .map(str::to_ascii_lowercase)
        .ok_or_else(|| format!("GitHub has no SHA-256 of {asset}. {NOTHING}"))
}

/// Unpacks the files and directories of a `.tar.gz` into `to`. An entry that would land outside
/// `to` stops it, and so does a link: a link may point anywhere.
fn unpack(archive: &Path, to: &Path, cancel: &AtomicBool) -> Result<(), Stop> {
    let name = archive.display();
    let problem = |error: std::io::Error| format!("{name}: {error}");
    let file = fs::File::open(archive).map_err(problem)?;
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
    let (mut files, mut bytes) = (0usize, 0u64);
    for entry in tar.entries().map_err(problem)? {
        if cancel.load(Ordering::Relaxed) {
            return Err(Stop::Cancelled);
        }
        let mut entry = entry.map_err(problem)?;
        let kind = entry.header().entry_type();
        if kind == tar::EntryType::XGlobalHeader {
            continue;
        }
        let path = entry.path().map_err(problem)?.into_owned();
        if !(kind.is_file() || kind.is_dir()) {
            return Err(format!(
                "the release file has {}, which is neither a file nor a directory. {NOTHING}",
                path.display()
            )
            .into());
        }
        let mut target = to.to_path_buf();
        for part in path.components() {
            match part {
                Component::Normal(part) => target.push(part),
                Component::CurDir => {}
                _ => {
                    return Err(format!(
                        "the release file has {}, which is outside its own directory. {NOTHING}",
                        path.display()
                    )
                    .into());
                }
            }
        }
        if target == to {
            continue;
        }
        files += 1;
        bytes += entry.size();
        if files > FILE_LIMIT || bytes > UNPACK_LIMIT {
            return Err(too_much().into());
        }
        let wrote = |error: std::io::Error| format!("{}: {error}", target.display());
        if kind.is_dir() {
            fs::create_dir_all(&target).map_err(wrote)?;
        } else {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(wrote)?;
            }
            entry.unpack(&target).map_err(wrote)?;
        }
    }
    Ok(())
}

/// Unpacks the files and directories of a `.zip` into `to`, under the rules of [`unpack`]. Zip
/// names part with `/`, and some tools on Windows write `\`.
fn unzip(archive: &Path, to: &Path, cancel: &AtomicBool) -> Result<(), Stop> {
    let name = archive.display();
    let problem = |error: std::io::Error| format!("{name}: {error}");
    let file = fs::File::open(archive).map_err(problem)?;
    let mut zip = zip::ZipArchive::new(file).map_err(|error| format!("{name}: {error}"))?;
    if zip.len() > FILE_LIMIT {
        return Err(too_much().into());
    }
    let mut bytes = 0u64;
    for index in 0..zip.len() {
        if cancel.load(Ordering::Relaxed) {
            return Err(Stop::Cancelled);
        }
        let mut entry = zip
            .by_index(index)
            .map_err(|error| format!("{name}: {error}"))?;
        let path = entry
            .name()
            .map_err(|error| format!("{name}: {error}"))?
            .into_owned();
        if entry.is_symlink() {
            return Err(format!(
                "the release file has {path}, which is neither a file nor a directory. {NOTHING}"
            )
            .into());
        }
        let target = zip_target(to, &path).ok_or_else(|| {
            format!("the release file has {path}, which is outside its own directory. {NOTHING}")
        })?;
        if target == to {
            continue;
        }
        let wrote = |error: std::io::Error| format!("{}: {error}", target.display());
        if entry.is_dir() {
            fs::create_dir_all(&target).map_err(wrote)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(wrote)?;
        }
        let mut out = fs::File::create(&target).map_err(wrote)?;
        // The size a zip states may be a lie: what counts is what it unpacks to.
        let room = UNPACK_LIMIT - bytes + 1;
        bytes += std::io::copy(&mut (&mut entry).take(room), &mut out).map_err(wrote)?;
        if bytes > UNPACK_LIMIT {
            return Err(too_much().into());
        }
    }
    Ok(())
}

fn too_much() -> String {
    format!(
        "the release file holds more than {FILE_LIMIT} files or {UNPACK_LIMIT} bytes. {NOTHING}"
    )
}

/// Where the zip entry `name` lands in `to`. `None` for a name that leads out of it: a part
/// `..`, a name from the root, or a drive.
fn zip_target(to: &Path, name: &str) -> Option<PathBuf> {
    if name.starts_with(['/', '\\']) {
        return None;
    }
    let mut target = to.to_path_buf();
    for part in name.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => return None,
            part if part.contains(':') => return None,
            part => target.push(part),
        }
    }
    Some(target)
}

/// Lets everyone read and run `path`.
#[cfg(unix)]
fn executable(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn executable(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

/// Puts the command `at` in one step: a link to `file`, in place of what was there.
#[cfg(unix)]
fn place(file: &Path, at: &Path) -> std::io::Result<()> {
    let beside = beside(at)?;
    std::os::unix::fs::symlink(file, &beside)?;
    fs::rename(&beside, at).inspect_err(|_| {
        let _ = fs::remove_file(&beside);
    })
}

/// Puts the command `at` in one step: a copy of `file`, in place of what was there. Windows
/// lets a user make links only in developer mode.
#[cfg(not(unix))]
fn place(file: &Path, at: &Path) -> std::io::Result<()> {
    let beside = beside(at)?;
    fs::copy(file, &beside)?;
    fs::rename(&beside, at).inspect_err(|_| {
        let _ = fs::remove_file(&beside);
    })
}

/// A name beside `at` that nothing else writes to, in a directory that is there.
fn beside(at: &Path) -> std::io::Result<PathBuf> {
    let name = at.file_name().unwrap_or_default().to_string_lossy();
    let name = format!(".{name}.{}.{}.tmp", std::process::id(), store::next());
    if let Some(parent) = at.parent() {
        fs::create_dir_all(parent)?;
    }
    Ok(at.with_file_name(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUM: &str = "4cf9f2741e6c465ffdb7c26f38056a59e2a2544b51f7cc128ef28337eeae4d8e";

    #[test]
    fn reads_the_sum_of_one_asset_from_a_file_of_sums() {
        let other = "0".repeat(64);
        let list = format!("{other}  jq-linux-amd64\n{SUM} *jq-linux-arm64\n");
        assert_eq!(sum_of(&list, "jq-linux-arm64").as_deref(), Some(SUM));
        assert_eq!(sum_of(&list, "jq-macos-arm64"), None);
        let dotted = format!("{}  ./rg.tar.gz\n", SUM.to_ascii_uppercase());
        assert_eq!(sum_of(&dotted, "rg.tar.gz").as_deref(), Some(SUM));
        // A file for one asset may hold the sum alone.
        assert_eq!(
            sum_of(&format!("{SUM}\n"), "rg.tar.gz").as_deref(),
            Some(SUM)
        );
        // Two sums without names say nothing about one asset.
        assert_eq!(sum_of(&format!("{SUM}\n{other}\n"), "rg.tar.gz"), None);
        assert_eq!(sum_of("not found", "rg.tar.gz"), None);
    }

    #[test]
    fn tells_the_release_files_it_unpacks() {
        let unpacks = |asset: &str| format(asset).is_some();
        assert!(unpacks("ripgrep-15.0.0-x86_64-unknown-linux-musl.tar.gz"));
        assert!(unpacks("gh_2.80.0_linux_arm64.tgz") && is_archive("gh_2.80.0_linux_arm64.tgz"));
        assert!(unpacks("jq-linux-arm64") && !is_archive("jq-linux-arm64"));
        assert!(unpacks("jq-windows-amd64.exe") && !is_archive("jq-windows-amd64.exe"));
        assert!(unpacks("ripgrep-15.1.0-x86_64-pc-windows-msvc.zip"));
        assert!(is_archive("fd-v10.4.0-x86_64-pc-windows-msvc.ZIP"));
        for other in ["bat.tar.xz", "tool.pkg", "tool.gz", "tool.7z"] {
            assert!(!unpacks(other) && is_archive(other), "{other}");
        }
    }
}
