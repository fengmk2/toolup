//! The user's list of tools: reading it, fetching it, comparing it with a machine built in a
//! temporary directory, installing what it names, and writing a first one. Nothing here installs
//! software or reaches the network.
#![cfg(unix)]

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use common::{executable, formula, link, script, write};
use toolup_core::delivery::Ask;
use toolup_core::latest::Web;
use toolup_core::machine::Arch;
use toolup_core::manifest::keep::{self, Outcome, Refused};
use toolup_core::manifest::{self, Compared, Entry, Formulae, Manifest, State, Unreadable, Why};
use toolup_core::settings::{Mirrors, OwnList};
use toolup_core::tasks::{self, Action, Plan, Refusal, Request, Step};
use toolup_core::{Catalog, Machine, Platform, Report, Settings, SourceKind, scan};

struct Fixture {
    _root: tempfile::TempDir,
    home: PathBuf,
    brew: PathBuf,
    machine: Machine,
}

/// A machine with nothing on it. Homebrew's prefix is a directory of the fixture.
fn bare(platform: Platform) -> Fixture {
    let root = tempfile::tempdir().unwrap();
    let base = root.path().canonicalize().unwrap();
    let (home, brew) = (base.join("home"), base.join("brew"));
    let machine = Machine {
        platform,
        arch: Arch::Arm64,
        home: home.clone(),
        path: vec![
            home.join(".local/bin"),
            home.join(".cargo/bin"),
            brew.join("bin"),
        ],
        pathext: Vec::new(),
        env: BTreeMap::from([("HOMEBREW_PREFIX".to_string(), brew.display().to_string())]),
    };
    Fixture {
        _root: root,
        home,
        brew,
        machine,
    }
}

/// A Mac with Homebrew, which has wget (that brought libidn2 in), ripgrep and tree. `brew info`
/// knows `golang` as an alias of `go`, `python3` as one of `python@3.15`, and refuses a call with
/// a name it does not know.
fn mac() -> Fixture {
    let fixture = bare(Platform::Macos);
    let brew = &fixture.brew;
    formula(brew, "wget", "1.25.0", &["wget"], true);
    formula(brew, "libidn2", "2.3.8", &["idn2"], false);
    formula(brew, "ripgrep", "15.1.0", &["rg"], true);
    formula(brew, "tree", "2.2.1", &["tree"], true);
    for name in ["wget", "tree"] {
        let version = if name == "wget" { "1.25.0" } else { "2.2.1" };
        write(
            &brew.join(format!("Cellar/{name}/{version}/INSTALL_RECEIPT.json")),
            r#"{"installed_on_request": true, "source": {"tap": "homebrew/core"}}"#,
        );
    }
    script(
        &brew.join("bin/brew"),
        r#"echo "$*" >> "${0%/*}/../asked"
[ "$1" = --version ] && { echo "Homebrew 7.0.21"; exit; }
[ "$1" = info ] || exit 1
shift 3
out=
for name; do
  case "$name" in
    golang | go) one='{"name": "go", "aliases": ["golang"], "oldnames": [], "tap": "homebrew/core"}' ;;
    python3) one='{"name": "python@3.15", "aliases": ["python3"], "oldnames": [], "tap": "homebrew/core"}' ;;
    jid) one='{"name": "jid", "aliases": [], "oldnames": [], "tap": "homebrew/core"}' ;;
    theirs) one='{"name": "theirs", "aliases": [], "oldnames": [], "tap": "friend/tap"}' ;;
    *) echo "Error: No available formula with the name \"$name\"." >&2; exit 1 ;;
  esac
  out="$out${out:+,}$one"
done
echo "{\"formulae\": [$out], \"casks\": []}""#,
    );
    fixture
}

impl Fixture {
    fn scan(&self) -> Report {
        scan(Catalog::builtin(), &self.machine)
    }

    fn compare(&self, list: &str) -> Compared {
        self.compare_with(list, &self.scan())
    }

    fn compare_with(&self, list: &str, report: &Report) -> Compared {
        let list = parse(list);
        let mut formulae = Formulae::default();
        formulae.ask(&list, report, &self.machine);
        let added = BTreeMap::new();
        let catalog = Catalog::builtin();
        manifest::compare(&list, &formulae, &added, catalog, &self.machine, report)
    }

    /// Puts `list` into a file and sets it as the user's list.
    fn set_file(&self, list: &str) -> PathBuf {
        let file = self.home.join("dotfiles/toolup.toml");
        write(&file, list);
        self.set("~/dotfiles/toolup.toml", true);
        file
    }

    fn set(&self, source: &str, auto: bool) {
        let mut settings = Settings::load(&self.machine);
        settings.list = OwnList {
            source: source.to_string(),
            auto,
        };
        settings.save(&self.machine).unwrap();
    }

    fn install(&self, report: &Report, id: &str) -> Result<Plan, Refusal> {
        let request = Request {
            action: Action::Install,
            tool: id.to_string(),
            instance: None,
            path: None,
            recipe: None,
        };
        tasks::plan(Catalog::builtin(), &self.machine, report, &request)
    }
}

fn parse(text: &str) -> Manifest {
    Manifest::parse(&format!("format = 1\n{text}")).unwrap()
}

fn lines(plan: Result<Plan, Refusal>) -> Vec<String> {
    plan.unwrap().steps.iter().map(Step::line).collect()
}

fn state<'a>(compared: &'a Compared, id: &str) -> &'a State {
    let ids: Vec<&str> = compared.rows.iter().map(|row| row.id.as_str()).collect();
    let row = compared.rows.iter().find(|row| row.id == id);
    &row.unwrap_or_else(|| panic!("no row {id}, only {ids:?}"))
        .state
}

fn missing(after: &[&str]) -> State {
    State::Missing {
        after: after.iter().map(|id| id.to_string()).collect(),
    }
}

fn faults(list: &Manifest) -> Vec<(&str, Why)> {
    let faults = list.faults.iter();
    faults
        .map(|fault| (fault.entry.as_str(), fault.why))
        .collect()
}

// Reading.

#[test]
fn a_list_names_tools_and_packages() {
    let list = Manifest::parse(
        r#"
        format = 1
        name = " My machines "
        tools = ["gh", "ripgrep", "gh"]
        [packages]
        homebrew = ["python@3.15", "gtk+3"]
        npm = ["@biomejs/biome", "bignumber.js", "JSONStream"]
        cargo = ["cargo-nextest"]
        uv = ["zope.interface"]
        "#,
    )
    .unwrap();
    assert_eq!(list.name.as_deref(), Some("My machines"));
    assert_eq!(list.faults, []);
    let ids: Vec<String> = list.entries.iter().map(Entry::id).collect();
    // The tools come first, then the packages.
    assert!(ids[..2].iter().all(|id| !id.contains(':')), "{ids:?}");
    let mut sorted = ids.clone();
    sorted.sort();
    assert_eq!(
        sorted,
        [
            "cargo:cargo-nextest",
            "gh",
            "homebrew:gtk+3",
            "homebrew:python@3.15",
            "npm:@biomejs/biome",
            "npm:JSONStream",
            "npm:bignumber.js",
            "ripgrep",
            "uv:zope.interface",
        ]
    );
    assert!(list.names("npm:@biomejs/biome") && !list.names("npm:biome"));
}

#[test]
fn a_name_that_a_package_manager_reads_as_something_else_is_refused() {
    let refused = |key: &str, names: &[&str]| {
        for name in names {
            let list = parse(&format!("[packages]\n{key} = [\"{name}\", \"fine\"]"));
            assert_eq!(faults(&list), [(*name, Why::BadName)], "{key} {name}");
            assert_eq!(list.entries.len(), 1, "{key} {name}: the other entry stays");
        }
    };
    let common = ["", "-g", "--registry=x", "../x", "/x", "a b", "a;b", "$(a)"];
    for key in ["homebrew", "npm", "cargo", "uv"] {
        refused(key, &common);
        refused(key, &["https://example.com/x", "~/x", "é"]);
        // A NUL would end the argument early.
        let list = parse(&format!("[packages]\n{key} = [\"a\\u0000b\"]"));
        assert_eq!(faults(&list), [("a\0b", Why::BadName)], "{key}");
    }
    refused(
        "homebrew",
        &[
            "owner/tap/name",
            "Wget",
            "x.rb",
            "x.bottle.tar.gz",
            "x.json",
        ],
    );
    refused(
        "npm",
        &[
            "someone/repo",
            "x@1.2.3",
            "x@npm:y",
            "@scope",
            "@scope/",
            "@/x",
            "@a/b/c",
            "@-a/b",
            "@a/-b",
            "x.tgz",
            "file:x",
            "C:x",
        ],
    );
    refused("cargo", &["serde@1", "a.b", "a/b"]);
    refused(
        "uv",
        &[
            "ruff==0.1",
            "ruff@0.1",
            "ruff[x]",
            "x.whl",
            "x.tar.gz",
            "a/b",
        ],
    );

    let list = parse(r#"tools = ["-x", "Go", "homebrew:go", "go"]"#);
    let bad = |entry| (entry, Why::BadName);
    assert_eq!(faults(&list), [bad("-x"), bad("Go"), bad("homebrew:go")]);
}

#[test]
fn what_this_version_does_not_know_leaves_the_rest() {
    let list = parse(
        r#"
        name = 3
        tools = ["go", 7]
        install = [["sh", "-c", "echo"]]
        [packages]
        winget = ["Git.Git"]
        npm = "typescript"
        uv = ["ruff"]
        "#,
    );
    assert_eq!(list.entries.len(), 2);
    let mut faults = faults(&list);
    faults.sort_by_key(|(entry, _)| *entry);
    assert_eq!(
        faults,
        [
            ("install", Why::UnknownKey),
            ("name", Why::NotAName),
            ("packages.npm", Why::NotAName),
            ("packages.winget", Why::UnknownSource),
            ("tools: 7", Why::NotAName),
        ]
    );
}

#[test]
fn a_file_that_is_no_list_says_why() {
    let why = |text: &str| Manifest::parse(text).unwrap_err();
    assert_eq!(why(""), Unreadable::NoFormat);
    assert_eq!(why("format = 0"), Unreadable::NoFormat);
    assert_eq!(why("format = \"1\""), Unreadable::NoFormat);
    assert_eq!(why("format = 2\nnew = 1"), Unreadable::NeedsNewerApp);
    assert_eq!(why("\n<!DOCTYPE html>"), Unreadable::WebPage);
    assert!(matches!(why("format = "), Unreadable::NotToml(_)));
    let large = format!("format = 1\n#{}", "x".repeat(manifest::SIZE_LIMIT));
    assert_eq!(why(&large), Unreadable::TooLarge);
    let names = |count: usize| {
        let names: Vec<String> = (0..count).map(|n| format!("\"a{n}\"")).collect();
        format!("format = 1\ntools = [{}]", names.join(","))
    };
    assert_eq!(why(&names(manifest::ENTRY_LIMIT + 1)), Unreadable::TooMany);
    assert!(Manifest::parse(&names(manifest::ENTRY_LIMIT)).is_ok());
    assert!(Manifest::parse("\u{feff}format = 1").is_ok());
}

// Comparing.

#[test]
fn a_list_and_a_machine_are_compared() {
    let fixture = mac();
    let compared = fixture.compare(
        r#"
        tools = ["ripgrep", "gh", "codiffx"]
        [packages]
        homebrew = ["wget", "jid"]
        uv = ["ruff"]
        "#,
    );
    assert_eq!(state(&compared, "ripgrep"), &State::Installed);
    assert_eq!(state(&compared, "homebrew:wget"), &State::Installed);
    assert_eq!(state(&compared, "gh"), &missing(&[]));
    assert_eq!(state(&compared, "homebrew:jid"), &missing(&[]));
    assert_eq!(state(&compared, "uv:ruff"), &missing(&["uv"]));
    assert_eq!(compared.faults.len(), 1);
    assert_eq!(compared.faults[0].entry, "codiffx");
    assert_eq!(compared.faults[0].why, Why::UnknownTool);

    // tree is not on the list. libidn2 came with wget, and Homebrew is needed.
    assert_eq!(compared.extra, ["homebrew:tree"]);
    let needed: Vec<(&str, bool, bool, Vec<&str>)> = compared
        .needed
        .iter()
        .map(|need| {
            let by = need.by.iter().map(String::as_str).collect();
            (need.id.as_str(), need.installed, need.installs, by)
        })
        .collect();
    assert_eq!(
        needed,
        [
            (
                "homebrew",
                true,
                false,
                vec!["GitHub CLI", "jid", "ripgrep", "wget"]
            ),
            ("uv", false, true, vec!["ruff"]),
        ]
    );
}

#[test]
fn a_package_that_the_catalog_installs_is_that_tool() {
    let fixture = mac();
    // By the name in its recipe and by Homebrew's alias, and once for all three.
    let compared = fixture.compare(
        r#"
        tools = ["go"]
        [packages]
        homebrew = ["go", "golang", "ripgrep"]
        "#,
    );
    let rows: Vec<(&str, Option<SourceKind>)> = compared
        .rows
        .iter()
        .map(|row| (row.id.as_str(), row.source))
        .collect();
    assert_eq!(rows, [("go", None), ("ripgrep", None)]);
    assert_eq!(state(&compared, "go"), &missing(&[]));
    assert_eq!(state(&compared, "ripgrep"), &State::Installed);
}

#[test]
fn homebrew_is_asked_for_the_names_the_machine_lacks() {
    let fixture = mac();
    formula(
        &fixture.brew,
        "python@3.15",
        "3.15.1",
        &["python3.15"],
        true,
    );
    let list =
        parse("[packages]\nhomebrew = [\"wget\", \"python3\", \"jid\", \"no-such\", \"theirs\"]");
    let report = fixture.scan();
    let asked = || {
        let text = std::fs::read_to_string(fixture.brew.join("asked")).unwrap_or_default();
        let asked = text.lines().filter(|line| line.starts_with("info"));
        asked.map(str::to_string).collect::<Vec<_>>()
    };
    let mut formulae = Formulae::default();
    formulae.ask(&list, &report, &fixture.machine);
    // All at once, then one by one, because one of them made Homebrew refuse. Not wget.
    let mut calls = asked();
    assert_eq!(
        calls.remove(0),
        "info --formula --json=v2 python3 jid no-such theirs"
    );
    calls.sort();
    assert_eq!(
        calls,
        ["jid", "no-such", "python3", "theirs"]
            .map(|name| format!("info --formula --json=v2 {name}"))
    );
    formulae.ask(&list, &report, &fixture.machine);
    assert_eq!(asked().len(), 5, "an answer is not asked for again");

    let none = BTreeMap::new();
    let catalog = Catalog::builtin();
    let compared = manifest::compare(&list, &formulae, &none, catalog, &fixture.machine, &report);
    assert_eq!(state(&compared, "homebrew:python@3.15"), &State::Installed);
    assert_eq!(state(&compared, "homebrew:jid"), &missing(&[]));
    let unknown: Vec<&str> = compared
        .faults
        .iter()
        .filter(|fault| fault.why == Why::UnknownFormula)
        .map(|fault| fault.entry.as_str())
        .collect();
    assert_eq!(unknown, ["no-such", "theirs"]);
    assert_eq!(compared.extra, ["ripgrep", "homebrew:tree"]);
}

#[test]
fn a_package_is_found_under_each_spelling_of_its_name_and_as_a_tool() {
    let fixture = bare(Platform::Linux);
    let home = &fixture.home;
    let environment = home.join(".local/share/uv/tools/zope-testing");
    executable(&environment.join("bin/zope"), "zope");
    let receipt = "[tool]\nrequirements = [{ name = \"zope-testing\" }]\nentrypoints = [{ name = \"zope\" }]\n";
    write(&environment.join("uv-receipt.toml"), receipt);
    executable(&home.join(".cargo/bin/rg"), "ripgrep 15.1.0");
    executable(&home.join(".cargo/bin/sqlx"), "sqlx");
    write(
        &home.join(".cargo/.crates2.json"),
        r#"{"installs": {
            "ripgrep 15.1.0 (registry+https://github.com/rust-lang/crates.io-index)": {"bins": ["rg"]},
            "sqlx-cli 0.8.6 (registry+https://github.com/rust-lang/crates.io-index)": {"bins": ["sqlx"]}
        }}"#,
    );
    let compared =
        fixture.compare("[packages]\ncargo = [\"ripgrep\", \"sqlx_cli\"]\nuv = [\"Zope.Testing\"]");
    for id in ["ripgrep", "cargo:sqlx-cli", "uv:zope-testing"] {
        assert_eq!(state(&compared, id), &State::Installed, "{id}");
    }
    assert_eq!(compared.extra, [""; 0]);
}

#[test]
fn what_no_task_can_install_is_left_to_the_user() {
    // No Homebrew: its installer asks for a password.
    let fixture = bare(Platform::Macos);
    let compared = fixture.compare(
        r#"
        tools = ["homebrew", "gh", "go", "pre-commit"]
        [packages]
        homebrew = ["wget"]
        npm = ["typescript"]
        "#,
    );
    let by_hand = |id: &str| match state(&compared, id) {
        State::ByHand { why } => why.clone(),
        other => panic!("{id}: {other:?}"),
    };
    let homebrew = Refusal::Requires {
        tools: vec!["homebrew".to_string()],
    };
    assert_eq!(by_hand("homebrew"), Refusal::NoRecipe);
    assert_eq!(by_hand("go"), homebrew);
    assert_eq!(by_hand("homebrew:wget"), homebrew);
    // uv and Node.js come by scripts, and then what needs them.
    assert_eq!(state(&compared, "pre-commit"), &missing(&["uv"]));
    assert_eq!(state(&compared, "npm:typescript"), &missing(&["node"]));
    let first: Vec<&str> = compared
        .needed
        .iter()
        .filter(|need| need.installs)
        .map(|need| need.id.as_str())
        .collect();
    assert!(
        first.contains(&"uv") && first.contains(&"node"),
        "{first:?}"
    );
}

#[test]
fn what_does_not_exist_on_the_platform_is_not_missing() {
    let fixture = bare(Platform::Windows);
    let compared = fixture.compare(
        "tools = [\"homebrew\", \"uv\"]\n[packages]\nhomebrew = [\"wget\"]\ncargo = [\"sqlx-cli\"]",
    );
    assert_eq!(state(&compared, "homebrew"), &State::NotHere);
    assert_eq!(state(&compared, "homebrew:wget"), &State::NotHere);
    assert!(matches!(state(&compared, "uv"), State::Missing { .. }));
    // The catalog has no method for rustup on Windows, so a crate needs the user.
    let rustup = Refusal::Requires {
        tools: vec!["rustup".to_string()],
    };
    assert_eq!(
        state(&compared, "cargo:sqlx-cli"),
        &State::ByHand { why: rustup }
    );
}

#[test]
fn a_package_manager_that_did_not_answer_leaves_its_packages_unknown() {
    let fixture = mac();
    let mut report = fixture.scan();
    report.unanswered = vec![SourceKind::Npm];
    let list = "[packages]\nnpm = [\"typescript\"]\nhomebrew = [\"jid\"]";
    let compared = fixture.compare_with(list, &report);
    assert_eq!(state(&compared, "npm:typescript"), &State::Unknown);
    assert_eq!(state(&compared, "homebrew:jid"), &missing(&[]));
}

#[test]
fn what_nobody_chose_and_toolup_itself_are_not_extra() {
    let fixture = mac();
    let brew = &fixture.brew;
    formula(brew, "toolup", "0.8.0", &["toolup"], true);
    // Homebrew's Node.js brings its npm.
    formula(brew, "node", "26.15.0", &["node"], true);
    let modules = brew.join("lib/node_modules");
    executable(&modules.join("npm/bin/npm-cli.js"), "{}");
    write(
        &modules.join("npm/package.json"),
        r#"{"version": "11.21.3"}"#,
    );
    link(&modules.join("npm/bin/npm-cli.js"), &brew.join("bin/npm"));
    let compared = fixture.compare("tools = [\"ripgrep\"]\n[packages]\nhomebrew = [\"wget\"]");
    assert_eq!(compared.extra, ["node", "homebrew:tree"]);
}

// Installing.

#[test]
fn a_package_on_the_list_installs_from_its_source() {
    let fixture = mac();
    executable(&fixture.brew.join("bin/node"), "v26.15.0");
    executable(&fixture.brew.join("bin/npm"), "{}");
    executable(
        &fixture.home.join(".cargo/bin/rustup"),
        "rustup 1.29.3 (e4f3ad6f8 2026-10-28)",
    );
    executable(&fixture.home.join(".cargo/bin/cargo"), "cargo 1.99.0");
    executable(
        &fixture.home.join(".local/bin/uv"),
        "uv 0.9.9 (abc 2026-11-20)",
    );
    fixture.set_file(
        r#"
        format = 1
        [packages]
        homebrew = ["jid", "wget"]
        npm = ["@biomejs/biome"]
        cargo = ["cargo-nextest"]
        uv = ["ruff"]
        "#,
    );
    let report = fixture.scan();
    let run = |id: &str| lines(fixture.install(&report, id));
    assert_eq!(run("homebrew:jid"), ["brew install jid"]);
    assert_eq!(run("npm:@biomejs/biome"), ["npm install -g @biomejs/biome"]);
    assert_eq!(
        run("cargo:cargo-nextest"),
        ["cargo install --locked cargo-nextest"]
    );
    assert_eq!(run("uv:ruff"), ["uv tool install --managed-python ruff"]);

    let plan = fixture.install(&report, "homebrew:jid").unwrap();
    assert_eq!(
        (plan.name.as_str(), plan.source),
        ("jid", SourceKind::Homebrew)
    );
    // A task that failed is asked for once more by the same id.
    let again = tasks::again(&plan, &report).unwrap();
    assert_eq!(
        lines(tasks::plan(
            Catalog::builtin(),
            &fixture.machine,
            &report,
            &again
        )),
        ["brew install jid"]
    );

    assert_eq!(
        fixture.install(&report, "homebrew:wget"),
        Err(Refusal::AlreadyInstalled)
    );

    let mut settings = Settings::load(&fixture.machine);
    settings.mirrors = Mirrors {
        on: true,
        ..Mirrors::default()
    };
    settings.save(&fixture.machine).unwrap();
    assert_eq!(
        run("npm:@biomejs/biome"),
        ["npm install -g --registry=https://registry.npmmirror.com @biomejs/biome"]
    );
    assert!(run("homebrew:jid")[0].starts_with("HOMEBREW_API_DOMAIN="));
}

#[test]
fn a_package_that_the_list_in_force_does_not_name_is_refused() {
    let fixture = mac();
    let report = fixture.scan();
    let refused = |id: &str| {
        assert_eq!(
            fixture.install(&report, id),
            Err(Refusal::NotOnList),
            "{id}"
        );
    };
    refused("homebrew:jid");
    let file = fixture.set_file("format = 1\n[packages]\nhomebrew = [\"jid\", \"a/b/c\"]");
    assert!(fixture.install(&report, "homebrew:jid").is_ok());
    refused("homebrew:tree");
    refused("homebrew:a/b/c");
    refused("npm:jid");
    refused("winget:jid");
    std::fs::remove_file(file).unwrap();
    refused("homebrew:jid");
}

#[test]
fn a_package_waits_for_its_package_manager() {
    let fixture = bare(Platform::Macos);
    fixture.set_file("format = 1\n[packages]\nnpm = [\"typescript\"]");
    let report = fixture.scan();
    assert_eq!(
        fixture.install(&report, "npm:typescript"),
        Err(Refusal::Requires {
            tools: vec!["node".to_string()]
        })
    );
}

#[test]
fn one_question_installs_no_tool_twice() {
    // The install of Node.js brings Vite+ along, and so does pnpm's.
    let fixture = bare(Platform::Macos);
    let round = |list: &str| -> Vec<String> {
        let compared = fixture.compare(list);
        let needed = compared.needed.iter().filter(|need| need.installs);
        let rows = compared.rows.iter();
        let ready = rows.filter(|row| row.state == missing(&[]));
        let first = needed.map(|need| need.id.clone());
        first.chain(ready.map(|row| row.id.clone())).collect()
    };
    assert_eq!(round("tools = [\"node\"]"), ["node"]);
    assert_eq!(round("[packages]\nnpm = [\"typescript\"]"), ["node"]);

    let list = "tools = [\"node\", \"pnpm\"]";
    assert_eq!(round(list), ["node"]);
    assert_eq!(state(&fixture.compare(list), "pnpm"), &missing(&["node"]));

    let list = "tools = [\"pnpm\"]\n[packages]\nnpm = [\"typescript\"]";
    assert_eq!(round(list), ["node"]);

    // A list that names Vite+ has it on its own, and the others after it.
    let list = "tools = [\"node\", \"pnpm\", \"vite-plus\"]\n[packages]\nnpm = [\"typescript\"]";
    assert_eq!(round(list), ["vite-plus"]);
    let compared = fixture.compare(list);
    assert_eq!(state(&compared, "node"), &missing(&["vite-plus"]));
    assert_eq!(state(&compared, "npm:typescript"), &missing(&["node"]));
    let list = "tools = [\"vite-plus\"]\n[packages]\nnpm = [\"typescript\"]";
    assert_eq!(round(list), ["vite-plus"]);
}

// Where the list comes from.

/// A network that answers from a table, and remembers what it was asked.
#[derive(Default)]
struct Pages {
    pages: Mutex<BTreeMap<String, String>>,
    asked: Mutex<Vec<String>>,
}

impl Pages {
    fn put(&self, url: &str, text: &str) {
        let mut pages = self.pages.lock().unwrap();
        pages.insert(url.to_string(), text.to_string());
    }

    fn drop(&self, url: &str) {
        self.pages.lock().unwrap().remove(url);
    }

    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }
}

impl Web for Pages {
    fn landing(&self, url: &str) -> Result<String, String> {
        self.text(url)
    }

    fn text(&self, url: &str) -> Result<String, String> {
        self.asked.lock().unwrap().push(url.to_string());
        let pages = self.pages.lock().unwrap();
        pages
            .get(url)
            .cloned()
            .ok_or_else(|| format!("no page at {url}"))
    }
}

const LINK: &str = "https://example.com/toolup.toml?token=secret";
const NOW: u64 = 1_790_000_000;
const DAY: u64 = 24 * 60 * 60;

#[test]
fn a_link_gives_the_list_and_the_kept_copy_stands_in() {
    let fixture = bare(Platform::Macos);
    let machine = &fixture.machine;
    let web = Pages::default();
    fixture.set(LINK, true);
    let look = |ask, now| keep::refresh(machine, &web, ask, now);
    let tools = || {
        let list = keep::current(machine).list;
        list.map(|list| list.entries.iter().map(Entry::id).collect::<Vec<_>>())
    };

    // No answer and no copy: there is no list, and the page can say why.
    assert!(matches!(
        look(Ask::Start, NOW),
        Outcome::Failed(Unreadable::NoAnswer(_))
    ));
    assert_eq!(tools(), None);
    let status = keep::current(machine).status;
    assert!(!status.in_force && status.link && status.fetched.is_none());
    assert_eq!(status.checked, Some(NOW));
    assert!(matches!(status.problem, Some(Unreadable::NoAnswer(_))));
    assert_eq!(status.shown, "https://example.com/toolup.toml");

    web.put(LINK, "format = 1\nname = \"Mine\"\ntools = [\"gh\"]");
    assert_eq!(look(Ask::Start, NOW + 1), Outcome::Updated);
    assert_eq!(look(Ask::Start, NOW + 2), Outcome::Same);
    assert_eq!(tools().unwrap(), ["gh"]);
    let status = keep::current(machine).status;
    assert_eq!((status.name.as_deref(), status.entries), (Some("Mine"), 1));
    assert_eq!((status.problem, status.fetched), (None, Some(NOW + 2)));
    assert_eq!(keep::current(machine).added, BTreeMap::new());

    // An answer that is no list leaves the copy.
    web.put(LINK, "<html>");
    assert_eq!(
        look(Ask::Manual, NOW + 3),
        Outcome::Failed(Unreadable::WebPage)
    );
    // Also a page larger than a list may be, such as GitHub's of a repository.
    web.put(
        LINK,
        &format!("\n<!DOCTYPE html>{}", " ".repeat(300 * 1024)),
    );
    assert_eq!(
        look(Ask::Manual, NOW + 3),
        Outcome::Failed(Unreadable::WebPage)
    );
    web.drop(LINK);
    assert!(matches!(look(Ask::Manual, NOW + 4), Outcome::Failed(_)));
    assert_eq!(tools().unwrap(), ["gh"]);
    let status = keep::current(machine).status;
    assert_eq!((status.in_force, status.fetched), (true, Some(NOW + 2)));
    assert!(status.problem.is_some());

    // What comes later says since when. What left and came back is new again.
    web.put(LINK, "format = 1\ntools = [\"gh\", \"go\"]");
    assert_eq!(look(Ask::Manual, NOW + 5), Outcome::Updated);
    let added = |at: u64| BTreeMap::from([("go".to_string(), at)]);
    assert_eq!(keep::current(machine).added, added(NOW + 5));
    web.put(LINK, "format = 1\ntools = [\"gh\"]");
    look(Ask::Manual, NOW + 6);
    web.put(LINK, "format = 1\ntools = [\"gh\", \"go\"]");
    look(Ask::Manual, NOW + 7);
    assert_eq!(keep::current(machine).added, added(NOW + 7));

    // Another link starts afresh.
    fixture.set("https://example.com/other.toml", true);
    assert_eq!(tools(), None);
    web.put(
        "https://example.com/other.toml",
        "format = 1\ntools = [\"jq\"]",
    );
    look(Ask::Manual, NOW + 8);
    assert_eq!(tools().unwrap(), ["jq"]);
    assert_eq!(keep::current(machine).added, BTreeMap::new());
}

#[test]
fn a_link_is_asked_at_start_and_once_a_day() {
    let fixture = bare(Platform::Macos);
    let web = Pages::default();
    web.put(LINK, "format = 1");
    let look = |ask, now| keep::refresh(&fixture.machine, &web, ask, now);
    assert_eq!(look(Ask::Manual, NOW), Outcome::Skipped, "there is no list");
    fixture.set(LINK, true);
    assert_eq!(look(Ask::Daily, NOW), Outcome::Updated);
    assert_eq!(look(Ask::Daily, NOW + DAY - 1), Outcome::Skipped);
    assert_eq!(look(Ask::Daily, NOW + DAY), Outcome::Same);
    assert_eq!(look(Ask::Start, NOW + DAY + 1), Outcome::Same);
    fixture.set(LINK, false);
    assert_eq!(look(Ask::Start, NOW + 9 * DAY), Outcome::Skipped);
    assert_eq!(look(Ask::Daily, NOW + 9 * DAY), Outcome::Skipped);
    assert_eq!(look(Ask::Manual, NOW + 9 * DAY), Outcome::Same);
}

#[test]
fn a_page_of_github_leads_to_its_file() {
    let fixture = bare(Platform::Macos);
    let web = Pages::default();
    for (typed, asked) in [
        (
            "https://github.com/me/dotfiles/blob/main/mac/toolup.toml?plain=1#L3",
            "https://raw.githubusercontent.com/me/dotfiles/main/mac/toolup.toml",
        ),
        (
            "https://gist.github.com/me/0123456789abcdef",
            "https://gist.github.com/me/0123456789abcdef/raw",
        ),
        (
            "https://gist.github.com/me/0123456789abcdef/raw/toolup.toml",
            "https://gist.github.com/me/0123456789abcdef/raw/toolup.toml",
        ),
        (
            "https://github.com/me/dotfiles/raw/main/toolup.toml",
            "https://github.com/me/dotfiles/raw/main/toolup.toml",
        ),
        ("HTTPS://example.com/a?b=c", "https://example.com/a?b=c"),
    ] {
        fixture.set(typed, true);
        keep::refresh(&fixture.machine, &web, Ask::Manual, NOW);
        assert_eq!(web.asked(), [asked], "{typed}");
    }
}

#[test]
fn a_file_is_read_each_time() {
    let fixture = bare(Platform::Macos);
    let file = fixture.set_file("format = 1\ntools = [\"gh\"]");
    let web = Pages::default();
    assert_eq!(
        keep::refresh(&fixture.machine, &web, Ask::Manual, NOW),
        Outcome::Skipped
    );
    let current = || keep::current(&fixture.machine);
    assert_eq!(current().list.unwrap().entries.len(), 1);
    assert_eq!(current().status.shown, "~/dotfiles/toolup.toml");
    write(&file, "format = 1\ntools = [\"gh\", \"go\"]");
    assert_eq!(current().list.unwrap().entries.len(), 2);
    assert_eq!(current().added, BTreeMap::new(), "the user edits the file");
    write(&file, "format = 1\ntools = [");
    assert_eq!(current().list, None);
    assert!(matches!(
        current().status.problem,
        Some(Unreadable::NotToml(_))
    ));
    std::fs::remove_file(&file).unwrap();
    assert_eq!(current().list, None);
    assert!(matches!(
        current().status.problem,
        Some(Unreadable::NoAnswer(_))
    ));
}

#[test]
fn an_address_is_a_secure_link_or_a_whole_path() {
    let machine = bare(Platform::Macos).machine;
    let address = |typed: &str| keep::address(typed, &machine);
    assert_eq!(address("  "), Ok(String::new()));
    assert_eq!(address(" ~/a.toml "), Ok("~/a.toml".to_string()));
    assert_eq!(address("/etc/a.toml"), Ok("/etc/a.toml".to_string()));
    assert_eq!(address("https://a.b/c"), Ok("https://a.b/c".to_string()));
    for typed in ["http://a.b/c", "file:///a", "https://", "https://a b"] {
        assert_eq!(address(typed), Err(Refused::NotHttps), "{typed}");
    }
    for typed in ["a.toml", "./a.toml", "example.com/a.toml"] {
        assert_eq!(address(typed), Err(Refused::NotAPath), "{typed}");
    }
    assert_eq!(keep::shown("https://me:pw@a.b/c?t=1#x"), "https://a.b/c");
}

#[test]
fn the_kept_copy_and_the_settings_are_the_users_to_read() {
    use std::os::unix::fs::PermissionsExt;
    let fixture = bare(Platform::Macos);
    let web = Pages::default();
    web.put(LINK, "format = 1");
    fixture.set(LINK, true);
    keep::refresh(&fixture.machine, &web, Ask::Manual, NOW);
    let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o777;
    for file in ["list.toml", "state.json"] {
        assert_eq!(
            mode(&keep::dir(&fixture.machine).join(file)),
            0o600,
            "{file}"
        );
    }
}

// The first list.

#[test]
fn an_export_is_a_list_of_the_machine() {
    let fixture = mac();
    // A formula of somebody's tap, and a crate from a folder.
    formula(&fixture.brew, "hidden", "1.0", &["hidden"], true);
    write(
        &fixture.brew.join("Cellar/hidden/1.0/INSTALL_RECEIPT.json"),
        r#"{"installed_on_request": true, "source": {"tap": "friend/tap"}}"#,
    );
    executable(&fixture.home.join(".cargo/bin/mine"), "mine");
    executable(&fixture.home.join(".cargo/bin/sqlx"), "sqlx");
    write(
        &fixture.home.join(".cargo/.crates2.json"),
        r#"{"installs": {
            "mine 0.1.0 (path+file:///Users/me/secret/mine)": {"bins": ["mine"]},
            "sqlx-cli 0.8.6 (registry+https://github.com/rust-lang/crates.io-index)": {"bins": ["sqlx"]}
        }}"#,
    );
    let report = fixture.scan();
    let text = manifest::export(&report);
    let list = Manifest::parse(&text).unwrap();
    assert_eq!(list.faults, []);
    let ids: Vec<String> = list.entries.iter().map(Entry::id).collect();
    for id in [
        "homebrew",
        "ripgrep",
        "homebrew:wget",
        "homebrew:tree",
        "cargo:sqlx-cli",
    ] {
        assert!(ids.contains(&id.to_string()), "{id} in {ids:?}");
    }
    assert!(!text.contains("libidn2"), "{text}");
    assert!(
        text.contains("#   homebrew:hidden: it comes from a tap"),
        "{text}"
    );
    assert!(
        text.contains("#   cargo:mine: it follows no registry"),
        "{text}"
    );
    assert!(!text.contains("secret") && !text.contains(&*fixture.home.to_string_lossy()));

    // Read back, nothing is missing, and only what the comments name is extra.
    let (list, none) = (text.replace("format = 1\n", ""), [""; 0]);
    let compared = fixture.compare_with(&list, &report);
    let rows = compared.rows.iter();
    let absent = rows.filter(|row| row.state != State::Installed);
    assert_eq!(absent.map(|row| row.id.as_str()).collect::<Vec<_>>(), none);
    assert_eq!(compared.extra, ["homebrew:hidden", "cargo:mine"]);
}

#[test]
fn a_new_file_takes_no_ones_place() {
    let fixture = bare(Platform::Macos);
    let write = |typed: &str| keep::write_new(typed, "format = 1\n", &fixture.machine);
    let file = fixture.home.join("lists/toolup.toml");
    assert_eq!(write("~/lists/toolup.toml"), Ok(file.clone()));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "format = 1\n");
    assert_eq!(write("~/lists/toolup.toml"), Err(Refused::Exists));
    assert_eq!(write("toolup.toml"), Err(Refused::NotAPath));
    assert!(matches!(
        write("~/lists/toolup.toml/x"),
        Err(Refused::NotWritten(_))
    ));
}
