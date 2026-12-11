//! Makes the npm package of this source tree's catalog.
//!
//! ```text
//! cargo run -p toolup-core --example publish_catalog -- <out dir> [<published dir>]
//! ```
//!
//! `<published dir>` holds the package npm has now, unpacked: `npm pack toolup-catalog` and
//! `tar -xzf` of the file it wrote give the directory `package`. Without it the catalog is a
//! first publication. The first version on npm holds the name and has no `tools`: every tool
//! file is new to it. The tool files of this source tree go to `<out dir>` as a package for
//! `npm publish <out dir>`, with the minute of this run in UTC as the version, when all of
//! this holds:
//!
//! - every tool file passes the catalog's checks and is committed,
//! - a tool file differs from the published ones,
//! - the version is higher than the published one,
//! - an app reads every tool file of the package.
//!
//! With the tool files as npm has them, nothing is written: there is nothing to publish. The
//! package's `CHANGELOG.md` lists the commits that changed a tool file, as git has them, so the
//! source tree needs its history.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::{Command, ExitCode};

use toolup_core::catalog::{FILES, PACKAGE};
use toolup_core::{Catalog, delivery, stamp};

const USAGE: &str = "usage: publish_catalog <out dir> [<published dir>]";
const TOOLS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../catalog/tools");
const LICENSE: &str = include_str!("../../../LICENSE");

fn main() -> ExitCode {
    match publish() {
        Ok(done) => {
            println!("{done}");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("no package: {why}");
            ExitCode::FAILURE
        }
    }
}

/// The package npm has now.
struct Published {
    version: String,
    number: u64,
    /// Its tool files, by file name.
    tools: BTreeMap<String, String>,
}

fn publish() -> Result<String, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (out, published) = match args.as_slice() {
        [out] => (Path::new(out), None),
        [out, published] => (Path::new(out), Some(Path::new(published))),
        _ => return Err(USAGE.to_string()),
    };

    let (_, problems) = Catalog::parse(FILES.iter().copied());
    if !problems.is_empty() {
        let list: Vec<String> = problems.iter().map(|problem| problem.to_string()).collect();
        return Err(format!("the catalog has problems:\n{}", list.join("\n")));
    }
    let uncommitted = git(&["status", "--porcelain", "--", "."])?;
    if !uncommitted.is_empty() {
        return Err(format!(
            "tool files with changes that are not committed:\n{uncommitted}"
        ));
    }

    let published = published.map(read).transpose()?;
    let changes = published
        .as_ref()
        .map(|published| changes(&published.tools));
    if let (Some(published), Some([])) = (&published, changes.as_deref()) {
        return Ok(format!(
            "Nothing to publish: the tool files are the ones of {PACKAGE} {}.",
            published.version
        ));
    }
    let number = stamp::number(delivery::now());
    let version = stamp::version(number);
    if let Some(published) = published
        .as_ref()
        .filter(|published| number <= published.number)
    {
        return Err(format!(
            "version {version} is not higher than {}, which npm has: run this again in a minute",
            published.version
        ));
    }

    let files = delivery::pack(PACKAGE, number, FILES, &changelog()?, LICENSE);
    let read_back = delivery::inspect(&delivery::tarball(&files)?, number);
    let info = read_back.map_err(|error| format!("an app refuses the package: {error}"))?;
    if !info.unread.is_empty() {
        return Err(format!("an app cannot read {}", info.unread.join(", ")));
    }

    // A file left from another run would go into the package.
    let empty = std::fs::read_dir(out).map_or(true, |mut entries| entries.next().is_none());
    if !empty {
        return Err(format!("{} is not empty", out.display()));
    }
    for (path, contents) in &files {
        let path = out.join(path);
        let written = path.parent().map_or(Ok(()), std::fs::create_dir_all);
        let written = written.and_then(|()| std::fs::write(&path, contents));
        written.map_err(|error| format!("{}: {error}", path.display()))?;
    }
    let mut lines = vec![format!(
        "{PACKAGE} {version}: {} tool files, in {}",
        FILES.len(),
        out.display()
    )];
    match (&published, changes) {
        (Some(published), Some(changes)) => {
            lines.push(format!("Since {}:", published.version));
            lines.extend(changes);
        }
        _ => lines.push("The first publication.".to_string()),
    }
    Ok(lines.join("\n"))
}

/// Reads the package in `dir`: its version and its tool files.
fn read(dir: &Path) -> Result<Published, String> {
    let text = |path: &Path| {
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
    };
    let manifest = dir.join("package.json");
    let json: serde_json::Value = serde_json::from_str(&text(&manifest)?)
        .map_err(|error| format!("{}: {error}", manifest.display()))?;
    let version = json["version"].as_str().unwrap_or_default().to_string();
    let Some(number) = stamp::parse(&version) else {
        return Err(format!(
            "{}: `{version}` is no version of a catalog",
            manifest.display()
        ));
    };
    let mut tools = BTreeMap::new();
    let dir = dir.join("tools");
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries.filter_map(Result::ok).collect(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(format!("{}: {error}", dir.display())),
    };
    for entry in entries {
        if let Some(name) = entry
            .file_name()
            .to_str()
            .filter(|name| name.ends_with(".toml"))
        {
            tools.insert(name.to_string(), text(&entry.path())?);
        }
    }
    Ok(Published {
        version,
        number,
        tools,
    })
}

/// How the tool files of this source tree differ from the published ones: a line per file.
fn changes(published: &BTreeMap<String, String>) -> Vec<String> {
    let own: BTreeMap<&str, &str> = FILES.iter().copied().collect();
    let mut lines = Vec::new();
    for (name, text) in &own {
        match published.get(*name) {
            None => lines.push(format!("- added {name}")),
            Some(before) if before != text => lines.push(format!("- changed {name}")),
            Some(_) => {}
        }
    }
    let gone = published
        .keys()
        .filter(|name| !own.contains_key(name.as_str()));
    lines.extend(gone.map(|name| format!("- removed {name}")));
    lines
}

/// The package's `CHANGELOG.md`: the commits that changed a tool file, newest first.
fn changelog() -> Result<String, String> {
    let commits = git(&[
        "log",
        "--date=format-local:%Y-%m-%d",
        "--format=- %cd %s",
        "--",
        ".",
    ])?;
    if commits.is_empty() {
        return Err(
            "git has no commit that changed a tool file: the package's CHANGELOG.md \
                    lists them, so this needs a clone with its history"
                .to_string(),
        );
    }
    Ok(format!(
        "# Changes\n\nThe commits that changed a tool file, newest first, each with its day in \
         UTC.\n\n{commits}\n"
    ))
}

/// What a git command prints, run in the directory of the tool files.
fn git(args: &[&str]) -> Result<String, String> {
    let ran = Command::new("git")
        .arg("-C")
        .arg(TOOLS)
        .args(args)
        .env("TZ", "UTC")
        .output();
    let output = ran.map_err(|error| format!("git: {error}"))?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        return Err(format!("git {}: {}", args.join(" "), said.trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .trim_end()
        .to_string())
}
