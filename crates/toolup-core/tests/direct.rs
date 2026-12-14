//! Official binaries that Toolup installs itself, on a Linux machine built in a temporary
//! directory. The release files are made here and a table answers for the network: nothing
//! reaches GitHub, and the "binaries" are shell scripts.
#![cfg(unix)]

mod common;

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use common::{formula, script};
use sha2::{Digest, Sha256};
use toolup_core::direct::{self, Download, Link};
use toolup_core::latest::{self, Web};
use toolup_core::machine::Arch;
use toolup_core::scan::Standing;
use toolup_core::shell::{self, PathLine};
use toolup_core::tasks::{Action, Outcome, Plan, Refusal, Request, Status, Step, plan, run};
use toolup_core::{Catalog, Machine, Platform, Report, SourceKind, scan};

const RG: &str = "https://github.com/BurntSushi/ripgrep/releases";
const RG_DIR: &str = "ripgrep-15.1.0-aarch64-unknown-linux-musl";

/// The network, from tables: where an address lands, the text at an address, and the bytes of a
/// release file. A file may flip `cancel` once its first bytes were read.
#[derive(Default)]
struct Releases {
    landings: BTreeMap<String, String>,
    texts: BTreeMap<String, String>,
    files: BTreeMap<String, Vec<u8>>,
    cancel: Option<Arc<AtomicBool>>,
}

impl Releases {
    /// The repository with these releases has the one tagged `tag` as its latest.
    fn latest(mut self, releases: &str, tag: &str) -> Releases {
        let landed = format!("{releases}/tag/{tag}");
        self.landings.insert(format!("{releases}/latest"), landed);
        self
    }

    fn text(mut self, url: String, text: String) -> Releases {
        self.texts.insert(url, text);
        self
    }

    fn file(mut self, url: String, bytes: Vec<u8>) -> Releases {
        self.files.insert(url, bytes);
        self
    }
}

struct Flips(std::io::Cursor<Vec<u8>>, Option<Arc<AtomicBool>>);

impl Read for Flips {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        // One byte at a time, so that a cancelled download has more to come.
        let read = self.0.read(&mut buffer[..1])?;
        if let Some(cancel) = &self.1 {
            cancel.store(true, Ordering::Relaxed);
        }
        Ok(read)
    }
}

impl Web for Releases {
    fn landing(&self, url: &str) -> Result<String, String> {
        let landed = self.landings.get(url).cloned();
        landed.ok_or_else(|| format!("no page at {url}"))
    }

    fn text(&self, url: &str) -> Result<String, String> {
        let text = self.texts.get(url).cloned();
        text.ok_or_else(|| format!("no page at {url}"))
    }

    fn open(&self, url: &str) -> Result<Box<dyn Read + Send>, String> {
        let bytes = self.files.get(url).cloned();
        let bytes = bytes.ok_or_else(|| format!("no file at {url}"))?;
        Ok(Box::new(Flips(
            std::io::Cursor::new(bytes),
            self.cancel.clone(),
        )))
    }
}

/// A `.tar.gz` with these files, each an executable shell script.
fn tar_gz(files: &[(&str, &str)]) -> Vec<u8> {
    let mut tar = tar::Builder::new(Vec::new());
    for (path, body) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(body.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        tar.append_data(&mut header, path, body.as_bytes()).unwrap();
    }
    gz(&tar.into_inner().unwrap())
}

fn gz(bytes: &[u8]) -> Vec<u8> {
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(bytes).unwrap();
    gz.finish().unwrap()
}

fn sha256(bytes: &[u8]) -> String {
    let sum = Sha256::digest(bytes);
    sum.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A release of ripgrep for Linux on arm64, with the file of its SHA-256 beside it.
fn ripgrep(version: &str) -> Releases {
    let dir = format!("ripgrep-{version}-aarch64-unknown-linux-musl");
    let rg = format!("#!/bin/sh\necho 'ripgrep {version} (rev abc)'\n");
    let archive = tar_gz(&[
        (&format!("{dir}/rg"), &rg),
        (&format!("{dir}/doc/rg.1"), "the manual"),
    ]);
    let asset = format!("{RG}/download/{version}/{dir}.tar.gz");
    Releases::default()
        .latest(RG, version)
        .text(
            format!("{asset}.sha256"),
            format!("{}  {dir}.tar.gz\n", sha256(&archive)),
        )
        .file(asset, archive)
}

struct Fixture {
    _root: tempfile::TempDir,
    base: PathBuf,
    home: PathBuf,
    machine: Machine,
}

impl Fixture {
    fn scan(&self) -> Report {
        scan(Catalog::builtin(), &self.machine)
    }

    fn data(&self) -> PathBuf {
        self.home.join(".local/share/toolup/tools")
    }

    fn plan(&self, action: Action, tool: &str) -> Result<Plan, Refusal> {
        self.plan_in(Catalog::builtin(), action, tool)
    }

    fn plan_in(&self, catalog: &Catalog, action: Action, tool: &str) -> Result<Plan, Refusal> {
        let report = scan(catalog, &self.machine);
        let found = report.tools.iter().find(|found| found.id == tool);
        let direct = |found: &toolup_core::scan::ToolReport| {
            let mut instances = found.instances.iter();
            instances.position(|instance| instance.source == SourceKind::Direct)
        };
        let request = Request {
            action,
            tool: tool.to_string(),
            instance: match action {
                Action::Install => None,
                _ => found.and_then(direct),
            },
            path: None,
            recipe: None,
        };
        plan(catalog, &self.machine, &report, &request)
    }

    fn run(&self, plan: &Plan, web: &Releases) -> (Outcome, Vec<String>) {
        self.run_in(Catalog::builtin(), plan, web)
    }

    fn run_in(&self, catalog: &Catalog, plan: &Plan, web: &Releases) -> (Outcome, Vec<String>) {
        let cancel = web.cancel.clone().unwrap_or_default();
        let mut lines = Vec::new();
        let said = &mut |line| lines.push(line);
        let outcome = run(plan, catalog, &self.machine, web, &cancel, said);
        (outcome, lines)
    }

    /// Plans `action` on `tool` and runs it. The task has to succeed.
    fn done(&self, action: Action, tool: &str, web: &Releases) -> Vec<String> {
        let plan = self.plan(action, tool).unwrap();
        let (outcome, lines) = self.run(&plan, web);
        assert_eq!(outcome.status, Status::Succeeded, "{outcome:?}\n{lines:#?}");
        lines
    }
}

/// A Linux machine on arm64 with nothing from the catalog.
fn linux() -> Fixture {
    let root = tempfile::tempdir().unwrap();
    // The scan compares real paths, and the temporary directory may sit behind a link.
    let base = root.path().canonicalize().unwrap();
    let home = base.join("home");
    std::fs::create_dir_all(base.join("brew/bin")).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    let env = [("HOME", &home), ("HOMEBREW_PREFIX", &base.join("brew"))];
    let machine = Machine {
        platform: Platform::Linux,
        arch: Arch::Arm64,
        home: home.clone(),
        path: vec![home.join(".local/bin"), base.join("brew/bin")],
        pathext: Vec::new(),
        env: env
            .iter()
            .map(|(name, value)| (name.to_string(), value.display().to_string()))
            .collect(),
    };
    Fixture {
        _root: root,
        base,
        home,
        machine,
    }
}

/// What is in `dir`, by name.
fn names(dir: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut names: Vec<String> = entries
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn failed(outcome: Outcome) -> String {
    assert_eq!(outcome.status, Status::Failed, "{outcome:?}");
    outcome.message.unwrap()
}

#[test]
fn installs_the_latest_release_and_links_its_command() {
    let fixture = linux();
    let (home, data) = (&fixture.home, fixture.data());
    let planned = fixture.plan(Action::Install, "ripgrep").unwrap();
    let download = Download {
        repo: "BurntSushi/ripgrep".to_string(),
        tag: "{version}".to_string(),
        asset: "ripgrep-{version}-aarch64-unknown-linux-musl.tar.gz".to_string(),
        checksum: Some("ripgrep-{version}-aarch64-unknown-linux-musl.tar.gz.sha256".to_string()),
        dir: data.join("ripgrep"),
        links: vec![Link {
            at: home.join(".local/bin/rg"),
            file: "ripgrep-{version}-aarch64-unknown-linux-musl/rg".to_string(),
        }],
    };
    assert_eq!(planned.source, SourceKind::Direct);
    assert_eq!(planned.steps, [Step::Direct(download)]);
    assert_eq!(
        planned.steps[0].line(),
        format!("{RG}/download/{{version}}/ripgrep-{{version}}-aarch64-unknown-linux-musl.tar.gz")
    );

    let web = ripgrep("15.1.0");
    let (outcome, lines) = fixture.run(&planned, &web);
    assert_eq!(outcome.status, Status::Succeeded, "{outcome:?}\n{lines:#?}");
    let archive = &web.files[&format!("{RG}/download/15.1.0/{RG_DIR}.tar.gz")];
    let (sum, size) = (sha256(archive), archive.len());
    let unpacked = data.join("ripgrep/15.1.0");
    assert_eq!(
        lines,
        [
            "the latest version is 15.1.0".to_string(),
            format!("downloading {RG}/download/15.1.0/{RG_DIR}.tar.gz"),
            format!("{size} bytes, SHA-256 {sum}, as {RG_DIR}.tar.gz.sha256 says"),
            format!("unpacked to {}", unpacked.display()),
            format!("linked {}", home.join(".local/bin/rg").display()),
        ]
    );

    // The files of the release, the link and the receipt. Nothing else is left.
    assert_eq!(names(&data.join("ripgrep")), ["15.1.0", "receipt.json"]);
    assert_eq!(names(&unpacked.join(RG_DIR)), ["doc", "rg"]);
    assert_eq!(
        std::fs::read_link(home.join(".local/bin/rg")).unwrap(),
        unpacked.join(RG_DIR).join("rg")
    );
    let receipt = direct::receipt(&data.join("ripgrep")).unwrap();
    assert_eq!(
        (receipt.version.as_str(), &receipt.sha256, &receipt.dir),
        ("15.1.0", &sum, &unpacked)
    );
    assert_eq!(receipt.url, format!("{RG}/download/15.1.0/{RG_DIR}.tar.gz"));
    assert_eq!(receipt.links, [home.join(".local/bin/rg")]);

    // The scan knows it as the catalog's own installation, with the version of the release.
    let report = fixture.scan();
    let found = report
        .tools
        .iter()
        .find(|tool| tool.id == "ripgrep")
        .unwrap();
    assert_eq!(found.instances.len(), 1);
    let rg = &found.instances[0];
    assert_eq!(
        (rg.source, rg.standing, rg.version.as_deref(), rg.active),
        (
            SourceKind::Direct,
            Standing::Recommended,
            Some("15.1.0"),
            true
        )
    );
    assert_eq!(
        fixture.plan(Action::Install, "ripgrep"),
        Err(Refusal::AlreadyInstalled)
    );
}

#[test]
fn a_release_file_with_another_sum_is_not_installed() {
    let fixture = linux();
    let mut web = ripgrep("15.1.0");
    let asset = format!("{RG}/download/15.1.0/{RG_DIR}.tar.gz");
    let published = sha256(&web.files[&asset]);
    let tampered = tar_gz(&[(&format!("{RG_DIR}/rg"), "#!/bin/sh\necho other\n")]);
    let actual = sha256(&tampered);
    web.files.insert(asset, tampered);

    let planned = fixture.plan(Action::Install, "ripgrep").unwrap();
    let (outcome, _) = fixture.run(&planned, &web);
    assert_eq!(
        failed(outcome),
        format!(
            "the SHA-256 of {RG_DIR}.tar.gz is {actual}, and {RG_DIR}.tar.gz.sha256 says \
             {published}. Nothing was installed."
        )
    );
    assert!(!fixture.home.join(".local/bin/rg").exists());
    assert_eq!(names(&fixture.data().join("ripgrep")), [] as [&str; 0]);

    // A file of sums that does not name the release file settles nothing.
    let web = ripgrep("15.1.0").text(
        format!("{RG}/download/15.1.0/{RG_DIR}.tar.gz.sha256"),
        format!("{published}  another-file.tar.gz\n"),
    );
    let (outcome, _) = fixture.run(&planned, &web);
    assert_eq!(
        failed(outcome),
        format!("{RG_DIR}.tar.gz.sha256 has no SHA-256 of {RG_DIR}.tar.gz. Nothing was installed.")
    );
    assert_eq!(names(&fixture.data().join("ripgrep")), [] as [&str; 0]);
}

#[test]
fn an_update_replaces_the_version_and_an_uninstall_leaves_nothing() {
    let fixture = linux();
    let (home, data) = (&fixture.home, fixture.data());
    fixture.done(Action::Install, "ripgrep", &ripgrep("15.0.0"));

    // The update check reads the latest version where the recipe downloads from.
    let web = ripgrep("15.1.0");
    let checked = latest::check(fixture.scan(), Catalog::builtin(), &fixture.machine, &web);
    assert_eq!(checked.problems, [] as [&str; 0]);
    let rg = &checked.tools[0].instances[0];
    assert_eq!(
        (rg.version.as_deref(), rg.latest.as_deref(), rg.outdated),
        (Some("15.0.0"), Some("15.1.0"), true)
    );

    let planned = fixture.plan(Action::Update, "ripgrep").unwrap();
    assert!(matches!(planned.steps.as_slice(), [Step::Direct(_)]));
    assert_eq!(planned.also_deletes, [data.join("ripgrep/15.0.0")]);
    let (outcome, lines) = fixture.run(&planned, &web);
    assert_eq!(outcome.status, Status::Succeeded, "{outcome:?}\n{lines:#?}");
    assert_eq!(
        lines.last().unwrap(),
        &format!("removed {}", data.join("ripgrep/15.0.0").display())
    );
    assert_eq!(names(&data.join("ripgrep")), ["15.1.0", "receipt.json"]);
    assert_eq!(
        std::fs::read_link(home.join(".local/bin/rg")).unwrap(),
        data.join("ripgrep/15.1.0").join(RG_DIR).join("rg")
    );
    let rg = &fixture.scan().tools[0].instances[0];
    assert_eq!(rg.version.as_deref(), Some("15.1.0"));

    // The uninstall deletes the link and the tool's directory, the receipt with it.
    let planned = fixture.plan(Action::Uninstall, "ripgrep").unwrap();
    let removes = |path: PathBuf| Step::Remove { path };
    assert_eq!(
        planned.steps,
        [
            removes(home.join(".local/bin/rg")),
            removes(data.join("ripgrep"))
        ]
    );
    let (outcome, _) = fixture.run(&planned, &Releases::default());
    assert_eq!(outcome.status, Status::Succeeded);
    assert_eq!(names(&home.join(".local/bin")), [] as [&str; 0]);
    assert_eq!(names(&data), [] as [&str; 0]);
    assert!(fixture.scan().tools.is_empty());
}

#[test]
fn a_release_file_may_be_the_executable_and_github_may_keep_its_sum() {
    let fixture = linux();
    let (home, data) = (&fixture.home, fixture.data());

    // jq publishes one executable per platform, and one file with the sums of all of them.
    let jq = "https://github.com/jqlang/jq/releases";
    let binary = b"#!/bin/sh\necho jq-1.8.2\n".to_vec();
    let sums = format!(
        "{}  jq-linux-amd64\n{} *jq-linux-arm64\n",
        "0".repeat(64),
        sha256(&binary)
    );
    let web = Releases::default()
        .latest(jq, "jq-1.8.2")
        .text(format!("{jq}/download/jq-1.8.2/sha256sum.txt"), sums)
        .file(format!("{jq}/download/jq-1.8.2/jq-linux-arm64"), binary);
    fixture.done(Action::Install, "jq", &web);
    assert_eq!(names(&data.join("jq/1.8.2")), ["jq"]);
    assert_eq!(
        std::fs::read_link(home.join(".local/bin/jq")).unwrap(),
        data.join("jq/1.8.2/jq")
    );

    // fd publishes no sums. GitHub keeps the SHA-256 of each release file.
    let fd = "https://github.com/sharkdp/fd/releases";
    let dir = "fd-v10.4.0-aarch64-unknown-linux-musl";
    let archive = tar_gz(&[(&format!("{dir}/fd"), "#!/bin/sh\necho fd 10.4.0\n")]);
    let record = format!(
        r#"{{"assets": [{{"name": "other.tar.gz", "digest": "sha256:{}"}},
            {{"name": "{dir}.tar.gz", "digest": "sha256:{}"}}]}}"#,
        "0".repeat(64),
        sha256(&archive)
    );
    let api = "https://api.github.com/repos/sharkdp/fd/releases/tags/v10.4.0";
    let web = Releases::default()
        .latest(fd, "v10.4.0")
        .text(api.to_string(), record)
        .file(
            format!("{fd}/download/v10.4.0/{dir}.tar.gz"),
            archive.clone(),
        );
    let lines = fixture.done(Action::Install, "fd", &web);
    assert!(
        lines[2].ends_with("as GitHub's record of the release says"),
        "{lines:#?}"
    );

    let report = fixture.scan();
    let versions: Vec<_> = report
        .tools
        .iter()
        .map(|tool| (tool.id.as_str(), tool.instances[0].version.as_deref()))
        .collect();
    assert_eq!(versions, [("fd", Some("10.4.0")), ("jq", Some("1.8.2"))]);

    // A release GitHub has no SHA-256 for is not installed.
    let old = Releases::default()
        .latest(fd, "v10.4.0")
        .text(
            api.to_string(),
            format!(r#"{{"assets": [{{"name": "{dir}.tar.gz", "digest": null}}]}}"#),
        )
        .file(format!("{fd}/download/v10.4.0/{dir}.tar.gz"), archive);
    let planned = fixture.plan(Action::Update, "fd").unwrap();
    let (outcome, _) = fixture.run(&planned, &old);
    assert_eq!(
        failed(outcome),
        format!("GitHub has no SHA-256 of {dir}.tar.gz. Nothing was installed.")
    );
    assert_eq!(names(&data.join("fd")), ["10.4.0", "receipt.json"]);
}

#[test]
fn a_command_toolup_did_not_put_there_is_in_the_way() {
    let fixture = linux();
    let rg = fixture.home.join(".local/bin/rg");
    script(&rg, "echo 'ripgrep 14.0.0'");
    assert_eq!(
        fixture.plan(Action::Install, "ripgrep"),
        Err(Refusal::InTheWay { path: rg.clone() })
    );

    // It also stops a task that was planned before the command was there.
    std::fs::remove_file(&rg).unwrap();
    let planned = fixture.plan(Action::Install, "ripgrep").unwrap();
    script(&rg, "echo 'ripgrep 14.0.0'");
    let (outcome, _) = fixture.run(&planned, &ripgrep("15.1.0"));
    assert_eq!(
        failed(outcome),
        format!(
            "{} is in the way: Toolup did not put it there. Nothing was installed.",
            rg.display()
        )
    );
    assert_eq!(names(&fixture.data()), [] as [&str; 0]);
}

/// A `.tar.gz` with one entry that `tar::Builder` would not write.
fn odd_archive(name: &str, kind: tar::EntryType) -> Vec<u8> {
    let mut header = tar::Header::new_gnu();
    header.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
    header.set_entry_type(kind);
    header.set_size(0);
    header.set_mode(0o755);
    if kind.is_symlink() {
        // A link to nothing: code that unpacked it by mistake would reach no file of the machine.
        header.set_link_name("nowhere/at-all").unwrap();
    }
    header.set_cksum();
    let mut tar = header.as_bytes().to_vec();
    tar.extend([0u8; 1024]);
    gz(&tar)
}

#[test]
fn an_archive_with_a_link_or_a_path_outside_is_not_unpacked() {
    let fixture = linux();
    let planned = fixture.plan(Action::Install, "ripgrep").unwrap();
    let asset = format!("{RG}/download/15.1.0/{RG_DIR}.tar.gz");
    let serve = |archive: Vec<u8>| {
        let sum = format!("{}  {RG_DIR}.tar.gz\n", sha256(&archive));
        ripgrep("15.1.0")
            .text(format!("{asset}.sha256"), sum)
            .file(asset.clone(), archive)
    };

    let link = serve(odd_archive(
        &format!("{RG_DIR}/rg"),
        tar::EntryType::Symlink,
    ));
    let (outcome, _) = fixture.run(&planned, &link);
    assert_eq!(
        failed(outcome),
        format!(
            "the release file has {RG_DIR}/rg, which is neither a file nor a directory. \
             Nothing was installed."
        )
    );

    let outside = serve(odd_archive("../../.local/bin/rg", tar::EntryType::Regular));
    let (outcome, _) = fixture.run(&planned, &outside);
    assert_eq!(
        failed(outcome),
        "the release file has ../../.local/bin/rg, which is outside its own directory. Nothing \
         was installed."
    );

    // An archive without the executable the recipe names.
    let empty = serve(tar_gz(&[(&format!("{RG_DIR}/README"), "read me")]));
    let (outcome, _) = fixture.run(&planned, &empty);
    assert_eq!(
        failed(outcome),
        format!("{RG_DIR}.tar.gz has no file {RG_DIR}/rg. Nothing was installed.")
    );

    assert!(!fixture.home.join(".local/bin").exists());
    assert_eq!(names(&fixture.data().join("ripgrep")), [] as [&str; 0]);
}

/// A `.zip` with these files, and a link to nowhere at `link`.
fn zip(files: &[(&str, &str)], link: Option<&str>) -> Vec<u8> {
    use zip::write::SimpleFileOptions;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (path, body) in files {
        zip.start_file(*path, options).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    if let Some(link) = link {
        zip.add_symlink(link, "nowhere/at-all", options).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn a_release_file_may_be_a_zip_archive() {
    let fixture = linux();
    // ripgrep's recipe, with a zip in place of the `.tar.gz`, as most releases for Windows come.
    let text = include_str!("../../../catalog/tools/ripgrep.toml");
    let text = text.replace("unknown-linux-musl.tar.gz", "unknown-linux-musl.zip");
    let homebrew = include_str!("../../../catalog/tools/homebrew.toml");
    let files = [("homebrew.toml", homebrew), ("ripgrep.toml", text.as_str())];
    let (catalog, problems) = Catalog::parse(files);
    assert!(problems.is_empty(), "{problems:?}");
    let planned = fixture
        .plan_in(&catalog, Action::Install, "ripgrep")
        .unwrap();

    let asset = format!("{RG}/download/15.1.0/{RG_DIR}.zip");
    let serve = |archive: Vec<u8>| {
        Releases::default()
            .latest(RG, "15.1.0")
            .text(
                format!("{asset}.sha256"),
                format!("{}  {RG_DIR}.zip\n", sha256(&archive)),
            )
            .file(asset.clone(), archive)
    };

    // A link and a path outside stop it, as they do in a `.tar.gz`.
    let link = serve(zip(&[], Some(&format!("{RG_DIR}/rg"))));
    let (outcome, _) = fixture.run_in(&catalog, &planned, &link);
    assert_eq!(
        failed(outcome),
        format!(
            "the release file has {RG_DIR}/rg, which is neither a file nor a directory. \
             Nothing was installed."
        )
    );
    for outside in ["../../.local/bin/rg", "/tmp/rg", "..\\..\\rg", "C:rg"] {
        let (outcome, _) = fixture.run_in(&catalog, &planned, &serve(zip(&[(outside, "x")], None)));
        assert_eq!(
            failed(outcome),
            format!(
                "the release file has {outside}, which is outside its own directory. Nothing \
                 was installed."
            )
        );
    }
    assert!(!fixture.home.join(".local/bin").exists());

    let rg = "#!/bin/sh\necho 'ripgrep 15.1.0 (rev abc)'\n".to_string();
    let files = [
        (format!("{RG_DIR}/rg"), rg.as_str()),
        (format!("{RG_DIR}/doc/rg.1"), "the manual"),
    ];
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(path, body)| (path.as_str(), *body))
        .collect();
    let (outcome, lines) = fixture.run_in(&catalog, &planned, &serve(zip(&files, None)));
    assert_eq!(outcome.status, Status::Succeeded, "{outcome:?}\n{lines:#?}");
    let version = fixture.data().join("ripgrep/15.1.0");
    assert_eq!(names(&version.join(RG_DIR)), ["doc", "rg"]);
    let command = fixture.home.join(".local/bin/rg");
    assert_eq!(
        std::fs::read_link(&command).unwrap(),
        version.join(RG_DIR).join("rg")
    );
    // A zip made on Windows has no Unix mode: the command still runs.
    let output = std::process::Command::new(&command).output().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "ripgrep 15.1.0 (rev abc)\n"
    );
}

#[test]
fn a_cancelled_download_leaves_the_old_version_as_it_is() {
    let fixture = linux();
    fixture.done(Action::Install, "ripgrep", &ripgrep("15.0.0"));
    let planned = fixture.plan(Action::Update, "ripgrep").unwrap();
    let web = Releases {
        cancel: Some(Arc::new(AtomicBool::new(false))),
        ..ripgrep("15.1.0")
    };
    let (outcome, lines) = fixture.run(&planned, &web);
    assert_eq!(outcome.status, Status::Cancelled, "{lines:#?}");
    assert_eq!(
        names(&fixture.data().join("ripgrep")),
        ["15.0.0", "receipt.json"]
    );
    let rg = &fixture.scan().tools[0].instances[0];
    assert_eq!(rg.version.as_deref(), Some("15.0.0"));
}

#[test]
fn a_bin_directory_that_is_not_on_path_still_shows_the_tool() {
    let mut fixture = linux();
    fixture.machine.path.remove(0);
    fixture.done(Action::Install, "ripgrep", &ripgrep("15.1.0"));
    let report = fixture.scan();
    let rg = &report.tools[0].instances[0];
    assert_eq!(
        (rg.source, rg.standing, rg.on_path, rg.active),
        (SourceKind::Direct, Standing::Recommended, false, false)
    );
    assert_eq!(rg.path, Some(fixture.home.join(".local/bin/rg")));
}

#[test]
fn a_switch_installs_the_binary_then_uninstalls_through_the_old_source() {
    let fixture = linux();
    let brew = fixture.base.join("brew");
    formula(&brew, "ripgrep", "14.1.1", &["rg"], true);
    script(
        &brew.join("bin/brew"),
        r#"prefix="${0%/bin/brew}"
echo "$*" >> "$prefix/calls"
[ "$*" = "uninstall ripgrep" ] && rm -rf "$prefix/Cellar/ripgrep" "$prefix/opt/ripgrep" "$prefix/bin/rg""#,
    );
    let report = fixture.scan();
    let request = Request {
        action: Action::Migrate,
        tool: "ripgrep".to_string(),
        instance: Some(0),
        path: None,
        recipe: None,
    };
    let planned = plan(Catalog::builtin(), &fixture.machine, &report, &request).unwrap();
    let kinds: Vec<&str> = planned
        .steps
        .iter()
        .map(|step| match step {
            Step::Direct(_) => "direct",
            Step::Verify { .. } => "verify",
            Step::Run { .. } => "run",
            Step::Remove { .. } => "remove",
            Step::Path { .. } | Step::AccountPath { .. } => "path",
        })
        .collect();
    assert_eq!(kinds, ["direct", "verify", "run", "verify"]);

    let (outcome, lines) = fixture.run(&planned, &ripgrep("15.1.0"));
    assert_eq!(outcome.status, Status::Succeeded, "{outcome:?}\n{lines:#?}");
    let rg = fixture.home.join(".local/bin/rg");
    assert!(
        lines.contains(&format!("ripgrep 15.1.0 is installed at {}", rg.display())),
        "{lines:#?}"
    );
    // Each scan asks Homebrew its version, which changes nothing. The task asks for one uninstall.
    let calls = std::fs::read_to_string(brew.join("calls")).unwrap();
    let changes: Vec<&str> = calls.lines().filter(|call| *call != "--version").collect();
    assert_eq!(changes, ["uninstall ripgrep"]);
    let report = fixture.scan();
    let ripgrep = report
        .tools
        .iter()
        .find(|tool| tool.id == "ripgrep")
        .unwrap();
    let sources: Vec<_> = ripgrep
        .instances
        .iter()
        .map(|instance| instance.source)
        .collect();
    assert_eq!(sources, [SourceKind::Direct]);
}

const EXPORT: &str = r#"export PATH="$HOME/.local/bin:$PATH""#;

/// A Linux machine whose PATH does not have the bin directory, with `shell` as the user's shell.
fn off_path(shell: &str) -> Fixture {
    let mut fixture = linux();
    fixture.machine.path.remove(0);
    let shell = ("SHELL".to_string(), shell.to_string());
    fixture.machine.env.extend([shell]);
    fixture
}

#[test]
fn a_plan_offers_the_line_that_puts_the_bin_directory_on_path() {
    let fixture = off_path("/usr/bin/zsh");
    let (home, machine) = (&fixture.home, &fixture.machine);
    let zshrc = home.join(".zshrc");
    std::fs::write(&zshrc, "# mine\nalias ll='ls -l'").unwrap();
    let ask = |tool: &str, path: Option<bool>| {
        let request = Request {
            action: Action::Install,
            tool: tool.to_string(),
            instance: None,
            path,
            recipe: None,
        };
        plan(Catalog::builtin(), machine, &fixture.scan(), &request).unwrap()
    };
    let kinds = |plan: &Plan| -> Vec<&str> {
        let kind = |step: &Step| match step {
            Step::Direct(_) => "direct",
            Step::Path { .. } => "path",
            _ => "other",
        };
        plan.steps.iter().map(kind).collect()
    };
    let offer = |add: bool| {
        Some(PathLine {
            dir: home.join(".local/bin"),
            file: Some(zshrc.clone()),
            line: Some(EXPORT.to_string()),
            add,
        })
    };

    // The user can say no: the plan installs, and leaves the file as it is.
    let without = ask("ripgrep", Some(false));
    assert_eq!(
        (kinds(&without), &without.path),
        (vec!["direct"], &offer(false))
    );
    let (outcome, lines) = fixture.run(&without, &ripgrep("15.1.0"));
    assert_eq!(outcome.status, Status::Succeeded, "{lines:#?}");
    assert_eq!(
        lines.last().unwrap(),
        &format!(
            "{} is not on PATH: a shell finds the command once PATH has it.",
            home.join(".local/bin").display()
        )
    );
    assert_eq!(
        std::fs::read_to_string(&zshrc).unwrap(),
        "# mine\nalias ll='ls -l'"
    );

    // The answer stays for the next plan, until the user says yes.
    shell::remember(machine, without.path.as_ref().unwrap()).unwrap();
    assert_eq!(ask("jq", None).path, offer(false));
    let with = ask("jq", Some(true));
    shell::remember(machine, with.path.as_ref().unwrap()).unwrap();
    let with = ask("jq", None);
    assert_eq!(
        (kinds(&with), &with.path),
        (vec!["direct", "path"], &offer(true))
    );
    assert_eq!(
        with.steps[1],
        Step::Path {
            file: zshrc.clone(),
            line: EXPORT.to_string()
        }
    );

    let jq = "https://github.com/jqlang/jq/releases";
    let binary = b"#!/bin/sh\necho jq-1.8.2\n".to_vec();
    let web = Releases::default()
        .latest(jq, "jq-1.8.2")
        .text(
            format!("{jq}/download/jq-1.8.2/sha256sum.txt"),
            format!("{}  jq-linux-arm64\n", sha256(&binary)),
        )
        .file(format!("{jq}/download/jq-1.8.2/jq-linux-arm64"), binary);
    let (outcome, lines) = fixture.run(&with, &web);
    assert_eq!(outcome.status, Status::Succeeded, "{lines:#?}");
    assert_eq!(
        lines.last().unwrap(),
        &format!(
            "added to {}: {EXPORT}. A new terminal has the directory on PATH.",
            zshrc.display()
        )
    );
    assert_eq!(
        std::fs::read_to_string(&zshrc).unwrap(),
        format!("# mine\nalias ll='ls -l'\n\n{}\n{EXPORT}\n", shell::MARK)
    );

    // The file has the line, so no later plan offers it, and no task adds it twice.
    let later = ask("fd", None);
    assert_eq!((kinds(&later), &later.path), (vec!["direct"], &None));
    assert!(shell::configured(machine));
    assert!(!shell::add(&zshrc, EXPORT).unwrap());
}

#[test]
fn the_line_goes_to_the_file_the_users_shell_reads() {
    let offered = |fixture: &Fixture| {
        let offer = shell::offer(&fixture.machine)?;
        let file = offer
            .file?
            .strip_prefix(&fixture.home)
            .unwrap()
            .to_path_buf();
        Some((file.display().to_string(), offer.line?))
    };
    let export = EXPORT.to_string();
    assert_eq!(
        offered(&off_path("/bin/bash")),
        Some((".bashrc".to_string(), export.clone()))
    );
    let mut mac = off_path("/bin/bash");
    mac.machine.platform = Platform::Macos;
    assert_eq!(
        offered(&mac),
        Some((".bash_profile".to_string(), export.clone()))
    );
    let mut zsh = off_path("/bin/zsh");
    let dotfiles = (
        "ZDOTDIR".to_string(),
        zsh.home.join("dotfiles").display().to_string(),
    );
    zsh.machine.env.extend([dotfiles]);
    assert_eq!(
        offered(&zsh),
        Some(("dotfiles/.zshrc".to_string(), export.clone()))
    );

    // fish reads every file of `conf.d`, so the line gets a file of its own.
    let fish = off_path("/usr/bin/fish");
    let line = r#"fish_add_path -g "$HOME/.local/bin""#.to_string();
    assert_eq!(
        offered(&fish),
        Some((".config/fish/conf.d/toolup.fish".to_string(), line.clone()))
    );
    let file = fish.home.join(".config/fish/conf.d/toolup.fish");
    assert!(shell::add(&file, &line).unwrap());
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        format!("{}\n{line}\n", shell::MARK)
    );

    // No offer for a shell Toolup does not know, on Windows, and when PATH has the directory.
    assert_eq!(offered(&off_path("/usr/bin/nu")), None);
    let mut windows = off_path("/bin/zsh");
    windows.machine.platform = Platform::Windows;
    assert_eq!(offered(&windows), None);
    let mut on_path = linux();
    on_path
        .machine
        .env
        .extend([("SHELL".to_string(), "/bin/zsh".to_string())]);
    std::fs::create_dir_all(on_path.home.join(".local/bin")).unwrap();
    assert_eq!(offered(&on_path), None);
}

#[test]
fn a_configuration_file_that_is_a_link_stays_a_link() {
    let fixture = off_path("/bin/zsh");
    let (kept, zshrc) = (
        fixture.base.join("dotfiles/zshrc"),
        fixture.home.join(".zshrc"),
    );
    common::write(&kept, "# kept in a repository\n");
    common::link(&kept, &zshrc);
    assert!(shell::add(&zshrc, EXPORT).unwrap());
    assert!(std::fs::symlink_metadata(&zshrc).unwrap().is_symlink());
    assert_eq!(
        std::fs::read_to_string(&kept).unwrap(),
        format!("# kept in a repository\n\n{}\n{EXPORT}\n", shell::MARK)
    );
}

/// The client the app downloads with, against a server on this machine.
#[cfg(feature = "http")]
#[test]
fn the_https_client_reads_a_release_file_as_it_arrives() {
    use std::io::{BufRead, BufReader};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let body: Vec<u8> = (0..300_000u32).map(|n| (n % 251) as u8).collect();
    let served = body.clone();
    let server = std::thread::spawn(move || {
        for (status, body) in [("200 OK", served.as_slice()), ("404 Not Found", &b"no"[..])] {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            while request.read_line(&mut line).unwrap() > 2 {
                line.clear();
            }
            let length = body.len();
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
            );
            stream.write_all(head.as_bytes()).unwrap();
            for part in body.chunks(7000) {
                stream.write_all(part).unwrap();
                stream.flush().unwrap();
            }
        }
    });
    let web = latest::Https::default();
    let mut read = Vec::new();
    let mut file = web.open(&format!("http://{address}/file")).unwrap();
    file.read_to_end(&mut read).unwrap();
    assert_eq!((read.len(), sha256(&read)), (body.len(), sha256(&body)));
    // A release file that is not there is an error, not a file with the error page in it.
    assert!(web.open(&format!("http://{address}/missing")).is_err());
    server.join().unwrap();
}
