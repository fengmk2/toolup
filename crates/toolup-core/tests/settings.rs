//! The user's settings, on a machine built in a temporary directory: the mirrors in the commands
//! of a plan and in the update check, the proxy in the commands a task runs and in Toolup's own
//! requests, and the line for PATH that the settings page adds and takes out. `brew`, `npm`,
//! `cargo` and `uv` are shell scripts, and the proxy is a listener on this machine: nothing here
//! installs software or leaves the machine.
#![cfg(unix)]

mod common;

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use common::{formula, link, script, write};
use toolup_core::latest::{self, Web};
use toolup_core::machine::Arch;
use toolup_core::settings::{Appearance, Language, Mirrors, PROXY_VARS};
use toolup_core::tasks::{self, Action, Plan, Request, Status, Step, plan};
use toolup_core::{Catalog, Machine, Platform, Report, Settings, SourceKind, scan, shell};

const TUNA_BREW: &str = "https://mirrors.tuna.tsinghua.edu.cn/homebrew-bottles";

/// A `brew` that notes its arguments, and the proxy and mirror variables it was started with.
const BREW: &str = r#"prefix="${0%/bin/brew}"
echo "$*" >> "$prefix/calls"
env | grep -E '^([A-Za-z]+_proxy|[A-Z]+_PROXY|HOMEBREW_(API|BOTTLE)_DOMAIN)=' | sort >> "$prefix/env"
case "$1 $2" in
  "outdated --formula") echo '{"formulae": [{"name": "ripgrep", "current_version": "16.0.0"}]}' ;;
  "install broken") echo 'Error: the bottle of broken is not on the mirror' >&2; exit 1 ;;
esac"#;

struct Fixture {
    _root: tempfile::TempDir,
    home: PathBuf,
    brew: PathBuf,
    machine: Machine,
}

impl Fixture {
    fn scan(&self) -> Report {
        scan(Catalog::builtin(), &self.machine)
    }

    fn set(&self, settings: &Settings) {
        settings.save(&self.machine).unwrap();
    }

    /// The steps of `action` on `tool`, as lines. An update or an uninstall is of the tool's
    /// installation from `source`.
    fn lines(&self, action: Action, tool: &str, source: Option<SourceKind>) -> Vec<String> {
        self.plan(action, tool, source)
            .steps
            .iter()
            .map(Step::line)
            .collect()
    }

    fn plan(&self, action: Action, tool: &str, source: Option<SourceKind>) -> Plan {
        let report = self.scan();
        let found = report.tools.iter().find(|found| found.id == tool);
        let instance = source.map(|source| {
            let mut instances = found.unwrap().instances.iter();
            instances
                .position(|instance| instance.source == source)
                .unwrap()
        });
        let request = Request {
            action,
            tool: tool.to_string(),
            instance,
            path: None,
            recipe: None,
        };
        plan(Catalog::builtin(), &self.machine, &report, &request).unwrap()
    }
}

/// A Mac with Homebrew and ripgrep from it, uv and rustup from their scripts, bacon from cargo,
/// pre-commit from uv, and Node.js from a version manager, with npm beside it.
fn fixture() -> Fixture {
    let root = tempfile::tempdir().unwrap();
    let base = root.path().canonicalize().unwrap();
    let (home, brew) = (base.join("home"), base.join("brew"));
    script(&brew.join("bin/brew"), BREW);
    formula(&brew, "ripgrep", "15.1.0", &["rg"], true);
    let tool = |path: PathBuf, version: &str| script(&path, &format!("echo '{version}'"));
    tool(home.join(".local/bin/uv"), "uv 0.13.13 (abc 2026-12-01)");
    tool(home.join(".local/bin/uvx"), "uvx 0.13.13 (abc 2026-12-01)");
    tool(
        home.join(".cargo/bin/rustup"),
        "rustup 1.29.3 (e4f3ad6f8 2026-10-28)",
    );
    tool(home.join(".cargo/bin/cargo"), "cargo 1.100.1");
    tool(home.join(".cargo/bin/bacon"), "bacon 3.20.1");
    write(
        &home.join(".cargo/.crates2.json"),
        r#"{"installs": {"bacon 3.20.1 (registry+https://github.com/rust-lang/crates.io-index)": {"bins": ["bacon"]}}}"#,
    );
    tool(
        home.join(".nvm/versions/node/v26.14.0/bin/node"),
        "v26.14.0",
    );
    link(
        &home.join(".nvm/versions/node/v26.14.0/bin/node"),
        &home.join(".local/bin/node"),
    );
    tool(base.join("system/npm"), "{}");
    uv_tool(&home, "pre-commit", "4.5.0", "");
    let env = [("HOME", &home), ("HOMEBREW_PREFIX", &brew)];
    let machine = Machine {
        platform: Platform::Macos,
        arch: Arch::Arm64,
        home: home.clone(),
        path: vec![
            home.join(".local/bin"),
            home.join(".cargo/bin"),
            brew.join("bin"),
            base.join("system"),
        ],
        pathext: Vec::new(),
        env: env
            .iter()
            .map(|(name, value)| (name.to_string(), value.display().to_string()))
            .collect(),
    };
    Fixture {
        _root: root,
        home,
        brew,
        machine,
    }
}

/// A tool as `uv tool install` leaves it. `options` is what uv adds to its receipt for the
/// options the tool was installed with.
fn uv_tool(home: &Path, name: &str, version: &str, options: &str) {
    let tool = home.join(".local/share/uv/tools").join(name);
    let packages = tool.join("lib/python3.13/site-packages");
    let dist = format!("{}-{version}.dist-info", name.replace('-', "_"));
    std::fs::create_dir_all(packages.join(dist)).unwrap();
    write(
        &tool.join("uv-receipt.toml"),
        &format!(
            "[tool]\nrequirements = [{{ name = \"{name}\" }}]\nentrypoints = [{{ name = \"{name}\", install-path = \"x\", from = \"{name}\" }}]\n{options}"
        ),
    );
    script(
        &tool.join("bin").join(name),
        &format!("echo '{name} {version}'"),
    );
    let command = home.join(".local/bin").join(name);
    let _ = std::fs::remove_file(&command);
    link(&tool.join("bin").join(name), &command);
}

fn mirrors_on() -> Settings {
    Settings {
        mirrors: Mirrors {
            on: true,
            ..Mirrors::default()
        },
        ..Settings::default()
    }
}

#[test]
fn settings_are_one_file_that_keeps_what_it_does_not_know() {
    let fixture = fixture();
    let machine = &fixture.machine;
    let file = fixture.home.join(".local/share/toolup/settings.json");
    assert_eq!(Settings::file(machine), file);
    // A first start: no file, no proxy, no mirror, and the question about mirrors not asked.
    let first = Settings::load(machine);
    assert_eq!(first, Settings::default());
    assert!(!first.mirrors.on && !first.mirrors.asked && first.proxy.is_empty());
    assert!(first.mirrors.npm && first.mirrors.homebrew && first.mirrors.cargo && first.mirrors.uv);

    // A newer version wrote a key this one does not know.
    write(&file, r#"{"path_declined": true, "theme": "dark"}"#);
    let mut settings = Settings::load(machine);
    assert!(settings.path_declined);
    settings.proxy = "http://127.0.0.1:7890".to_string();
    settings.mirrors.on = true;
    settings.mirrors.cargo = false;
    settings.save(machine).unwrap();
    assert_eq!(Settings::load(machine), settings);
    let kept: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(kept["theme"], "dark");
    assert_eq!(kept["proxy"], "http://127.0.0.1:7890");
    assert_eq!(kept["mirrors"]["cargo"], false);
    // A proxy may carry a password: the file is the user's alone, though it was not before.
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);

    // A file no one can read as settings does not stop the app.
    write(&file, "not json");
    assert_eq!(Settings::load(machine), Settings::default());
}

#[test]
fn the_language_and_the_appearance_follow_the_system_until_the_user_picks_one() {
    let fixture = fixture();
    let machine = &fixture.machine;
    let file = Settings::file(machine);
    let first = Settings::load(machine);
    assert_eq!(
        (first.language, first.appearance),
        (Language::System, Appearance::System)
    );

    let picked = Settings {
        language: Language::Zh,
        appearance: Appearance::Dark,
        ..first
    };
    picked.save(machine).unwrap();
    let kept: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(
        (&kept["language"], &kept["appearance"]),
        (&"zh".into(), &"dark".into())
    );
    assert_eq!(Settings::load(machine), picked);

    // A newer version offers a language or an appearance this one does not know: that one reads
    // as the system's, and the other settings stay.
    write(
        &file,
        r#"{"proxy": "http://127.0.0.1:7890", "language": "ja", "appearance": {"contrast": "high"}}"#,
    );
    let read = Settings::load(machine);
    assert_eq!(
        (read.proxy.as_str(), read.language, read.appearance),
        (
            "http://127.0.0.1:7890",
            Language::System,
            Appearance::System
        )
    );
}

#[test]
fn a_command_that_installs_names_the_mirror_it_installs_from() {
    let fixture = fixture();
    use Action::{Install, Uninstall, Update};
    use SourceKind::{Cargo, Homebrew};
    // Without the preset, the commands are the package managers' own.
    assert_eq!(fixture.lines(Install, "fd", None), ["brew install fd"]);
    assert_eq!(
        fixture.lines(Install, "gemini-cli", None),
        ["npm install -g @google/gemini-cli"]
    );
    assert_eq!(
        fixture.lines(Update, "bacon", Some(Cargo)),
        ["cargo install --locked bacon"]
    );

    fixture.set(&mirrors_on());
    assert_eq!(
        fixture.lines(Install, "fd", None),
        [format!(
            "HOMEBREW_API_DOMAIN={TUNA_BREW}/api HOMEBREW_BOTTLE_DOMAIN={TUNA_BREW} brew install fd"
        )]
    );
    assert_eq!(
        fixture.lines(Update, "ripgrep", Some(Homebrew)),
        [format!(
            "HOMEBREW_API_DOMAIN={TUNA_BREW}/api HOMEBREW_BOTTLE_DOMAIN={TUNA_BREW} brew upgrade ripgrep"
        )]
    );
    assert_eq!(
        fixture.lines(Install, "gemini-cli", None),
        ["npm install -g --registry=https://registry.npmmirror.com @google/gemini-cli"]
    );
    assert_eq!(
        fixture.lines(Update, "bacon", Some(Cargo)),
        [
            "cargo install --config 'source.crates-io.replace-with=\"toolup-mirror\"' --config \
             'source.toolup-mirror.registry=\"sparse+https://rsproxy.cn/index/\"' --locked bacon"
        ]
    );
    // An uninstall downloads nothing.
    assert_eq!(
        fixture.lines(Uninstall, "ripgrep", Some(Homebrew)),
        ["brew uninstall ripgrep"]
    );
    assert_eq!(
        fixture.lines(Uninstall, "bacon", Some(Cargo)),
        ["cargo uninstall bacon"]
    );
    // An official script and an official binary come from the maker's own address.
    let script = fixture.lines(Update, "uv", Some(SourceKind::Script));
    assert!(!script.join(" ").contains("mirror"), "{script:?}");

    // One registry goes back to the official one, and the others keep their mirror.
    let mut settings = mirrors_on();
    settings.mirrors.cargo = false;
    fixture.set(&settings);
    assert_eq!(
        fixture.lines(Update, "bacon", Some(Cargo)),
        ["cargo install --locked bacon"]
    );
    assert!(fixture.lines(Install, "fd", None)[0].starts_with("HOMEBREW_API_DOMAIN="));
}

#[test]
fn a_uv_tool_installs_from_the_index_uv_keeps_for_it() {
    let fixture = fixture();
    use SourceKind::Uv;
    let upgrade = || fixture.lines(Action::Update, "pre-commit", Some(Uv));
    let index = |url: &str| {
        let options = format!(
            "\n[tool.options]\nindex = [{{ url = \"{url}\", explicit = false, default = true }}, \
             {{ url = \"https://older.example/simple\", default = true }}]\n"
        );
        uv_tool(&fixture.home, "pre-commit", "4.5.0", &options);
    };
    const MIRROR: &str = "https://pypi.tuna.tsinghua.edu.cn/simple";
    assert_eq!(
        upgrade(),
        ["uv tool upgrade --managed-python --python 3 pre-commit"]
    );

    fixture.set(&mirrors_on());
    assert_eq!(
        upgrade(),
        [format!(
            "uv tool upgrade --managed-python --python 3 --default-index {MIRROR} pre-commit"
        )]
    );
    // uv wrote the mirror into the tool's record: it needs no telling again.
    index(MIRROR);
    assert_eq!(
        upgrade(),
        ["uv tool upgrade --managed-python --python 3 pre-commit"]
    );

    // With the mirror off again, the record would keep the tool on the mirror.
    fixture.set(&Settings::default());
    assert_eq!(
        upgrade(),
        [
            "uv tool upgrade --managed-python --python 3 --default-index https://pypi.org/simple pre-commit"
        ]
    );
    // An index the user chose stays, with the mirror on or off.
    index("https://pypi.corp.example/simple");
    assert_eq!(
        upgrade(),
        ["uv tool upgrade --managed-python --python 3 pre-commit"]
    );
    fixture.set(&mirrors_on());
    assert_eq!(
        upgrade(),
        ["uv tool upgrade --managed-python --python 3 pre-commit"]
    );
}

/// A network that answers from a table.
struct Pages(&'static [(&'static str, &'static str)]);

impl Web for Pages {
    fn landing(&self, url: &str) -> Result<String, String> {
        self.text(url)
    }

    fn text(&self, url: &str) -> Result<String, String> {
        let page = self.0.iter().find(|(address, _)| *address == url);
        page.map(|(_, text)| text.to_string())
            .ok_or_else(|| format!("no page at {url}"))
    }
}

#[test]
fn the_update_check_asks_the_mirror_an_update_installs_from() {
    let fixture = fixture();
    let (catalog, machine) = (Catalog::builtin(), &fixture.machine);
    // The mirrors are behind: the official registries have newer versions.
    const WEB: Pages = Pages(&[
        (
            "https://github.com/Homebrew/brew/releases/latest",
            "https://github.com/Homebrew/brew/releases/tag/7.0.21",
        ),
        (
            "https://index.crates.io/ba/co/bacon",
            r#"{"name":"bacon","vers":"3.22.0","yanked":false}"#,
        ),
        (
            "https://rsproxy.cn/index/ba/co/bacon",
            r#"{"name":"bacon","vers":"3.21.0","yanked":false}"#,
        ),
        (
            "https://pypi.org/pypi/pre-commit/json",
            r#"{"info": {"version": "4.7.0"}}"#,
        ),
        (
            "https://pypi.tuna.tsinghua.edu.cn/pypi/pre-commit/json",
            r#"{"info": {"version": "4.6.0"}}"#,
        ),
        (
            "https://github.com/astral-sh/uv/releases/latest",
            "https://github.com/astral-sh/uv/releases/tag/0.13.13",
        ),
        (
            "https://static.rust-lang.org/rustup/release-stable.toml",
            "schema-version = '1'\nversion = '1.29.3'\n",
        ),
    ]);
    let latest = |tool: &str| {
        let report = latest::check(fixture.scan(), catalog, machine, &WEB);
        assert_eq!(report.problems, Vec::<String>::new());
        let found = report.tools.into_iter().find(|found| found.id == tool);
        found.unwrap().instances[0].latest.clone().unwrap()
    };
    assert_eq!(latest("bacon"), "3.22.0");
    assert_eq!(latest("pre-commit"), "4.7.0");
    assert_eq!(latest("ripgrep"), "16.0.0");
    let env = fixture.brew.join("env");
    assert_eq!(std::fs::read_to_string(&env).unwrap_or_default(), "");

    let mut settings = mirrors_on();
    settings.proxy = "http://proxy.corp.example:3128".to_string();
    fixture.set(&settings);
    assert_eq!(latest("bacon"), "3.21.0");
    assert_eq!(latest("pre-commit"), "4.6.0");
    // Homebrew answers for its own formulae, from the mirror and through the proxy.
    let told = std::fs::read_to_string(&env).unwrap();
    assert!(
        told.contains(&format!("HOMEBREW_API_DOMAIN={TUNA_BREW}/api\n")),
        "{told}"
    );
    assert!(
        told.contains("HTTPS_PROXY=http://proxy.corp.example:3128\n"),
        "{told}"
    );
    assert!(
        told.contains("https_proxy=http://proxy.corp.example:3128\n"),
        "{told}"
    );

    // A registry the user left out of the preset is asked at its official address.
    settings.mirrors.cargo = false;
    fixture.set(&settings);
    assert_eq!(latest("bacon"), "3.22.0");
    assert_eq!(latest("pre-commit"), "4.6.0");
}

fn run(fixture: &Fixture, plan: &Plan) -> (tasks::Outcome, Vec<String>) {
    let mut output = Vec::new();
    let outcome = tasks::run(
        plan,
        Catalog::builtin(),
        &fixture.machine,
        &Pages(&[]),
        &AtomicBool::new(false),
        &mut |line| output.push(line),
    );
    (outcome, output)
}

#[test]
fn a_command_runs_with_the_proxy_and_the_mirror_of_its_step() {
    let fixture = fixture();
    let mut settings = mirrors_on();
    settings.proxy = "http://ada:secret@proxy.corp.example:3128".to_string();
    fixture.set(&settings);

    let install = fixture.plan(Action::Install, "fd", None);
    // The plan names the proxy, without the login.
    assert_eq!(
        install.proxy.as_deref(),
        Some("http://proxy.corp.example:3128")
    );
    assert!(!serde_json::to_string(&install).unwrap().contains("secret"));
    let (outcome, output) = run(&fixture, &install);
    assert_eq!(outcome.status, Status::Succeeded, "{outcome:?} {output:?}");
    assert_eq!(
        output[0],
        "through the proxy http://proxy.corp.example:3128"
    );
    assert!(
        output[1].starts_with("$ HOMEBREW_API_DOMAIN="),
        "{output:?}"
    );
    assert!(!output.join("\n").contains("secret"), "{output:?}");

    // The command itself gets the proxy with its login, under every name a tool reads.
    let told = std::fs::read_to_string(fixture.brew.join("env")).unwrap();
    let mut expected: Vec<String> = PROXY_VARS
        .iter()
        .map(|name| format!("{name}=http://ada:secret@proxy.corp.example:3128"))
        .collect();
    expected.push(format!("HOMEBREW_API_DOMAIN={TUNA_BREW}/api"));
    expected.push(format!("HOMEBREW_BOTTLE_DOMAIN={TUNA_BREW}"));
    expected.sort();
    let mut lines: Vec<&str> = told.lines().collect();
    lines.sort();
    assert_eq!(lines, expected);

    // An uninstall has no mirror, and no proxy set means no proxy variable of Toolup's.
    fixture.set(&Settings::default());
    std::fs::remove_file(fixture.brew.join("env")).unwrap();
    let uninstall = fixture.plan(Action::Uninstall, "ripgrep", Some(SourceKind::Homebrew));
    assert_eq!(uninstall.proxy, None);
    let (outcome, output) = run(&fixture, &uninstall);
    assert_eq!(outcome.status, Status::Succeeded, "{outcome:?}");
    assert_eq!(output, ["$ brew uninstall ripgrep"]);
    assert_eq!(
        std::fs::read_to_string(fixture.brew.join("env")).unwrap(),
        ""
    );
}

#[test]
fn a_failed_command_says_that_it_used_a_mirror() {
    let fixture = fixture();
    fixture.set(&mirrors_on());
    let mut broken = fixture.plan(Action::Install, "fd", None);
    let Step::Run { args, .. } = &mut broken.steps[0] else {
        panic!("{broken:?}");
    };
    *args = vec!["install".to_string(), "broken".to_string()];
    let (outcome, output) = run(&fixture, &broken);
    assert_eq!(outcome.status, Status::Failed);
    assert!(output.contains(&"Error: the bottle of broken is not on the mirror".to_string()));
    let message = outcome.message.unwrap();
    assert!(message.contains("brew install broken` ended with exit status: 1. It used the mirror"));
    assert!(message.contains(TUNA_BREW), "{message}");
    assert!(
        message.ends_with("the settings can leave this mirror out."),
        "{message}"
    );
}

/// A proxy on this machine that serves one request: it notes how the request began, and
/// answers `body` to what comes through the tunnel.
fn proxy(body: &'static str) -> (u16, std::thread::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let served = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let head = |reader: &mut BufReader<_>| {
            let mut first = String::new();
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap() > 2 {
                if first.is_empty() {
                    first = line.trim().to_string();
                }
                line.clear();
            }
            first
        };
        let asked = head(&mut reader);
        let mut stream = stream;
        if asked.starts_with("CONNECT ") {
            stream
                .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
                .unwrap();
            head(&mut reader);
        }
        let answer = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(answer.as_bytes()).unwrap();
        asked
    });
    (port, served)
}

#[cfg(feature = "http")]
#[test]
fn toolups_own_requests_go_through_the_proxy() {
    let mut fixture = fixture();
    // The name resolves nowhere: only a proxy can answer for it.
    const PAGE: &str = "http://releases.toolup.test/latest";

    // The proxy the user set in Toolup.
    let (port, served) = proxy("16.0.0");
    fixture.set(&Settings {
        proxy: format!("http://127.0.0.1:{port}"),
        ..Settings::default()
    });
    assert_eq!(latest::web(&fixture.machine).text(PAGE).unwrap(), "16.0.0");
    assert_eq!(
        served.join().unwrap(),
        "CONNECT releases.toolup.test:80 HTTP/1.1"
    );

    // Without one, the proxy the environment names for HTTPS.
    fixture.set(&Settings::default());
    let (port, served) = proxy("16.0.1");
    let env = &mut fixture.machine.env;
    env.insert(
        "https_proxy".to_string(),
        format!("http://127.0.0.1:{port}"),
    );
    assert_eq!(latest::web(&fixture.machine).text(PAGE).unwrap(), "16.0.1");
    assert!(
        served
            .join()
            .unwrap()
            .starts_with("CONNECT releases.toolup.test:80")
    );

    // A host that NO_PROXY lists is reached directly: nothing listens at this address.
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let nowhere = format!("http://127.0.0.1:{}/", closed.local_addr().unwrap().port());
    drop(closed);
    let (port, _served) = proxy("through the proxy");
    let env = &mut fixture.machine.env;
    env.insert(
        "https_proxy".to_string(),
        format!("http://127.0.0.1:{port}"),
    );
    env.insert("NO_PROXY".to_string(), "localhost, 127.0.0.1".to_string());
    assert!(latest::web(&fixture.machine).text(&nowhere).is_err());
}

#[test]
fn the_settings_page_adds_the_line_for_path_and_takes_it_out_again() {
    let mut fixture = fixture();
    // The bin directory is not on PATH, and the user's shell is zsh.
    fixture.machine.path.remove(0);
    let env = &mut fixture.machine.env;
    env.insert("SHELL".to_string(), "/bin/zsh".to_string());
    let machine = &fixture.machine;
    let rc = fixture.home.join(".zshrc");
    const MINE: &str = "alias ll='ls -l'\nexport EDITOR=vim\n";
    const LINE: &str = "export PATH=\"$HOME/.local/bin:$PATH\"";
    write(&rc, MINE);

    let state = shell::state(machine);
    assert_eq!(state.dir, fixture.home.join(".local/bin"));
    assert_eq!(state.file.as_deref(), Some(rc.as_path()));
    assert_eq!(state.line.as_deref(), Some(LINE));
    assert!(!state.on_path && !state.added && !state.ours);

    assert_eq!(shell::set(machine, true), Ok(true));
    let state = shell::state(machine);
    assert!(state.added && state.ours && !state.on_path);
    assert!(
        std::fs::read_to_string(&rc)
            .unwrap()
            .ends_with(&format!("{LINE}\n"))
    );
    // The file has the line: there is nothing to add, and no plan offers it again.
    assert_eq!(shell::set(machine, true), Ok(false));
    assert_eq!(shell::offer(machine), None);

    // Taking it out leaves the file as the user had it, and is the user's no to the next offer.
    assert_eq!(shell::set(machine, false), Ok(true));
    assert_eq!(std::fs::read_to_string(&rc).unwrap(), MINE);
    assert!(Settings::load(machine).path_declined);
    assert_eq!(shell::offer(machine).map(|offer| offer.add), Some(false));
    assert_eq!(shell::set(machine, false), Ok(false));
    // Adding it again is a yes.
    assert_eq!(shell::set(machine, true), Ok(true));
    assert!(!Settings::load(machine).path_declined);

    // What the user wrote after the line stays, in its place.
    let with_more = format!("{}export LANG=C\n", std::fs::read_to_string(&rc).unwrap());
    write(&rc, &with_more);
    assert_eq!(shell::set(machine, false), Ok(true));
    assert_eq!(
        std::fs::read_to_string(&rc).unwrap(),
        format!("{MINE}export LANG=C\n")
    );

    // A line the user wrote themselves is not Toolup's to take out.
    write(&rc, &format!("{MINE}{LINE}\n"));
    let state = shell::state(machine);
    assert!(state.added && !state.ours);
    assert_eq!(shell::set(machine, false), Ok(false));
    assert_eq!(
        std::fs::read_to_string(&rc).unwrap(),
        format!("{MINE}{LINE}\n")
    );
}

#[test]
fn taking_the_line_out_keeps_a_link_and_removes_a_file_of_toolups_own() {
    use std::os::unix::fs::PermissionsExt;
    let mut fixture = fixture();
    fixture.machine.path.remove(0);
    let env = &mut fixture.machine.env;
    env.insert("SHELL".to_string(), "/bin/zsh".to_string());
    // The user keeps the file in a directory of their own, and links it into the home directory.
    let (kept, rc) = (
        fixture.home.join("dotfiles/zshrc"),
        fixture.home.join(".zshrc"),
    );
    write(&kept, "alias ll='ls -l'");
    std::fs::set_permissions(&kept, std::fs::Permissions::from_mode(0o600)).unwrap();
    link(&kept, &rc);
    assert_eq!(shell::set(&fixture.machine, true), Ok(true));
    assert_eq!(shell::set(&fixture.machine, false), Ok(true));
    assert!(std::fs::symlink_metadata(&rc).unwrap().is_symlink());
    // The file had no line end. The one Toolup wrote before its comment stays.
    assert_eq!(
        std::fs::read_to_string(&kept).unwrap(),
        "alias ll='ls -l'\n"
    );
    let mode = std::fs::metadata(&kept).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let left: Vec<_> = std::fs::read_dir(kept.parent().unwrap()).unwrap().collect();
    assert_eq!(left.len(), 1, "{left:?}");

    // fish reads every file of a directory, and Toolup's line is in a file of its own.
    let env = &mut fixture.machine.env;
    env.insert("SHELL".to_string(), "/opt/homebrew/bin/fish".to_string());
    let own = fixture.home.join(".config/fish/conf.d/toolup.fish");
    assert_eq!(shell::set(&fixture.machine, true), Ok(true));
    assert!(own.is_file());
    assert_eq!(shell::set(&fixture.machine, false), Ok(true));
    assert!(!own.exists());

    // A shell Toolup does not know has no file to change.
    let env = &mut fixture.machine.env;
    env.insert("SHELL".to_string(), "/bin/tcsh".to_string());
    let state = shell::state(&fixture.machine);
    assert_eq!((state.file, state.line), (None, None));
    assert!(shell::set(&fixture.machine, true).is_err());
}
