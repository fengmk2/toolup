//! The delivery of a newer catalog, on a machine built in a temporary directory: which packages
//! the app takes, what it keeps, and when it asks. The keys are made here and nothing else
//! trusts them. The address is a table in memory, and one test asks a listener on this machine
//! through the HTTPS client: nothing here leaves the machine.

use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::path::PathBuf;
use std::sync::Mutex;

use nsh_package::{App, Certificate, Contents, SecretKey, certify, revoke};
use toolup_core::catalog::FILES;
use toolup_core::delivery::{self, APP_ID, Ask, Outcome, PACKAGE, REVOCATIONS, Shipped};
use toolup_core::latest::Web;
use toolup_core::machine::Arch;
use toolup_core::{Machine, Platform, Settings};

const ADDRESS: &str = "https://catalog.test/toolup";
/// The time of the first look in a test.
const NOW: u64 = 1_800_000_000;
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

/// A release key and what a root key says about it.
struct Release {
    key: SecretKey,
    certificate: Certificate,
}

/// A release key that `root` certifies for `apps`, for the hour around now.
fn release(root: &SecretKey, apps: &[&str]) -> Release {
    let key = SecretKey::generate().unwrap();
    let apps: Vec<String> = apps.iter().map(|app| app.to_string()).collect();
    let now = delivery::now();
    let certificate = certify(root, &key.public(), &apps, now - 60, now + 3600);
    Release { key, certificate }
}

/// The address the app asks: the files it has, and the requests it got.
#[derive(Default)]
struct Address {
    files: Mutex<BTreeMap<String, Vec<u8>>>,
    asked: Mutex<Vec<String>>,
}

impl Address {
    fn put(&self, url: &str, bytes: Vec<u8>) {
        self.files.lock().unwrap().insert(url.to_string(), bytes);
    }

    /// The requests since the last call.
    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }
}

impl Web for Address {
    fn landing(&self, url: &str) -> Result<String, String> {
        Ok(url.to_string())
    }

    fn text(&self, _: &str) -> Result<String, String> {
        Err("a package is no text".to_string())
    }

    fn open(&self, url: &str) -> Result<Box<dyn Read + Send>, String> {
        self.asked.lock().unwrap().push(url.to_string());
        match self.files.lock().unwrap().get(url) {
            Some(bytes) => Ok(Box::new(Cursor::new(bytes.clone()))),
            None => Err("http status: 404".to_string()),
        }
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    machine: Machine,
    root: SecretKey,
    /// A build with catalog 1 that trusts `root` and asks `ADDRESS`.
    shipped: Shipped,
    address: Address,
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
    let root = SecretKey::generate().unwrap();
    let shipped = Shipped {
        version: 1,
        roots: vec![root.public().to_base64()],
        url: ADDRESS.to_string(),
    };
    Fixture {
        _dir: dir,
        machine,
        root,
        shipped,
        address: Address::default(),
    }
}

impl Fixture {
    fn release(&self) -> Release {
        release(&self.root, &[APP_ID])
    }

    /// Puts catalog `version` with `files` at the address, signed by `release`.
    fn publish(&self, release: &Release, version: u64, files: &[(&str, String)]) {
        self.address.put(
            &format!("{ADDRESS}/{PACKAGE}"),
            package(release, version, files),
        );
    }

    fn ask(&self, ask: Ask, now: u64) -> Outcome {
        delivery::refresh(&self.machine, &self.shipped, &self.address, ask, now)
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

    fn file(&self, name: &str) -> PathBuf {
        delivery::dir(&self.machine).join(name)
    }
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

fn package(release: &Release, version: u64, files: &[(&str, String)]) -> Vec<u8> {
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (*name, text.as_str()))
        .collect();
    delivery::pack(version, &files, &release.key, &release.certificate).unwrap()
}

fn english(current: &delivery::Current, tool: &str) -> Option<String> {
    let tool = current.catalog.tool(tool)?;
    Some(tool.description.en.clone())
}

const RIPGREP: &str = "Line-oriented search tool that respects .gitignore";

#[test]
fn a_newer_signed_catalog_is_taken_kept_and_read_at_the_next_start() {
    let fixture = fixture();
    let before = fixture.current();
    assert_eq!(
        (before.info.version, before.info.published),
        (1, None),
        "a first start works with the built-in catalog"
    );
    assert_eq!(english(&before, "ripgrep").as_deref(), Some(RIPGREP));
    assert!(before.catalog.tool("fd").is_some());

    // Catalog 2 changes a tool, adds one and drops one.
    let mut files = changed("ripgrep.toml", RIPGREP, "Searches lines");
    files.retain(|(name, _)| *name != "fd.toml");
    files.push(("newtool.toml", NEW_TOOL.to_string()));
    let signed = delivery::now();
    fixture.publish(&fixture.release(), 2, &files);
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);
    assert_eq!(
        fixture.address.asked(),
        [
            format!("{ADDRESS}/{REVOCATIONS}"),
            format!("{ADDRESS}/{PACKAGE}")
        ]
    );

    // What the next start reads from the data directory.
    let now = fixture.current();
    assert_eq!((now.info.version, now.info.builtin), (2, 1));
    assert!(now.info.published.is_some_and(|at| at >= signed));
    assert_eq!(now.info.unread, Vec::<String>::new());
    assert_eq!(english(&now, "ripgrep").as_deref(), Some("Searches lines"));
    assert!(now.catalog.tool("newtool").is_some());
    assert!(now.catalog.tool("fd").is_none());
    assert!(fixture.file(PACKAGE).is_file());

    let status = delivery::status(&fixture.machine, &fixture.shipped, &now);
    assert_eq!(status.address.as_deref(), Some(ADDRESS));
    assert_eq!(
        (
            status.checked.at,
            status.checked.fetched,
            status.checked.error
        ),
        (Some(NOW), Some(NOW), None)
    );

    // The same package once more is nothing new.
    assert_eq!(fixture.ask(Ask::Manual, NOW + 60), Outcome::Same);
    let status = delivery::status(&fixture.machine, &fixture.shipped, &fixture.current());
    assert_eq!(
        (status.checked.at, status.checked.fetched),
        (Some(NOW + 60), Some(NOW))
    );
    assert_eq!(fixture.version(), 2);
}

#[test]
fn a_package_that_does_not_check_out_is_refused_and_the_catalog_stays() {
    let fixture = fixture();
    let url = format!("{ADDRESS}/{PACKAGE}");
    let left_alone = |fixture: &Fixture| {
        assert_eq!(fixture.version(), 1);
        assert!(!fixture.file(PACKAGE).exists());
    };

    // The address has no package.
    assert_eq!(fixture.refused(), format!("{url}: http status: 404"));
    let status = delivery::status(&fixture.machine, &fixture.shipped, &fixture.current());
    assert_eq!(
        status.checked.error,
        Some(format!("{url}: http status: 404"))
    );
    left_alone(&fixture);

    // A file larger than the app reads from the address.
    fixture.address.put(&url, vec![0; 8 * 1024 * 1024 + 1]);
    assert_eq!(fixture.refused(), format!("{url}: more than 8 MiB"));
    left_alone(&fixture);

    // A root key this build does not trust certified the signer.
    let stranger = SecretKey::generate().unwrap();
    fixture.publish(&release(&stranger, &[APP_ID]), 2, &tools());
    let why = fixture.refused();
    assert!(why.contains("which is not trusted"), "{why}");
    left_alone(&fixture);

    // A byte of a tool file changed after the signing.
    let mut bytes = package(&fixture.release(), 2, &tools());
    let at = bytes
        .windows(RIPGREP.len())
        .position(|window| window == RIPGREP.as_bytes())
        .unwrap();
    bytes[at] = b'l';
    fixture.address.put(&url, bytes);
    let why = fixture.refused();
    assert!(why.contains("the signature does not verify"), "{why}");
    left_alone(&fixture);

    // A package of an app, signed by a key the root certified for every id.
    let any = release(&fixture.root, &["*"]);
    let app = Contents {
        app: App {
            id: "com.example.toolup".to_string(),
            name: "Toolup".to_string(),
            version: "9.0.0".to_string(),
            build: 9,
        },
        capabilities: None,
        source: "// an app\n".to_string(),
        bytecode: None,
        source_map: None,
        assets: vec![("tools/ripgrep.toml".to_string(), FILES[0].1.into())],
        min_runtime: Some("0.9.0".to_string()),
    };
    let bytes = nsh_package::build(&app, &any.key, &any.certificate).unwrap();
    fixture.address.put(&url, bytes);
    let why = fixture.refused();
    assert!(why.contains("which is no catalog"), "{why}");
    left_alone(&fixture);

    // A key certified for the app signs no catalog.
    let files = [("ripgrep.toml", RIPGREP)];
    let other = release(&fixture.root, &["com.example.toolup"]);
    let packed = delivery::pack(2, &files, &other.key, &other.certificate);
    assert!(packed.is_err(), "{packed:?}");

    // A package with no tool file this version reads.
    let unreadable = NEW_TOOL.replace("format = 1", "format = 2");
    fixture.publish(&fixture.release(), 2, &[("newtool.toml", unreadable)]);
    let why = fixture.refused();
    assert!(why.contains("no tool file that this version"), "{why}");
    left_alone(&fixture);

    // A package that checks out clears the record of the failures.
    fixture.publish(&fixture.release(), 2, &tools());
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);
    let status = delivery::status(&fixture.machine, &fixture.shipped, &fixture.current());
    assert_eq!((status.info.version, status.checked.error), (2, None));
}

#[test]
fn a_kept_package_that_was_changed_is_not_read() {
    let fixture = fixture();
    fixture.publish(&fixture.release(), 2, &tools());
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);
    assert_eq!(fixture.version(), 2);

    let kept = std::fs::read(fixture.file(PACKAGE)).unwrap();
    let mut other = kept.clone();
    let at = other
        .windows(RIPGREP.len())
        .position(|window| window == RIPGREP.as_bytes())
        .unwrap();
    other[at] = b'l';
    std::fs::write(fixture.file(PACKAGE), &other).unwrap();
    let now = fixture.current();
    assert_eq!((now.info.version, now.info.published), (1, None));
    assert_eq!(english(&now, "ripgrep").as_deref(), Some(RIPGREP));

    std::fs::write(fixture.file(PACKAGE), &kept).unwrap();
    assert_eq!(fixture.version(), 2);
}

#[test]
fn an_older_catalog_is_refused_once_a_newer_one_was_taken() {
    let fixture = fixture();
    let release = fixture.release();
    fixture.publish(&release, 3, &tools());
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);

    // The address goes back to catalog 2, with a signature that checks out.
    fixture.publish(&release, 2, &tools());
    let why = fixture.refused();
    assert!(
        why.contains("build 2 is older than build 3, which was accepted before"),
        "{why}"
    );
    assert_eq!(fixture.version(), 3);

    // Taking the kept package away does not open the way back: the store remembers.
    std::fs::remove_file(fixture.file(PACKAGE)).unwrap();
    assert_eq!(fixture.version(), 1);
    let why = fixture.refused();
    assert!(why.contains("is older than build 3"), "{why}");
    assert_eq!(fixture.version(), 1);

    fixture.publish(&release, 3, &tools());
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);
    assert_eq!(fixture.version(), 3);
}

#[test]
fn a_catalog_no_newer_than_the_built_in_one_is_left_at_the_address() {
    let mut fixture = fixture();
    fixture.shipped.version = 5;
    let release = fixture.release();
    for version in [4, 5] {
        fixture.publish(&release, version, &tools());
        assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Same, "{version}");
        assert_eq!(fixture.version(), 5);
        assert!(!fixture.file(PACKAGE).exists());
    }
    fixture.publish(&release, 6, &tools());
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);
    assert_eq!(fixture.version(), 6);

    // A build with a newer catalog of its own reads no older package of an earlier build.
    fixture.shipped.version = 6;
    let now = fixture.current();
    assert_eq!((now.info.version, now.info.published), (6, None));
}

#[test]
fn a_revoked_release_key_signs_no_catalog() {
    let fixture = fixture();
    let list = format!("{ADDRESS}/{REVOCATIONS}");
    let leaked = fixture.release();
    fixture.publish(&leaked, 2, &tools());
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);
    assert_eq!(fixture.version(), 2);

    // The root revokes the key. What the key signs from now on is refused, and so is what the
    // app took from it before.
    let revoked = revoke(&fixture.root, 1, &[leaked.key.public().id()], &[]);
    fixture.address.put(&list, revoked.to_json().into_bytes());
    fixture.publish(&leaked, 3, &tools());
    let why = fixture.refused();
    assert!(why.contains("revoked: release key"), "{why}");
    assert_eq!(fixture.version(), 1);

    // The store keeps the list. An address without it, or with an older one that revokes
    // nothing, does not bring the key back.
    fixture.address.files.lock().unwrap().remove(&list);
    assert!(fixture.refused().contains("revoked: release key"));
    let empty = revoke(&fixture.root, 1, &[], &[]);
    fixture.address.put(&list, empty.to_json().into_bytes());
    assert!(fixture.refused().contains("revoked: release key"));

    // A list that someone else signed revokes nothing.
    let stranger = SecretKey::generate().unwrap();
    let next = fixture.release();
    let forged = revoke(&stranger, 2, &[next.key.public().id()], &[]);
    fixture.address.put(&list, forged.to_json().into_bytes());
    fixture.publish(&next, 3, &tools());
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);
    assert_eq!(fixture.version(), 3);
}

#[test]
fn the_app_asks_at_start_and_once_a_day_unless_the_user_turned_it_off() {
    let mut fixture = fixture();
    fixture.publish(&fixture.release(), 2, &tools());
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);
    fixture.address.asked();

    // A running app asks again when the last look is a day old.
    assert_eq!(fixture.ask(Ask::Daily, NOW + DAY - 1), Outcome::Skipped);
    assert_eq!(fixture.address.asked(), Vec::<String>::new());
    assert_eq!(fixture.ask(Ask::Daily, NOW + DAY), Outcome::Same);
    assert_eq!(fixture.address.asked().len(), 2);
    // Every start asks.
    assert_eq!(fixture.ask(Ask::Start, NOW + DAY + 1), Outcome::Same);
    fixture.address.asked();

    // Turned off: the app asks only when the user does.
    let mut settings = Settings::default();
    settings.catalog.auto = false;
    settings.save(&fixture.machine).unwrap();
    assert_eq!(fixture.ask(Ask::Start, NOW + 9 * DAY), Outcome::Skipped);
    assert_eq!(fixture.ask(Ask::Daily, NOW + 9 * DAY), Outcome::Skipped);
    assert_eq!(fixture.address.asked(), Vec::<String>::new());
    assert_eq!(fixture.ask(Ask::Manual, NOW + 9 * DAY), Outcome::Same);
    assert_eq!(fixture.address.asked().len(), 2);

    // The user's own address takes the place of the built-in one.
    settings.catalog.url = "https://mirror.test/copy/".to_string();
    settings.save(&fixture.machine).unwrap();
    let why = match fixture.ask(Ask::Manual, NOW + 9 * DAY) {
        Outcome::Failed(why) => why,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        why,
        "https://mirror.test/copy/catalog.nshpkg: http status: 404"
    );
    assert_eq!(
        fixture.address.asked(),
        [
            "https://mirror.test/copy/revocations.json",
            "https://mirror.test/copy/catalog.nshpkg"
        ]
    );

    // A build that trusts no key asks nobody and reads nothing but its own catalog.
    fixture.shipped.roots.clear();
    assert_eq!(fixture.ask(Ask::Manual, NOW + 9 * DAY), Outcome::Skipped);
    assert_eq!(fixture.address.asked(), Vec::<String>::new());
    assert_eq!(fixture.version(), 1);
    let status = delivery::status(&fixture.machine, &fixture.shipped, &fixture.current());
    assert_eq!(status.address, None);
}

#[test]
fn a_build_without_a_root_key_writes_nothing() {
    let mut fixture = fixture();
    fixture.shipped.roots.clear();
    fixture.publish(&fixture.release(), 2, &tools());
    for ask in [Ask::Start, Ask::Daily, Ask::Manual] {
        assert_eq!(fixture.ask(ask, NOW), Outcome::Skipped);
    }
    assert_eq!(fixture.version(), 1);
    assert!(!fixture.machine.data_dir().exists());
}

#[test]
fn a_file_this_version_cannot_read_gives_way_to_the_built_in_one() {
    let fixture = fixture();
    // Catalog 2 has ripgrep and a new tool in a format of a later app, and a change to bat
    // that this app reads.
    let bat = english(&fixture.current(), "bat").unwrap();
    let mut files = changed("bat.toml", &bat, "A cat with wings");
    for file in &mut files {
        if file.0 == "ripgrep.toml" {
            file.1 = file.1.replace("format = 1", "format = 2");
            file.1 = file.1.replace(RIPGREP, "Searches lines");
        }
    }
    files.push(("newtool.toml", NEW_TOOL.replace("format = 1", "format = 2")));
    fixture.publish(&fixture.release(), 2, &files);
    assert_eq!(fixture.ask(Ask::Start, NOW), Outcome::Updated);

    let now = fixture.current();
    let mut unread = now.info.unread.clone();
    unread.sort();
    assert_eq!(unread, ["newtool.toml", "ripgrep.toml"]);
    assert_eq!(english(&now, "ripgrep").as_deref(), Some(RIPGREP));
    assert_eq!(english(&now, "newtool"), None);
    assert_eq!(english(&now, "bat").as_deref(), Some("A cat with wings"));
    assert_eq!(now.catalog.tools().len(), FILES.len());
}

#[test]
fn the_publisher_sees_what_an_app_reads_from_a_package() {
    let fixture = fixture();
    let roots = fixture.shipped.roots.clone();
    let bytes = package(&fixture.release(), 7, &tools());
    let info = delivery::inspect(&bytes, &roots).unwrap();
    assert_eq!((info.version, info.unread.len()), (7, 0));

    let stranger = SecretKey::generate().unwrap();
    let bytes = package(&release(&stranger, &[APP_ID]), 7, &tools());
    let refused = delivery::inspect(&bytes, &roots).unwrap_err();
    assert!(refused.contains("which is not trusted"), "{refused}");
    let no_key = delivery::inspect(&bytes, &["not a key".to_string()]).unwrap_err();
    assert!(no_key.starts_with("root key `not a key`"), "{no_key}");
}

/// Answers every request for `/catalog.nshpkg` with `package`, and any other with 404.
#[cfg(feature = "http")]
fn serve(package: Vec<u8>) -> String {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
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
            let found = first.starts_with("GET /catalog.nshpkg ");
            let (status, body): (&str, &[u8]) = match found {
                true => ("200 OK", &package),
                false => ("404 Not Found", b""),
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
    let mut fixture = fixture();
    let bytes = package(&fixture.release(), 2, &tools());
    fixture.shipped.url = serve(bytes);
    let web = toolup_core::latest::web(&fixture.machine);
    let outcome = delivery::refresh(&fixture.machine, &fixture.shipped, &*web, Ask::Start, NOW);
    assert_eq!(outcome, Outcome::Updated);
    assert_eq!(fixture.version(), 2);
}
