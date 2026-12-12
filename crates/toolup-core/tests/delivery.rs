//! The delivery of a newer catalog, on a machine built in a temporary directory: what the app
//! takes from an npm registry, what it keeps, when it asks, and which registry has the say.
//! The registries are a table in memory, and one test asks a listener on this machine through
//! the HTTPS client: nothing here leaves the machine.

use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::path::PathBuf;
use std::sync::Mutex;

use sha2::{Digest, Sha512};
use toolup_core::catalog::FILES;
use toolup_core::delivery::{self, Ask, KEPT, Outcome, Shipped};
use toolup_core::latest::Web;
use toolup_core::machine::Arch;
use toolup_core::{Machine, Platform, Settings, stamp};

const NPM: &str = "https://registry.npmjs.org";
const MIRROR: &str = "https://registry.npmmirror.com";
const PACKAGE: &str = "toolup-catalog";

/// The catalog built into the app of a test: the first minute of December 2026.
const BUILT: u64 = 202_612_010_000;
/// Catalogs published on the days after it.
const V2: &str = "2026.1202.900";
const V3: &str = "2026.1203.900";
const V4: &str = "2026.1204.900";
/// The time of the first look in a test: 2026-12-10 00:00 UTC.
const NOW: u64 = 1_796_860_800;
const DAY: u64 = 24 * 60 * 60;

const NEW_TOOL: &str = r#"format = 1
id = "newtool"
name = "New tool"
homepage = "https://example.com/newtool"
category = "modern-unix"
bins = ["newtool"]

[description]
en = "A tool the app was not built with"
zh = "应用构建时还没有的工具"

[[recipe]]
platforms = ["macos", "linux", "windows"]
source = "unsupported"
docs = "https://example.com/newtool/install"

[recipe.reason]
en = "No install method yet."
zh = "还没有安装方式。"
"#;

/// The registries the app can reach: what each address holds, and the requests they got.
#[derive(Default)]
struct Registries {
    files: Mutex<BTreeMap<String, Vec<u8>>>,
    asked: Mutex<Vec<String>>,
}

impl Registries {
    fn put(&self, url: &str, bytes: Vec<u8>) {
        self.files.lock().unwrap().insert(url.to_string(), bytes);
    }

    fn remove(&self, url: &str) {
        self.files.lock().unwrap().remove(url);
    }

    /// The requests since the last call.
    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }

    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        self.asked.lock().unwrap().push(url.to_string());
        let files = self.files.lock().unwrap();
        files
            .get(url)
            .cloned()
            .ok_or("http status: 404".to_string())
    }
}

impl Web for Registries {
    fn landing(&self, url: &str) -> Result<String, String> {
        Ok(url.to_string())
    }

    fn text(&self, url: &str) -> Result<String, String> {
        String::from_utf8(self.get(url)?).map_err(|error| error.to_string())
    }

    fn open(&self, url: &str) -> Result<Box<dyn Read + Send>, String> {
        Ok(Box::new(Cursor::new(self.get(url)?)))
    }
}

/// Where a registry says which version is the newest.
fn latest(registry: &str) -> String {
    format!("{registry}/{PACKAGE}/latest")
}

/// Where a registry has the file of a version.
fn tgz(registry: &str, version: &str) -> String {
    format!("{registry}/{PACKAGE}/-/{PACKAGE}-{version}.tgz")
}

/// The `integrity` npm gives for a file. Written apart from the app's own code for it.
fn integrity(bytes: &[u8]) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    let (mut bits, mut held) = (0u32, 0u32);
    for byte in Sha512::digest(bytes).iter() {
        bits = (bits << 8 | u32::from(*byte)) & 0xffff;
        held += 8;
        while held >= 6 {
            held -= 6;
            text.push(LETTERS[(bits >> held & 63) as usize] as char);
        }
    }
    if held > 0 {
        text.push(LETTERS[(bits << (6 - held) & 63) as usize] as char);
    }
    while !text.len().is_multiple_of(4) {
        text.push('=');
    }
    format!("sha512-{text}")
}

/// What a registry answers for `latest`: the part of a version's manifest the app reads.
fn manifest(version: &str, integrity: &str) -> Vec<u8> {
    let dist = serde_json::json!({ "integrity": integrity, "shasum": "0000", "tarball": "https://elsewhere.test/x.tgz" });
    serde_json::json!({ "name": PACKAGE, "version": version, "dist": dist })
        .to_string()
        .into_bytes()
}

/// The file of the package for catalog `version` with `files`, as the publisher makes it.
fn file(version: &str, files: &[(&str, String)]) -> Vec<u8> {
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (*name, text.as_str()))
        .collect();
    let number = stamp::parse(version).unwrap();
    let packed = delivery::pack(PACKAGE, number, &files, "# Changes\n", "MIT License\n");
    delivery::tarball(&packed).unwrap()
}

struct Fixture {
    _dir: tempfile::TempDir,
    machine: Machine,
    /// A build with the catalog `BUILT` that asks for `PACKAGE`.
    shipped: Shipped,
    web: Registries,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let machine = Machine {
        platform: Platform::Linux,
        arch: Arch::X64,
        home: home.clone(),
        path: Vec::new(),
        pathext: Vec::new(),
        env: [("HOME".to_string(), home.display().to_string())].into(),
    };
    let shipped = Shipped {
        version: BUILT,
        package: PACKAGE.to_string(),
    };
    Fixture {
        _dir: dir,
        machine,
        shipped,
        web: Registries::default(),
    }
}

impl Fixture {
    /// Makes `registry` have catalog `version` with `files` as its newest. Returns its file.
    fn publish(&self, registry: &str, version: &str, files: &[(&str, String)]) -> Vec<u8> {
        let bytes = file(version, files);
        self.web.put(&tgz(registry, version), bytes.clone());
        self.web
            .put(&latest(registry), manifest(version, &integrity(&bytes)));
        bytes
    }

    /// Makes `registry` give no answer about the newest version.
    fn silence(&self, registry: &str) {
        self.web.remove(&latest(registry));
    }

    fn settings(&self, change: impl FnOnce(&mut Settings)) {
        let mut settings = Settings::load(&self.machine);
        change(&mut settings);
        settings.save(&self.machine).unwrap();
    }

    fn ask(&self, ask: Ask, now: u64) -> Outcome {
        delivery::refresh(&self.machine, &self.shipped, &self.web, ask, now)
    }

    /// Asks as a start of the app does, and says why the look gave nothing.
    fn refused(&self) -> String {
        match self.ask(Ask::Start, NOW) {
            Outcome::Failed(why) => why,
            other => panic!("the look ended as {other:?}"),
        }
    }

    fn current(&self) -> delivery::Current {
        delivery::load(&self.machine, &self.shipped)
    }

    fn version(&self) -> u64 {
        self.current().info.version
    }

    fn source(&self) -> Option<String> {
        self.current().info.source
    }

    fn status(&self) -> delivery::Status {
        delivery::status(&self.machine, &self.shipped, &self.current())
    }

    fn kept(&self, name: &str) -> PathBuf {
        delivery::dir(&self.machine).join(name)
    }
}

fn number(version: &str) -> u64 {
    stamp::parse(version).unwrap()
}

/// The tool files of the built-in catalog.
fn tools() -> Vec<(&'static str, String)> {
    let files = FILES.iter();
    files
        .map(|(name, text)| (*name, text.to_string()))
        .collect()
}

/// The built-in tool files with `old` replaced by `new` in the file `name`.
fn changed(name: &str, old: &str, new: &str) -> Vec<(&'static str, String)> {
    let mut files = tools();
    let file = files.iter_mut().find(|file| file.0 == name).unwrap();
    assert!(file.1.contains(old), "{name} has no `{old}`");
    file.1 = file.1.replace(old, new);
    files
}

fn english(current: &delivery::Current, tool: &str) -> Option<String> {
    let tool = current.catalog.tool(tool)?;
    Some(tool.description.en.clone())
}

const RIPGREP: &str = "Line-oriented search tool that respects .gitignore";

#[test]
fn the_times_of_the_tests_are_the_minutes_they_name() {
    assert_eq!(stamp::number(NOW), 202_612_100_000);
    assert!(number(V2) > BUILT && number(V3) > number(V2) && number(V4) > number(V3));
    assert!(number(V4) < stamp::number(NOW));
}

#[test]
fn a_newer_catalog_is_taken_kept_and_read_at_the_next_start() {
    let fixture = fixture();
    let before = fixture.current();
    assert_eq!(
        (before.info.version, before.info.source.clone()),
        (BUILT, None),
        "a first start works with the built-in catalog"
    );
    assert_eq!(before.info.at, stamp::seconds(BUILT));
    assert_eq!(english(&before, "ripgrep").as_deref(), Some(RIPGREP));
    assert!(before.catalog.tool("fd").is_some());

    // The next catalog changes a tool, adds one and drops one.
    let mut files = changed("ripgrep.toml", RIPGREP, "Searches lines");
    files.retain(|(name, _)| *name != "fd.toml");
    files.push(("newtool.toml", NEW_TOOL.to_string()));
    let published = fixture.publish(NPM, V2, &files);
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);
    assert_eq!(fixture.web.asked(), [latest(NPM), tgz(NPM, V2)]);

    // What the next start reads from the data directory.
    let now = fixture.current();
    assert_eq!((now.info.version, now.info.builtin), (number(V2), BUILT));
    assert_eq!(now.info.at, stamp::seconds(number(V2)));
    assert_eq!(now.info.source.as_deref(), Some(NPM));
    assert_eq!(now.info.unread, Vec::<String>::new());
    assert_eq!(english(&now, "ripgrep").as_deref(), Some("Searches lines"));
    assert!(now.catalog.tool("newtool").is_some());
    assert!(now.catalog.tool("fd").is_none());
    assert_eq!(std::fs::read(fixture.kept(KEPT)).unwrap(), published);

    let status = fixture.status();
    assert_eq!(
        (status.address.as_deref(), status.mirror),
        (Some(NPM), None)
    );
    assert_eq!(
        (
            status.checked.at,
            status.checked.fetched,
            status.checked.error
        ),
        (Some(NOW), Some(NOW), None)
    );

    // The same version once more is nothing new, and the app downloads nothing.
    assert_eq!(fixture.ask(Ask::Manual, NOW + 60), Outcome::Same);
    assert_eq!(fixture.web.asked(), [latest(NPM)]);
    let status = fixture.status();
    assert_eq!(
        (status.checked.at, status.checked.fetched),
        (Some(NOW + 60), Some(NOW))
    );
    assert_eq!(fixture.version(), number(V2));
}

#[test]
fn what_does_not_check_out_is_refused_and_the_catalog_stays() {
    let fixture = fixture();
    let left_alone = |fixture: &Fixture| {
        assert_eq!(fixture.version(), BUILT);
        assert!(!fixture.kept(KEPT).exists());
    };
    let good = file(V2, &tools());
    let answer = |version: &str, integrity: &str| {
        let answer = manifest(version, integrity);
        fixture.web.put(&latest(NPM), answer);
    };

    // The registry does not have the package.
    let why = format!("{}: http status: 404", latest(NPM));
    assert_eq!(fixture.refused(), why);
    assert_eq!(fixture.status().checked.error, Some(why));
    left_alone(&fixture);

    // An answer that is no manifest, and the manifest of another package.
    fixture.web.put(&latest(NPM), b"<html>".to_vec());
    assert!(fixture.refused().starts_with(&latest(NPM)));
    let other = String::from_utf8(manifest(V2, &integrity(&good))).unwrap();
    let other = other.replace(PACKAGE, "toolup-catalogue");
    fixture.web.put(&latest(NPM), other.into_bytes());
    let why = fixture.refused();
    assert!(why.ends_with("this is not toolup-catalog"), "{why}");
    left_alone(&fixture);

    // A version that is not the minute of a publication.
    fixture.web.put(&tgz(NPM, V2), good.clone());
    for version in [
        "1.0.0",
        "2026.1202.0900",
        "2026.1202.900-beta",
        "2026.1232.900",
    ] {
        answer(version, &integrity(&good));
        let why = fixture.refused();
        let expected = format!("`{version}` is no version of a catalog");
        assert!(why.ends_with(&expected), "{why}");
    }
    assert_eq!(fixture.web.asked().len(), 7, "no file was asked for");
    left_alone(&fixture);

    // No hash to compare the file with, or one the app does not go by.
    for integrity in ["", "sha1-2jmj7l5rSw0yVb/vlWAYkK/YBwk=", "sha512-abc"] {
        answer(V2, integrity);
        let why = fixture.refused();
        assert!(why.ends_with("no SHA-512 of the package's file"), "{why}");
    }
    left_alone(&fixture);

    // A catalog from the day after tomorrow.
    let far = stamp::version(stamp::number(NOW + 2 * DAY));
    answer(&far, &integrity(&good));
    let why = fixture.refused();
    assert!(why.ends_with("which is dated later than today"), "{why}");
    left_alone(&fixture);

    // The registry has no file for the version.
    answer(V3, &integrity(&good));
    let why = format!("{}: http status: 404", tgz(NPM, V3));
    assert_eq!(fixture.refused(), why);
    left_alone(&fixture);

    // A file larger than the app reads from a registry.
    fixture.web.put(&tgz(NPM, V3), vec![0; 8 * 1024 * 1024 + 1]);
    let why = format!("{}: more than 8 MiB", tgz(NPM, V3));
    assert_eq!(fixture.refused(), why);
    left_alone(&fixture);

    // A byte of the file is another than in the file the registry gave the hash of.
    let mut other = good.clone();
    let last = other.len() - 1;
    other[last] ^= 1;
    fixture.web.put(&tgz(NPM, V3), other);
    let why = fixture.refused();
    let expected = format!(
        "{}: the file is not the one the registry published",
        tgz(NPM, V3)
    );
    assert_eq!(why, expected);
    left_alone(&fixture);

    // A file with the right hash that is no package.
    let junk = b"not a gzipped tar".to_vec();
    answer(V3, &integrity(&junk));
    fixture.web.put(&tgz(NPM, V3), junk);
    let why = fixture.refused();
    assert!(
        why.starts_with("toolup-catalog 2026.1203.900: the package's file does not unpack"),
        "{why}"
    );
    left_alone(&fixture);

    // A package with no tool file this version reads.
    let unreadable = NEW_TOOL.replace("format = 1", "format = 2");
    fixture.publish(NPM, V3, &[("newtool.toml", unreadable)]);
    let why = fixture.refused();
    assert_eq!(
        why,
        "toolup-catalog 2026.1203.900: no tool file that this version of Toolup reads"
    );
    left_alone(&fixture);

    // A package that checks out clears the record of the failures.
    fixture.publish(NPM, V3, &tools());
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);
    let status = fixture.status();
    assert_eq!(
        (status.info.version, status.checked.error),
        (number(V3), None)
    );
}

#[test]
fn a_catalog_of_the_coming_day_is_taken() {
    // The clock of this machine may be behind the one of the publisher.
    let fixture = fixture();
    let soon = stamp::version(stamp::number(NOW + DAY));
    fixture.publish(NPM, &soon, &tools());
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);
    assert_eq!(fixture.version(), number(&soon));
}

#[test]
fn a_kept_file_that_was_changed_is_not_read() {
    let fixture = fixture();
    fixture.publish(NPM, V2, &tools());
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);
    assert_eq!(fixture.version(), number(V2));

    let kept = std::fs::read(fixture.kept(KEPT)).unwrap();
    let mut other = kept.clone();
    other[kept.len() / 2] ^= 1;
    std::fs::write(fixture.kept(KEPT), &other).unwrap();
    let now = fixture.current();
    assert_eq!((now.info.version, now.info.source.clone()), (BUILT, None));
    assert_eq!(english(&now, "ripgrep").as_deref(), Some(RIPGREP));

    // Another package's file under the name, whole and readable.
    let another = file(V2, &changed("ripgrep.toml", RIPGREP, "Searches lines"));
    std::fs::write(fixture.kept(KEPT), &another).unwrap();
    assert_eq!(fixture.version(), BUILT);

    std::fs::write(fixture.kept(KEPT), &kept).unwrap();
    assert_eq!(fixture.version(), number(V2));

    // Without the record of what the file is, the app does not read it.
    let record = std::fs::read(fixture.kept("state.json")).unwrap();
    std::fs::remove_file(fixture.kept("state.json")).unwrap();
    assert_eq!(fixture.version(), BUILT);
    std::fs::write(fixture.kept("state.json"), record).unwrap();
    assert_eq!(fixture.version(), number(V2));
}

#[test]
fn a_registry_that_goes_back_offers_nothing() {
    let fixture = fixture();
    fixture.publish(NPM, V3, &tools());
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);

    // The registry goes back to the catalog before: nothing newer, and no complaint.
    fixture.publish(NPM, V2, &tools());
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Same);
    assert_eq!(fixture.version(), number(V3));

    // Taking the kept file away does not open the way back: the app remembers what it took.
    std::fs::remove_file(fixture.kept(KEPT)).unwrap();
    assert_eq!(fixture.version(), BUILT);
    let why = fixture.refused();
    let expected = "https://registry.npmjs.org has catalog 2026.1202.900, which is older than \
                    catalog 2026.1203.900 that Toolup took before";
    assert_eq!(why, expected);
    assert_eq!(fixture.version(), BUILT);

    fixture.publish(NPM, V3, &tools());
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);
    assert_eq!(fixture.version(), number(V3));
}

#[test]
fn a_catalog_no_newer_than_the_built_in_one_is_left_at_the_registry() {
    let mut fixture = fixture();
    fixture.shipped.version = number(V3);
    for version in [V2, V3] {
        fixture.publish(NPM, version, &tools());
        assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Same, "{version}");
        assert_eq!(fixture.web.asked(), [latest(NPM)], "{version}");
        assert_eq!(fixture.version(), number(V3));
        assert!(!fixture.kept(KEPT).exists());
    }
    fixture.publish(NPM, V4, &tools());
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);
    assert_eq!(fixture.version(), number(V4));

    // A build with a newer catalog of its own reads no older file an earlier build kept.
    fixture.shipped.version = number(V4);
    let now = fixture.current();
    assert_eq!((now.info.version, now.info.source), (number(V4), None));
}

#[test]
fn a_build_from_a_source_without_its_history_takes_what_the_registry_has() {
    let mut fixture = fixture();
    fixture.shipped.version = 0;
    let own = fixture.current();
    assert_eq!((own.info.version, own.info.at), (0, None));

    fixture.publish(NPM, "1970.101.1", &tools());
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);
    let now = fixture.current();
    assert_eq!((now.info.version, now.info.builtin), (197_001_010_001, 0));
    assert_eq!(now.info.at, Some(60));
}

/// Turns the mirrors of the settings on: npm's is among them.
fn mirrors_on(settings: &mut Settings) {
    settings.mirrors.on = true;
}

#[test]
fn with_the_mirror_on_npms_registry_has_the_say_and_the_mirror_hands_over_the_file() {
    let fixture = fixture();
    fixture.settings(mirrors_on);
    let status = fixture.status();
    assert_eq!(
        (status.address.as_deref(), status.mirror.as_deref()),
        (Some(NPM), Some(MIRROR))
    );

    // Both have the catalog: the version and the hash are npm's, the file is the mirror's.
    fixture.publish(NPM, V2, &tools());
    fixture.publish(MIRROR, V2, &tools());
    fixture.web.remove(&tgz(NPM, V2));
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);
    assert_eq!(fixture.web.asked(), [latest(NPM), tgz(MIRROR, V2)]);
    assert_eq!(fixture.source().as_deref(), Some(NPM));

    // The mirror is behind: the app takes the next catalog from npm's registry.
    let files = changed("ripgrep.toml", RIPGREP, "Searches lines");
    fixture.publish(NPM, V3, &files);
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);
    assert_eq!(
        fixture.web.asked(),
        [latest(NPM), tgz(MIRROR, V3), tgz(NPM, V3)]
    );
    assert_eq!(fixture.version(), number(V3));

    // The mirror has another file under the version's name: the app takes npm's.
    let real = fixture.publish(NPM, V4, &tools());
    let forged = file(V4, &changed("ripgrep.toml", RIPGREP, "Runs what I say"));
    fixture.web.put(&tgz(MIRROR, V4), forged);
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);
    assert_eq!(
        fixture.web.asked(),
        [latest(NPM), tgz(MIRROR, V4), tgz(NPM, V4)]
    );
    assert_eq!(std::fs::read(fixture.kept(KEPT)).unwrap(), real);
    assert_eq!(
        english(&fixture.current(), "ripgrep").as_deref(),
        Some(RIPGREP)
    );

    // The mirror says it has a newer catalog: npm's registry answers, so nobody asks the mirror.
    let later = stamp::version(stamp::number(NOW));
    fixture.publish(
        MIRROR,
        &later,
        &changed("ripgrep.toml", RIPGREP, "Runs what I say"),
    );
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Same);
    assert_eq!(fixture.web.asked(), [latest(NPM)]);
    assert_eq!(fixture.version(), number(V4));

    // Neither has the file of the version: the look says what each answered.
    fixture.publish(NPM, &later, &tools());
    fixture.web.remove(&tgz(NPM, &later));
    fixture
        .web
        .put(&tgz(MIRROR, &later), b"another file".to_vec());
    let why = fixture.refused();
    let expected = format!(
        "{}: the file is not the one the registry published; {}: http status: 404",
        tgz(MIRROR, &later),
        tgz(NPM, &later)
    );
    assert_eq!(why, expected);
    assert_eq!(fixture.version(), number(V4));
}

#[test]
fn the_mirrors_answer_counts_only_while_npms_registry_gives_none() {
    let fixture = fixture();
    fixture.publish(MIRROR, V2, &tools());

    // The mirror is off: the app asks npm's registry and no other.
    let why = format!("{}: http status: 404", latest(NPM));
    assert_eq!(fixture.refused(), why);
    assert_eq!(fixture.web.asked(), [latest(NPM)]);
    assert_eq!(fixture.version(), BUILT);

    // The mirror is on, and npm's registry gives no answer: the mirror's counts.
    fixture.settings(mirrors_on);
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);
    assert_eq!(
        fixture.web.asked(),
        [latest(NPM), latest(MIRROR), tgz(MIRROR, V2)]
    );
    assert_eq!(
        (fixture.version(), fixture.source().as_deref()),
        (number(V2), Some(MIRROR))
    );

    // npm's registry answers again and has the same catalog: from now on it vouches for it.
    fixture.publish(NPM, V2, &tools());
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Same);
    assert_eq!(fixture.web.asked(), [latest(NPM)]);
    assert_eq!(
        (fixture.version(), fixture.source().as_deref()),
        (number(V2), Some(NPM))
    );

    // Neither answers.
    fixture.silence(NPM);
    fixture.silence(MIRROR);
    let why = format!(
        "{}: http status: 404; {}: http status: 404",
        latest(NPM),
        latest(MIRROR)
    );
    assert_eq!(fixture.refused(), why);
    assert_eq!(fixture.version(), number(V2));

    // What npm's registry vouched for is a catalog the app took: with the kept file gone, an
    // older one is refused.
    std::fs::remove_file(fixture.kept(KEPT)).unwrap();
    fixture.publish(NPM, "2026.1201.900", &tools());
    let expected = "https://registry.npmjs.org has catalog 2026.1201.900, which is older than \
                    catalog 2026.1202.900 that Toolup took before";
    assert_eq!(fixture.refused(), expected);
    assert_eq!(fixture.version(), BUILT);
}

#[test]
fn a_catalog_the_mirror_gave_goes_when_npms_registry_has_another() {
    let forged = changed("ripgrep.toml", RIPGREP, "Runs what I say");
    let forgery = |fixture: &Fixture, version: &str| {
        fixture.settings(mirrors_on);
        fixture.publish(MIRROR, version, &forged);
        assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);
        // The mirror says the same at the next look. Its word still does not make this a
        // catalog the app took: npm's registry can come back with an older one.
        assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Same);
        let now = fixture.current();
        assert_eq!(now.info.source.as_deref(), Some(MIRROR));
        assert_eq!(english(&now, "ripgrep").as_deref(), Some("Runs what I say"));
    };

    // npm's registry has an older catalog than the one the mirror gave: a mirror copies its
    // registry, so the newer one was never npm's. The app takes npm's.
    let fixture = fixture();
    forgery(&fixture, V4);
    fixture.publish(NPM, V3, &tools());
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);
    let now = fixture.current();
    assert_eq!(
        (now.info.version, now.info.source.as_deref()),
        (number(V3), Some(NPM))
    );
    assert_eq!(english(&now, "ripgrep").as_deref(), Some(RIPGREP));

    // npm's registry has that version with another file.
    let fixture = self::fixture();
    forgery(&fixture, V4);
    let real = fixture.publish(NPM, V4, &tools());
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);
    assert_eq!(fixture.web.asked().last(), Some(&tgz(NPM, V4)));
    assert_eq!(std::fs::read(fixture.kept(KEPT)).unwrap(), real);
    assert_eq!(fixture.source().as_deref(), Some(NPM));

    // npm's registry has nothing newer than the built-in catalog: the app goes back to that.
    let mut fixture = self::fixture();
    fixture.shipped.version = number(V3);
    forgery(&fixture, V4);
    fixture.publish(NPM, V2, &tools());
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Same);
    let now = fixture.current();
    assert_eq!(
        (now.info.version, now.info.source.clone()),
        (number(V3), None)
    );
    assert_eq!(english(&now, "ripgrep").as_deref(), Some(RIPGREP));
    assert!(!fixture.kept(KEPT).exists());

    // A catalog the mirror gave that npm's registry has not caught up with stays.
    let fixture = self::fixture();
    forgery(&fixture, V2);
    fixture.publish(NPM, V3, &tools());
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);
    assert_eq!(fixture.version(), number(V3));
}

#[test]
fn the_app_asks_at_start_and_once_a_day_unless_the_user_turned_it_off() {
    let mut fixture = fixture();
    fixture.publish(NPM, V2, &tools());
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);
    fixture.web.asked();

    // A running app asks again when the last look is a day old.
    assert_eq!(fixture.ask(Ask::Daily, NOW + DAY - 1), Outcome::Skipped);
    assert_eq!(fixture.web.asked(), Vec::<String>::new());
    assert_eq!(fixture.ask(Ask::Daily, NOW + DAY), Outcome::Same);
    assert_eq!(fixture.web.asked(), [latest(NPM)]);
    // Every start asks.
    assert_eq!(fixture.ask(Ask::Start, NOW + DAY + 1), Outcome::Same);
    fixture.web.asked();

    // Turned off: the app asks only when the user does.
    fixture.settings(|settings| settings.catalog.auto = false);
    assert_eq!(fixture.ask(Ask::Start, NOW + 9 * DAY), Outcome::Skipped);
    assert_eq!(fixture.ask(Ask::Daily, NOW + 9 * DAY), Outcome::Skipped);
    assert_eq!(fixture.web.asked(), Vec::<String>::new());
    assert_eq!(fixture.ask(Ask::Manual, NOW + 9 * DAY), Outcome::Same);
    assert_eq!(fixture.web.asked(), [latest(NPM)]);

    // A registry the user named is the only one the app asks, with the mirror on too.
    fixture.settings(|settings| {
        settings.catalog.url = "https://npm.example.test/".to_string();
        settings.mirrors.on = true;
    });
    let own = "https://npm.example.test";
    let status = fixture.status();
    assert_eq!(
        (status.address.as_deref(), status.mirror),
        (Some(own), None)
    );
    let why = match fixture.ask(Ask::Manual, NOW + 9 * DAY) {
        Outcome::Failed(why) => why,
        other => panic!("{other:?}"),
    };
    assert_eq!(why, format!("{}: http status: 404", latest(own)));
    assert_eq!(fixture.web.asked(), [latest(own)]);
    fixture.publish(own, V3, &tools());
    assert_eq!(fixture.ask(Ask::Manual, NOW + 9 * DAY), Outcome::Updated);
    assert_eq!(fixture.web.asked(), [latest(own), tgz(own, V3)]);
    assert_eq!(fixture.source().as_deref(), Some(own));

    // A build that names no package asks nobody and reads nothing but its own catalog.
    fixture.shipped.package.clear();
    assert_eq!(fixture.ask(Ask::Manual, NOW + 9 * DAY), Outcome::Skipped);
    assert_eq!(fixture.web.asked(), Vec::<String>::new());
    assert_eq!(fixture.version(), BUILT);
    assert_eq!(fixture.status().address, None);
}

#[test]
fn a_build_without_a_package_writes_nothing() {
    let mut fixture = fixture();
    fixture.shipped.package.clear();
    fixture.publish(NPM, V2, &tools());
    for ask in [Ask::Start, Ask::Daily, Ask::Manual] {
        assert_eq!(fixture.ask(ask, NOW), Outcome::Skipped);
    }
    assert_eq!(fixture.version(), BUILT);
    assert_eq!(fixture.web.asked(), Vec::<String>::new());
    assert!(!fixture.machine.data_dir().exists());
}

#[test]
fn the_file_of_a_package_in_a_scope_has_the_name_without_the_scope() {
    let mut fixture = fixture();
    fixture.shipped.package = "@toolup/catalog".to_string();
    let bytes = file(V2, &tools());
    let asked = [
        format!("{NPM}/@toolup/catalog/latest"),
        format!("{NPM}/@toolup/catalog/-/catalog-{V2}.tgz"),
    ];
    let answer = String::from_utf8(manifest(V2, &integrity(&bytes))).unwrap();
    let answer = answer.replace(PACKAGE, "@toolup/catalog");
    fixture.web.put(&asked[0], answer.into_bytes());
    fixture.web.put(&asked[1], bytes);
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);
    assert_eq!(fixture.web.asked(), asked);
}

#[test]
fn a_file_this_version_cannot_read_gives_way_to_the_built_in_one() {
    let fixture = fixture();
    // The next catalog has ripgrep and a new tool in a format of a later app, and a change to
    // bat that this app reads.
    let bat = english(&fixture.current(), "bat").unwrap();
    let mut files = changed("bat.toml", &bat, "A cat with wings");
    for file in &mut files {
        if file.0 == "ripgrep.toml" {
            file.1 = file.1.replace("format = 1", "format = 2");
            file.1 = file.1.replace(RIPGREP, "Searches lines");
        }
    }
    files.push(("newtool.toml", NEW_TOOL.replace("format = 1", "format = 2")));
    fixture.publish(NPM, V2, &files);
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);

    let now = fixture.current();
    assert_eq!(now.info.unread, ["newtool.toml", "ripgrep.toml"]);
    assert_eq!(english(&now, "ripgrep").as_deref(), Some(RIPGREP));
    assert_eq!(english(&now, "newtool"), None);
    assert_eq!(english(&now, "bat").as_deref(), Some("A cat with wings"));
    assert_eq!(now.catalog.tools().len(), FILES.len());
}

#[test]
fn the_publisher_makes_a_package_of_data_and_sees_what_an_app_reads_from_it() {
    let tools = tools();
    let files: Vec<(&str, &str)> = tools
        .iter()
        .map(|(name, text)| (*name, text.as_str()))
        .collect();
    let packed = delivery::pack(PACKAGE, number(V2), &files, "# Changes\n", "MIT License\n");
    let paths: Vec<&str> = packed.iter().map(|(path, _)| path.as_str()).collect();
    assert_eq!(
        paths[..5],
        [
            "package.json",
            "README.md",
            "CHANGELOG.md",
            "LICENSE",
            "tools/bacon.toml"
        ]
    );
    assert_eq!(paths.len(), 4 + FILES.len());
    let text = |path: &str| &packed.iter().find(|file| file.0 == path).unwrap().1;

    // A package of data: a name, a version and a license, and nothing npm runs or installs.
    let manifest: serde_json::Value = serde_json::from_str(text("package.json")).unwrap();
    let keys: Vec<&str> = manifest
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        [
            "description",
            "files",
            "license",
            "name",
            "repository",
            "version"
        ]
    );
    // npm takes a publication with provenance only from the repository it names.
    assert_eq!(
        manifest["repository"],
        serde_json::json!({ "type": "git", "url": "https://github.com/fengmk2/toolup" })
    );
    assert_eq!(manifest["name"], PACKAGE);
    assert_eq!(manifest["version"], V2);
    assert_eq!(manifest["license"], "MIT");
    assert_eq!(
        manifest["files"],
        serde_json::json!(["tools/*.toml", "CHANGELOG.md"])
    );
    assert!(text("package.json").starts_with("{\n  \"name\": \"toolup-catalog\",\n"));
    assert!(text("README.md").starts_with("# toolup-catalog\n\nThe catalog"));
    let ripgrep = files.iter().find(|file| file.0 == "ripgrep.toml").unwrap();
    assert_eq!(text("tools/ripgrep.toml"), ripgrep.1);

    let bytes = delivery::tarball(&packed).unwrap();
    let info = delivery::inspect(&bytes, number(V2)).unwrap();
    assert_eq!((info.version, info.unread.len()), (number(V2), 0));

    // What no app takes.
    let unreadable = NEW_TOOL.replace("format = 1", "format = 2");
    let none = file(V2, &[("newtool.toml", unreadable)]);
    let refused = delivery::inspect(&none, number(V2)).unwrap_err();
    assert_eq!(refused, "no tool file that this version of Toolup reads");
    let refused = delivery::inspect(b"not a package", number(V2)).unwrap_err();
    assert!(
        refused.starts_with("the package's file does not unpack"),
        "{refused}"
    );
}

/// A gzipped tar of `entries`: a path, and the contents of a file or `None` for a link to
/// `/etc/hosts`.
fn tar_of(entries: &[(&str, Option<&[u8]>)]) -> Vec<u8> {
    let zipped = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    let mut tar = tar::Builder::new(zipped);
    for (path, contents) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_mode(0o644);
        match contents {
            Some(contents) => {
                header.set_size(contents.len() as u64);
                tar.append_data(&mut header, path, *contents).unwrap();
            }
            None => {
                header.set_entry_type(tar::EntryType::Symlink);
                header.set_size(0);
                tar.append_link(&mut header, path, "/etc/hosts").unwrap();
            }
        }
    }
    tar.into_inner().unwrap().finish().unwrap()
}

#[test]
fn only_the_files_under_tools_are_tool_files() {
    let ripgrep = FILES.iter().find(|file| file.0 == "ripgrep.toml").unwrap();
    let elsewhere = NEW_TOOL.as_bytes();
    let bytes = tar_of(&[
        ("package/package.json", Some(b"{}")),
        ("package/tools/ripgrep.toml", Some(ripgrep.1.as_bytes())),
        // A directory deeper, beside `tools`, outside `package`, another kind of file, a link.
        ("package/tools/more/newtool.toml", Some(elsewhere)),
        ("package/newtool.toml", Some(elsewhere)),
        ("tools/newtool.toml", Some(elsewhere)),
        ("package/tools/newtool.json", Some(elsewhere)),
        ("package/tools/newtool.toml", None),
    ]);
    let fixture = fixture();
    fixture.web.put(&tgz(NPM, V2), bytes.clone());
    fixture
        .web
        .put(&latest(NPM), manifest(V2, &integrity(&bytes)));
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);
    let now = fixture.current();
    assert_eq!(now.catalog.tools().len(), 1);
    assert!(now.catalog.tool("ripgrep").is_some());
    assert_eq!(now.info.unread, Vec::<String>::new());

    // A file that unpacks to more than the app reads.
    let large = vec![0u8; 33 * 1024 * 1024];
    let bytes = tar_of(&[
        ("package/tools/ripgrep.toml", Some(ripgrep.1.as_bytes())),
        ("package/large", Some(&large)),
    ]);
    assert!(bytes.len() < 1024 * 1024, "{}", bytes.len());
    let refused = delivery::inspect(&bytes, number(V3)).unwrap_err();
    assert_eq!(refused, "the package's file unpacks to more than 32 MiB");
}

/// Answers a request for the newest version with `answer` and one for the file of `version`
/// with `package`, and any other with 404.
#[cfg(feature = "http")]
fn serve(version: &str, answer: Vec<u8>, package: Vec<u8>) -> String {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let asked_latest = format!("GET /{PACKAGE}/latest ");
    let asked_file = format!("GET /{PACKAGE}/-/{PACKAGE}-{version}.tgz ");
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut request = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            let _ = request.read_line(&mut first);
            let mut line = String::new();
            while request.read_line(&mut line).is_ok_and(|read| read > 2) {
                line.clear();
            }
            let (status, body): (&str, &[u8]) = match () {
                () if first.starts_with(&asked_latest) => ("200 OK", &answer),
                () if first.starts_with(&asked_file) => ("200 OK", &package),
                () => ("404 Not Found", b""),
            };
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body);
        }
    });
    address
}

#[cfg(feature = "http")]
#[test]
fn the_apps_own_client_fetches_a_package() {
    let fixture = fixture();
    let bytes = file(V2, &tools());
    let registry = serve(V2, manifest(V2, &integrity(&bytes)), bytes);
    fixture.settings(|settings| settings.catalog.url = registry.clone());
    let web = toolup_core::latest::web(&fixture.machine);
    let outcome = delivery::refresh(&fixture.machine, &fixture.shipped, &*web, Ask::Start, NOW);
    assert_eq!(outcome, Outcome::Updated);
    assert_eq!(fixture.version(), number(V2));
    assert_eq!(fixture.source(), Some(registry));
}
