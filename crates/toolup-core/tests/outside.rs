//! What is installed beside the catalog's tools, on a machine built in a temporary directory:
//! packages of Homebrew, npm, cargo and uv that the catalog does not list, and commands of
//! unknown origin. Nothing here installs software or reaches the network.
#![cfg(unix)]

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use common::{executable, formula, link, script, write};
use toolup_core::latest::{self, Web};
use toolup_core::machine::Arch;
use toolup_core::outside::{OtherPackage, Stray};
use toolup_core::rules::{self, Choice, Rule};
use toolup_core::tasks::{self, Action, Plan, Refusal, Request, Step};
use toolup_core::{Catalog, Machine, Platform, Report, SourceKind, scan};

struct Fixture {
    _root: tempfile::TempDir,
    base: PathBuf,
    home: PathBuf,
    brew: PathBuf,
    machine: Machine,
}

impl Fixture {
    fn scan(&self) -> Report {
        scan(Catalog::builtin(), &self.machine)
    }

    /// The commands of unknown origin the scan found in this fixture: the scan also looks in the
    /// real `/usr/local`.
    fn strays(&self) -> Vec<Stray> {
        let mut strays = self.scan().strays;
        strays.retain(|stray| stray.path.starts_with(&self.base));
        strays
    }
}

/// wget and what it needs from Homebrew, typescript and a linked folder from npm, two crates from
/// cargo, and ruff from uv.
fn fixture() -> Fixture {
    let root = tempfile::tempdir().unwrap();
    let base = root.path().canonicalize().unwrap();
    let (home, brew) = (base.join("home"), base.join("brew"));
    let receipt = |name: &str, keg: &str, text: &str| {
        let file = brew.join("Cellar").join(name).join(keg);
        write(&file.join("INSTALL_RECEIPT.json"), text);
    };

    // wget names libidn2, which brings libunistring in. ripgrep is a tool of the catalog.
    formula(&brew, "wget", "1.25.0", &["wget"], true);
    receipt(
        "wget",
        "1.25.0",
        r#"{"installed_on_request": true, "time": 1765000000, "source": {"tap": "homebrew/core"},
            "runtime_dependencies": [
              {"full_name": "libunistring", "declared_directly": false},
              {"full_name": "libidn2", "declared_directly": true}]}"#,
    );
    formula(&brew, "libidn2", "2.3.8", &["idn2"], false);
    receipt(
        "libidn2",
        "2.3.8",
        r#"{"installed_on_request": false, "time": 1764999999,
            "runtime_dependencies": [{"full_name": "libunistring", "declared_directly": true}]}"#,
    );
    formula(&brew, "libunistring", "1.4.1", &[], false);
    formula(&brew, "pcre2", "10.47", &["pcre2-config"], false);
    formula(&brew, "ripgrep", "15.1.0", &["rg"], true);
    receipt(
        "ripgrep",
        "15.1.0",
        r#"{"installed_on_request": true, "runtime_dependencies": [{"full_name": "friend/tap/pcre2", "declared_directly": true}]}"#,
    );
    formula(&brew, "left-over", "1.0", &[], false);

    // npm keeps its packages in the prefix of Homebrew's Node.js.
    let modules = brew.join("lib/node_modules");
    executable(&modules.join("typescript/bin/tsc"), "tsc, not asked");
    link(&modules.join("typescript/bin/tsc"), &brew.join("bin/tsc"));
    executable(&home.join("work/mine/cli.js"), "mine, not asked");
    link(&home.join("work/mine"), &modules.join("mine"));
    link(&modules.join("mine/cli.js"), &brew.join("bin/mine"));
    executable(
        &modules.join("npm/bin/npm-cli.js"),
        &format!(
            r#"{{"dependencies": {{
              "npm": {{"version": "11.21.3"}},
              "mine": {{"version": "1.0.0", "resolved": "file:../../../home/work/mine", "link": true, "path": "{0}/mine", "bin": {{"mine": "cli.js"}}}},
              "typescript": {{"version": "5.9.3", "resolved": "https://registry.npmjs.org/typescript/-/typescript-5.9.3.tgz", "path": "{0}/typescript", "bin": {{"tsc": "./bin/tsc"}}}}
            }}}}"#,
            modules.display()
        ),
    );
    link(&modules.join("npm/bin/npm-cli.js"), &brew.join("bin/npm"));
    link(&modules.join("npm/bin/npx-cli.js"), &brew.join("bin/npx"));
    executable(&modules.join("npm/bin/npx-cli.js"), "npx, not asked");

    // cargo, and what rustup puts beside itself.
    let cargo = home.join(".cargo");
    executable(&cargo.join("bin/sqlx"), "sqlx, not asked");
    executable(&cargo.join("bin/cargo-deny"), "cargo-deny, not asked");
    executable(
        &cargo.join("bin/rustup"),
        "rustup 1.29.3 (e4f3ad6f8 2026-10-28)",
    );
    link(&cargo.join("bin/rustup"), &cargo.join("bin/rustc"));
    executable(&cargo.join("bin/clippy-driver"), "clippy-driver, not asked");
    write(
        &cargo.join(".crates2.json"),
        r#"{"installs": {
            "cargo-deny 0.19.0 (git+https://github.com/EmbarkStudios/cargo-deny#abc)": {"bins": ["cargo-deny"]},
            "sqlx-cli 0.8.6 (registry+https://github.com/rust-lang/crates.io-index)": {"bins": ["sqlx"], "no_default_features": true, "all_features": false, "features": ["postgres", "rustls"]}
        }}"#,
    );

    // uv, by its script, and a tool of uv's.
    executable(&home.join(".local/bin/uv"), "uv 0.9.9 (abc 2026-11-20)");
    executable(&home.join(".local/bin/uvx"), "uvx, not asked");
    let environment = home.join(".local/share/uv/tools/ruff");
    executable(&environment.join("bin/ruff"), "ruff, not asked");
    write(
        &environment.join("uv-receipt.toml"),
        "[tool]\nrequirements = [{ name = \"ruff\" }]\nentrypoints = [{ name = \"ruff\" }]\n",
    );
    write(
        &environment.join("lib/python3.13/site-packages/ruff-0.14.0.dist-info/METADATA"),
        "",
    );
    link(&environment.join("bin/ruff"), &home.join(".local/bin/ruff"));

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
        env: BTreeMap::from([("HOMEBREW_PREFIX".to_string(), brew.display().to_string())]),
    };
    Fixture {
        _root: root,
        base,
        home,
        brew,
        machine,
    }
}

fn other<'a>(report: &'a Report, id: &str) -> &'a OtherPackage {
    let ids: Vec<&str> = report
        .others
        .iter()
        .map(|other| other.id.as_str())
        .collect();
    let found = report.other(id);
    found.unwrap_or_else(|| panic!("the report has no {id}, only {ids:?}"))
}

fn planned(fixture: &Fixture, report: &Report, action: Action, id: &str) -> Result<Plan, Refusal> {
    let request = Request {
        action,
        tool: id.to_string(),
        instance: (action != Action::Install).then_some(0),
        path: None,
        recipe: None,
    };
    tasks::plan(Catalog::builtin(), &fixture.machine, report, &request)
}

fn lines(plan: Result<Plan, Refusal>) -> Vec<String> {
    plan.unwrap().steps.iter().map(Step::line).collect()
}

#[test]
fn a_package_says_where_it_is_when_it_came_and_what_needs_it() {
    let fixture = fixture();
    let report = fixture.scan();
    let ids: Vec<(&str, bool)> = report
        .others
        .iter()
        .map(|other| (other.id.as_str(), other.dependency))
        .collect();
    assert_eq!(
        ids,
        [
            ("homebrew:wget", false),
            ("npm:mine", false),
            ("npm:typescript", false),
            ("cargo:cargo-deny", false),
            ("cargo:sqlx-cli", false),
            ("uv:ruff", false),
            ("homebrew:left-over", true),
            ("homebrew:libidn2", true),
            ("homebrew:libunistring", true),
            ("homebrew:pcre2", true),
        ]
    );

    let wget = other(&report, "homebrew:wget");
    assert_eq!(wget.installed_at, Some(1765000000));
    assert_eq!(wget.instances[0].path, Some(fixture.brew.join("bin/wget")));
    assert!(wget.instances[0].active && wget.instances[0].on_path);
    // What a formula names itself needs the rest: libunistring is libidn2's.
    let needed_by = |id: &str| other(&report, id).needed_by.clone();
    assert_eq!(needed_by("homebrew:libidn2"), ["wget"]);
    assert_eq!(needed_by("homebrew:libunistring"), ["libidn2"]);
    // A tool of the catalog needs pcre2, from a tap.
    assert_eq!(needed_by("homebrew:pcre2"), ["ripgrep"]);
    assert_eq!(needed_by("homebrew:left-over"), [""; 0]);
    // A library has no command: its keg stands for it.
    let library = &other(&report, "homebrew:libunistring").instances[0];
    assert_eq!(library.path, None);
    assert_eq!(
        library.real_path,
        Some(fixture.brew.join("Cellar/libunistring/1.4.1"))
    );

    // The registry's page says what a package is. A linked folder and a formula whose receipt
    // names no tap have none.
    let page = |id: &str| other(&report, id).page.clone();
    let formula = "https://formulae.brew.sh/formula/wget";
    assert_eq!(page("homebrew:wget").as_deref(), Some(formula));
    let package = "https://www.npmjs.com/package/typescript";
    assert_eq!(page("npm:typescript").as_deref(), Some(package));
    assert_eq!(page("npm:mine"), None);
    assert_eq!(page("homebrew:pcre2"), None);

    let at = |id: &str| other(&report, id).instances[0].path.clone();
    assert_eq!(at("npm:typescript"), Some(fixture.brew.join("bin/tsc")));
    let cargo = fixture.home.join(".cargo/bin");
    assert_eq!(at("cargo:sqlx-cli"), Some(cargo.join("sqlx")));
    assert_eq!(at("uv:ruff"), Some(fixture.home.join(".local/bin/ruff")));
    for id in ["npm:typescript", "cargo:sqlx-cli", "uv:ruff"] {
        assert!(other(&report, id).installed_at.is_some(), "{id}");
    }
}

#[test]
fn a_window_started_from_the_dock_finds_the_commands_off_its_path() {
    let mut fixture = fixture();
    fixture.machine.path = vec![fixture.base.join("system")];
    // npm is a script for the first `node` on PATH, which the `sh` of the fixture stands in for.
    let report = fixture.scan();
    let found = |id: &str| {
        let instance = &other(&report, id).instances[0];
        (instance.path.clone(), instance.on_path, instance.active)
    };
    let off = |path: PathBuf| (Some(path), false, false);
    assert_eq!(found("homebrew:wget"), off(fixture.brew.join("bin/wget")));
    assert_eq!(found("npm:typescript"), off(fixture.brew.join("bin/tsc")));
    let home = &fixture.home;
    assert_eq!(found("cargo:sqlx-cli"), off(home.join(".cargo/bin/sqlx")));
    assert_eq!(found("uv:ruff"), off(home.join(".local/bin/ruff")));
}

#[test]
fn a_package_changes_through_the_source_it_came_from() {
    let fixture = fixture();
    let report = fixture.scan();
    let run = |action: Action, id: &str| lines(planned(&fixture, &report, action, id));
    use Action::*;

    assert_eq!(run(Update, "homebrew:wget"), ["brew upgrade wget"]);
    assert_eq!(run(Uninstall, "homebrew:wget"), ["brew uninstall wget"]);
    // In the prefix the package is in, whatever Node.js PATH has by then.
    let prefix = fixture.brew.display();
    assert_eq!(
        run(Update, "npm:typescript"),
        [format!(
            "npm install -g --prefix {prefix} typescript@latest"
        )]
    );
    assert_eq!(
        run(Uninstall, "npm:typescript"),
        [format!("npm uninstall -g --prefix {prefix} typescript")]
    );
    // cargo would build the crate with its default features again, and with the newest versions of
    // what it needs, which cargo-nextest for one refuses.
    assert_eq!(
        run(Update, "cargo:sqlx-cli"),
        ["cargo install --locked --no-default-features --features postgres,rustls sqlx-cli"]
    );
    assert_eq!(
        run(Uninstall, "cargo:sqlx-cli"),
        ["cargo uninstall sqlx-cli"]
    );
    // The environment keeps the Python it has.
    assert_eq!(run(Update, "uv:ruff"), ["uv tool upgrade ruff"]);
    assert_eq!(run(Uninstall, "uv:ruff"), ["uv tool uninstall ruff"]);

    let wget = planned(&fixture, &report, Uninstall, "homebrew:wget").unwrap();
    assert_eq!(
        (wget.tool.as_str(), wget.name.as_str(), wget.source),
        ("homebrew:wget", "wget", SourceKind::Homebrew)
    );
    // The task of the history asks once more for the same package.
    let once_more = tasks::again(&wget, &report).unwrap();
    assert_eq!(once_more.tool, "homebrew:wget");
    assert_eq!(once_more.instance, Some(0));
}

#[test]
fn a_package_that_another_one_needs_stays() {
    let fixture = fixture();
    let report = fixture.scan();
    let uninstall = |id: &str| planned(&fixture, &report, Action::Uninstall, id);
    assert_eq!(
        uninstall("homebrew:libidn2"),
        Err(Refusal::NeededBy {
            packages: vec!["wget".to_string()]
        })
    );
    // Homebrew updates a dependency like any formula, and a dependency nothing needs can go.
    let update = planned(&fixture, &report, Action::Update, "homebrew:libidn2");
    assert_eq!(lines(update), ["brew upgrade libidn2"]);
    assert_eq!(
        lines(uninstall("homebrew:left-over")),
        ["brew uninstall left-over"]
    );
}

#[test]
fn a_package_has_no_install_method() {
    let fixture = fixture();
    let report = fixture.scan();
    // The user has no list that names it (`tests/manifest.rs`).
    assert_eq!(
        planned(&fixture, &report, Action::Install, "homebrew:wget"),
        Err(Refusal::NotOnList)
    );
    assert_eq!(
        planned(&fixture, &report, Action::Migrate, "homebrew:wget"),
        Err(Refusal::NoRecipe)
    );
    assert_eq!(
        planned(&fixture, &report, Action::Uninstall, "homebrew:nothing"),
        Err(Refusal::UnknownTool)
    );
    // A folder `npm link` put there, and a crate from a Git repository, follow no registry.
    for id in ["npm:mine", "cargo:cargo-deny"] {
        assert_eq!(
            planned(&fixture, &report, Action::Update, id),
            Err(Refusal::Held),
            "{id}"
        );
    }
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
fn the_update_check_covers_the_packages_and_a_rule_holds_one_back() {
    let fixture = fixture();
    script(
        &fixture.brew.join("bin/brew"),
        r#"echo '{"formulae": [{"name": "wget", "current_version": "1.26.0"}, {"name": "libidn2", "current_version": "2.4.0"}], "casks": []}'"#,
    );
    let web = Pages(&[
        (
            "https://registry.npmjs.org/typescript/latest",
            r#"{"version": "6.0.1"}"#,
        ),
        (
            "https://index.crates.io/sq/lx/sqlx-cli",
            r#"{"name": "sqlx-cli", "vers": "0.8.6", "yanked": false}"#,
        ),
    ]);
    let catalog = Catalog::builtin();
    let mut report = latest::check(fixture.scan(), catalog, &fixture.machine, &web);
    let told = |report: &Report, id: &str| {
        let instance = &other(report, id).instances[0];
        (instance.latest.clone(), instance.outdated)
    };
    let newest = |version: &str| Some(version.to_string());
    assert_eq!(told(&report, "homebrew:wget"), (newest("1.26.0"), true));
    assert_eq!(told(&report, "homebrew:libidn2"), (newest("2.4.0"), true));
    assert_eq!(told(&report, "homebrew:pcre2"), (newest("10.47"), false));
    assert_eq!(told(&report, "npm:typescript"), (newest("6.0.1"), true));
    assert_eq!(told(&report, "cargo:sqlx-cli"), (newest("0.8.6"), false));
    assert_eq!(told(&report, "npm:mine"), (None, false));
    // What it could not find out about a package stays with the package.
    assert_eq!(told(&report, "uv:ruff"), (None, false));
    assert_eq!(
        other(&report, "uv:ruff").problem.as_deref(),
        Some("no page at https://pypi.org/pypi/ruff/json")
    );
    let about_ruff = |problem: &String| problem.contains("ruff");
    assert!(
        !report.problems.iter().any(about_ruff),
        "{:?}",
        report.problems
    );

    rules::set(
        &mut report,
        &fixture.machine,
        "homebrew:wget",
        0,
        Choice::Pin,
    )
    .unwrap();
    let pinned = Rule::Pin {
        version: "1.25.0".to_string(),
    };
    let rule = |report: &Report| other(report, "homebrew:wget").instances[0].rule.clone();
    assert_eq!(rule(&report), Some(pinned.clone()));
    assert_eq!(rule(&fixture.scan()), Some(pinned));
    assert_eq!(
        planned(&fixture, &report, Action::Update, "homebrew:wget"),
        Err(Refusal::ByRule)
    );
}

/// The names of `strays`, in alphabetical order.
fn names(strays: &[Stray]) -> Vec<&str> {
    let mut names: Vec<&str> = strays.iter().map(|stray| stray.name.as_str()).collect();
    names.sort();
    names
}

#[test]
fn a_command_somebody_placed_is_listed_and_not_run() {
    let fixture = fixture();
    assert_eq!(names(&fixture.strays()), [""; 0]);

    let (home, brew) = (&fixture.home, &fixture.brew);
    let ran = fixture.base.join("ran");
    let touch = format!("touch '{}'", ran.display());
    script(&home.join(".local/bin/deploy"), &touch);
    // `go install` and `pip install` with Homebrew's Python.
    script(&home.join("go/bin/dlv"), &touch);
    script(&brew.join("bin/httpie"), &touch);
    // A program in a directory of its own, linked.
    script(&home.join("Downloads/tool/tool"), &touch);
    link(
        &home.join("Downloads/tool/tool"),
        &home.join(".local/bin/tool"),
    );
    // A package of another npm.
    let bun = home.join(".bun/install/global/node_modules/serve");
    script(&bun.join("cli.js"), &touch);
    link(&bun.join("cli.js"), &home.join(".bun/bin/serve"));

    // What has an owner: a version manager's shim, an app's command, a cask's.
    let shim = home.join(".local/share/mise/shims/python");
    script(&shim, &touch);
    link(&shim, &home.join(".local/bin/python"));
    let app = fixture
        .base
        .join("Applications/Editor.app/Contents/bin/edit");
    script(&app, &touch);
    link(&app, &home.join(".local/bin/edit"));
    let cask = brew.join("Caskroom/ngrok/3.0/ngrok");
    script(&cask, &touch);
    link(&cask, &brew.join("bin/ngrok"));
    // No command: no right to run it, or hidden. The system's directories stay out.
    write(&home.join(".local/bin/notes.txt"), "");
    script(&home.join(".local/bin/.hidden"), &touch);
    script(&fixture.base.join("system/ls"), &touch);

    let strays = fixture.strays();
    assert_eq!(names(&strays), ["deploy", "dlv", "httpie", "serve", "tool"]);
    let stray = |name: &str| strays.iter().find(|stray| stray.name == name).unwrap();
    let tool = stray("tool");
    assert_eq!(tool.path, home.join(".local/bin/tool"));
    assert_eq!(tool.real_path, Some(home.join("Downloads/tool/tool")));
    assert!(tool.on_path && tool.changed_at.is_some());
    assert!(!stray("dlv").on_path);
    assert_eq!(stray("deploy").real_path, None);
    assert!(!ran.exists(), "the scan ran a command of unknown origin");
}

#[test]
fn a_directory_with_too_many_commands_is_one_entry() {
    let mut fixture = fixture();
    let conda = fixture.home.join("miniconda3/bin");
    fixture.machine.path.push(conda.clone());
    let fill = |count: usize| {
        for index in 0..count {
            executable(&conda.join(format!("command-{index}")), "");
        }
    };
    fill(100);
    assert_eq!(fixture.strays().len(), 100);
    fill(101);
    let strays = fixture.strays();
    assert_eq!(strays.len(), 1, "{strays:?}");
    let place = |path: &Path| path.strip_prefix(&fixture.home).unwrap().to_path_buf();
    assert_eq!(place(&strays[0].path), Path::new("miniconda3/bin"));
    assert_eq!(strays[0].commands, Some(101));
}
