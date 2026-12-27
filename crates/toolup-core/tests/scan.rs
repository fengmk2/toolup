//! Scans a machine built in a temporary directory: fake executables that print a version, laid
//! out the way Homebrew, cargo, uv, npm and install scripts lay theirs out.
#![cfg(unix)]

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use common::{cask, executable, formula, link, manager_current, vite_plus, vite_plus_with, write};

use toolup_core::diagnose::{Finding, Kind};
use toolup_core::machine::Arch;
use toolup_core::open::Opening;
use toolup_core::outside::Stray;
use toolup_core::scan::{Instance, Standing};
use toolup_core::tasks::{self, Action, Request, Step};
use toolup_core::{Catalog, Machine, Platform, Report, SourceKind, scan};

/// Homebrew in `brew`, and no Go of the real machine's in `/usr/local`.
fn homebrew_in(brew: &Path) -> BTreeMap<String, String> {
    let variable = |name: &str, dir: PathBuf| (name.to_string(), dir.display().to_string());
    BTreeMap::from([
        variable("HOMEBREW_PREFIX", brew.to_path_buf()),
        variable("GOROOT", brew.join("no-go")),
    ])
}

struct Fixture {
    _root: tempfile::TempDir,
    home: PathBuf,
    brew: PathBuf,
    report: Report,
}

fn fixture() -> Fixture {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let brew = root.path().join("brew");
    let elsewhere = root.path().join("opt/tools/bin");

    // Install scripts: uv as a file, Claude Code as a link into its own data directory.
    executable(&home.join(".local/bin/uv"), "uv 0.9.9 (abc 2026-11-20)");
    executable(
        &home.join(".local/share/claude/versions/2.1.337"),
        "2.1.337 (Claude Code)",
    );
    link(
        &home.join(".local/share/claude/versions/2.1.337"),
        &home.join(".local/bin/claude"),
    );

    // uv tool: an environment with a receipt, linked into ~/.local/bin.
    let environment = home.join(".local/share/uv/tools/pre-commit");
    executable(&environment.join("bin/pre-commit"), "pre-commit, not asked");
    write(
        &environment.join("uv-receipt.toml"),
        "[tool]\nrequirements = [{ name = \"pre-commit\" }]\nentrypoints = [{ name = \"pre-commit\", install-path = \"x\", from = \"pre-commit\" }]\n",
    );
    write(
        &environment.join("lib/python3.13/site-packages/pre_commit-4.3.0.dist-info/METADATA"),
        "",
    );
    link(
        &environment.join("bin/pre-commit"),
        &home.join(".local/bin/pre-commit"),
    );

    // cargo: its bin directory and its record of installs. rustup lives there too.
    executable(&home.join(".cargo/bin/bacon"), "bacon, not asked");
    executable(
        &home.join(".cargo/bin/rustup"),
        "rustup 1.29.3 (e4f3ad6f8 2026-10-28)",
    );
    write(
        &home.join(".cargo/.crates2.json"),
        r#"{"installs": {
            "bacon 3.20.1 (registry+https://github.com/rust-lang/crates.io-index)": {"bins": ["bacon"]},
            "cargo-deny 0.19.0 (registry+https://github.com/rust-lang/crates.io-index)": {"bins": ["cargo-deny"]}
        }}"#,
    );

    // Homebrew: ripgrep as a dependency, uv a second time, one formula outside the catalog, and
    // a formula that is installed and not linked.
    formula(&brew, "ripgrep", "15.1.0", &["rg"], false);
    formula(&brew, "uv", "0.9.8_1", &["uv", "uvx"], true);
    formula(&brew, "wget", "1.25.0", &["wget"], true);
    formula(&brew, "pcre2", "10.47", &[], false);
    formula(&brew, "jq", "1.8.2", &[], true);
    executable(&brew.join("Cellar/jq/1.8.2/bin/jq"), "jq-1.8.2");

    // npm: a global package under the prefix that Homebrew's node uses, and npm itself.
    let package = brew.join("lib/node_modules/@google/gemini-cli");
    write(
        &package.join("package.json"),
        r#"{"name": "@google/gemini-cli", "version": "0.20.0"}"#,
    );
    executable(&package.join("dist/index.js"), "gemini, not asked");
    link(&package.join("dist/index.js"), &brew.join("bin/gemini"));
    // Homebrew's node puts its npm among the global packages and links `bin/npm` to it.
    let npm = brew.join("lib/node_modules/npm");
    write(
        &npm.join("package.json"),
        r#"{"name": "npm", "version": "11.21.3"}"#,
    );
    executable(
        &npm.join("bin/npm-cli.js"),
        r#"{"dependencies": {"npm": {"version": "11.21.3"}, "@google/gemini-cli": {"version": "0.20.0"}, "typescript": {"version": "5.9.3"}}}"#,
    );
    link(&npm.join("bin/npm-cli.js"), &brew.join("bin/npm"));

    // Vite+ keeps node. Its shim on PATH links to Vite+'s own executable, which says what it
    // keeps.
    vite_plus(
        &brew.join("bin/vp"),
        "1.10.0",
        r#"{"node": [{"version": "26.14.0", "current": true, "default": false}], "package_managers": {"pnpm": []}}"#,
        r#"{"node": {"version": "26.14.0", "source": "lts", "installed": true, "mode": "managed"}}"#,
    );
    link(
        &brew.join("bin/vp"),
        &home.join(".local/share/vite-plus/bin/node"),
    );

    // Something nobody can place.
    executable(&elsewhere.join("git"), "git version 2.50.1 (Apple Git-155)");

    let machine = Machine {
        platform: Platform::Macos,
        arch: Arch::Arm64,
        home: home.clone(),
        path: vec![
            home.join(".local/share/vite-plus/bin"),
            home.join(".local/bin"),
            home.join(".cargo/bin"),
            brew.join("bin"),
            elsewhere,
        ],
        pathext: Vec::new(),
        env: homebrew_in(&brew),
    };
    let report = scan(Catalog::builtin(), &machine);
    Fixture {
        _root: root,
        home,
        brew,
        report,
    }
}

/// The tools whose Vite+ shim would download a version first, with that version.
fn pending(report: &Report) -> Vec<(&str, &str)> {
    let all = report.pending.iter();
    all.map(|p| (p.tool.as_str(), p.version.as_str())).collect()
}

fn instances<'a>(report: &'a Report, id: &str) -> &'a [Instance] {
    &report
        .tools
        .iter()
        .find(|tool| tool.id == id)
        .unwrap_or_else(|| panic!("{id} was not found"))
        .instances
}

/// (source, package, version, standing, active)
type Summary<'a> = (SourceKind, Option<&'a str>, Option<&'a str>, Standing, bool);

fn summary<'a>(report: &'a Report, id: &str) -> Vec<Summary<'a>> {
    instances(report, id)
        .iter()
        .map(|i| {
            (
                i.source,
                i.package.as_deref(),
                i.version.as_deref(),
                i.standing,
                i.active,
            )
        })
        .collect()
}

#[test]
fn finds_the_tools_and_where_each_came_from() {
    let fixture = fixture();
    let report = &fixture.report;
    let found: Vec<&str> = report.tools.iter().map(|tool| tool.id.as_str()).collect();
    assert_eq!(
        found,
        [
            "bacon",
            "claude-code",
            "gemini-cli",
            "git",
            "jq",
            "node",
            "npm",
            "pre-commit",
            "ripgrep",
            "rustup",
            "uv",
            "vite-plus"
        ]
    );

    use SourceKind::*;
    use Standing::*;
    // The install script's uv comes first on PATH. Homebrew's is shadowed.
    assert_eq!(
        summary(report, "uv"),
        [
            (Script, None, Some("0.9.9"), Recommended, true),
            (Homebrew, Some("uv"), Some("0.9.8"), OtherSource, false)
        ]
    );
    assert_eq!(
        summary(report, "claude-code"),
        [(Script, None, Some("2.1.337"), Recommended, true)]
    );
    assert_eq!(
        summary(report, "rustup"),
        [(Script, None, Some("1.29.3"), Recommended, true)]
    );
    // These versions come from the package managers' records: the fake executables print none.
    assert_eq!(
        summary(report, "ripgrep"),
        [(Homebrew, Some("ripgrep"), Some("15.1.0"), Recommended, true)]
    );
    assert_eq!(
        summary(report, "bacon"),
        [(Cargo, Some("bacon"), Some("3.20.1"), Recommended, true)]
    );
    assert_eq!(
        summary(report, "pre-commit"),
        [(Uv, Some("pre-commit"), Some("4.3.0"), Recommended, true)]
    );
    assert_eq!(
        summary(report, "gemini-cli"),
        [(
            Npm,
            Some("@google/gemini-cli"),
            Some("0.20.0"),
            Recommended,
            true
        )]
    );
    assert_eq!(
        summary(report, "git"),
        [(Unknown, None, Some("2.50.1"), ReadOnly, true)]
    );
    // The npm that came with Homebrew's node belongs to that Node.js: removing it through
    // Homebrew would remove Node.js. Its version is the one its package says.
    assert_eq!(
        summary(report, "npm"),
        [(Manager, None, Some("11.21.3"), ReadOnly, true)]
    );
    assert_eq!(
        instances(report, "npm")[0].manager.as_deref(),
        Some("Node.js")
    );
}

#[test]
fn vite_plus_keeps_node_and_says_its_version() {
    let fixture = fixture();
    let node = &instances(&fixture.report, "node")[0];
    assert_eq!(
        (node.source, node.manager.as_deref()),
        (SourceKind::VitePlus, None)
    );
    // `vp env` gave the version: the scan does not run a shim, which may download one first.
    assert_eq!(
        (node.standing, node.version.as_deref(), node.held),
        (Standing::Recommended, Some("26.14.0"), false)
    );
    assert_eq!(
        node.path.as_deref(),
        Some(
            fixture
                .home
                .join(".local/share/vite-plus/bin/node")
                .as_path()
        )
    );
    assert_eq!(
        node.real_path,
        Some(fixture.brew.join("bin/vp").canonicalize().unwrap())
    );
}

#[test]
fn a_package_that_is_not_on_path_is_still_listed() {
    let fixture = fixture();
    let jq = &instances(&fixture.report, "jq")[0];
    // Homebrew did not link jq: its command is in `opt/jq/bin`, under the Cellar's prefix.
    let command = fixture.brew.canonicalize().unwrap().join("opt/jq/bin/jq");
    assert_eq!(
        (jq.source, jq.version.as_deref(), jq.path.as_ref()),
        (SourceKind::Homebrew, Some("1.8.2"), Some(&command))
    );
    assert_eq!((jq.active, jq.standing), (false, Standing::Recommended));
}

/// A window started from the Dock has no Homebrew on PATH. The scan finds the formulae in
/// Homebrew's records, and their commands where Homebrew puts them: in the prefix's `bin` for a
/// linked formula, in `opt/<formula>/bin` for one Homebrew does not link, such as `rustup`. A
/// tool that requires one runs its commands from there. On the macOS runner, installing
/// gemini-cli found no `npm` beside Homebrew's `node@22`, and bacon no `cargo` beside Homebrew's
/// `rustup`.
#[test]
fn a_formulas_commands_are_found_off_path() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path().canonicalize().unwrap();
    let (home, brew) = (base.join("home"), base.join("brew"));
    std::fs::create_dir_all(&home).unwrap();
    executable(&brew.join("bin/brew"), "Homebrew 5.0.4");
    formula(&brew, "node@22", "22.23.5", &["node", "npm", "npx"], true);
    let keg = brew.join("Cellar/rustup/1.29.3");
    write(
        &keg.join("INSTALL_RECEIPT.json"),
        r#"{"installed_on_request": true}"#,
    );
    link(&keg, &brew.join("opt/rustup"));
    for bin in ["rustup", "cargo", "rustc"] {
        executable(&keg.join("bin").join(bin), &format!("{bin} 1.29.3"));
    }
    let machine = Machine {
        platform: Platform::Macos,
        arch: Arch::Arm64,
        home,
        path: Vec::new(),
        pathext: Vec::new(),
        env: homebrew_in(&brew),
    };
    let catalog = Catalog::builtin();
    let report = scan(catalog, &machine);
    let from_homebrew = |id: &str| {
        let homebrew = |instance: &&Instance| instance.source == SourceKind::Homebrew;
        let instance = instances(&report, id).iter().find(homebrew);
        instance.unwrap_or_else(|| panic!("no {id} from Homebrew"))
    };
    let node = from_homebrew("node");
    assert_eq!(node.path, Some(brew.join("bin/node")), "{node:?}");
    assert!(!node.on_path, "{node:?}");
    let rustup = from_homebrew("rustup");
    assert_eq!(
        rustup.path,
        Some(brew.join("opt/rustup/bin/rustup")),
        "{rustup:?}"
    );

    let program = |tool: &str| {
        let request = Request {
            action: Action::Install,
            tool: tool.to_string(),
            instance: None,
            path: None,
            recipe: None,
        };
        let plan = tasks::plan(catalog, &machine, &report, &request);
        match plan.map(|plan| plan.steps.into_iter().next()) {
            Ok(Some(Step::Run { program, .. })) => program,
            other => panic!("{tool}: {other:?}"),
        }
    };
    assert_eq!(
        program("gemini-cli"),
        brew.join("bin/npm").display().to_string()
    );
    assert_eq!(
        program("bacon"),
        brew.join("opt/rustup/bin/cargo").display().to_string()
    );
}

/// A cask installs an app outside Homebrew's prefix and links its command into the prefix's
/// `bin`. The app may update itself, so the command says its version, and Homebrew's receipt says
/// it when the command does not. A cask the catalog does not list is an app, and stays out.
#[test]
fn a_cask_is_known_by_the_command_it_links() {
    for on_path in [true, false] {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().canonicalize().unwrap();
        let (home, brew) = (base.join("home"), base.join("brew"));
        std::fs::create_dir_all(&home).unwrap();
        let apps = base.join("Applications");
        let codiff = apps.join("Codiff.app/Contents/Resources/app/bin/codiff-app");
        executable(&codiff, "codiff v2.1.0");
        cask(&brew, "nkzw-tech/tap", "codiff", "2.0.0", &codiff, "codiff");
        // The catalog installs Claude Code by its script, and lists no formula or cask of it.
        let claude = brew.join("Caskroom/claude-code/2.1.337/claude");
        executable(&claude, "no version here");
        let core = "homebrew/cask";
        cask(&brew, core, "claude-code", "2.1.337", &claude, "claude");
        let ngrok = apps.join("ngrok");
        executable(&ngrok, "ngrok version 3.0.0");
        cask(&brew, core, "ngrok", "3.0.0,abc", &ngrok, "ngrok");

        let machine = Machine {
            platform: Platform::Macos,
            arch: Arch::Arm64,
            home,
            path: match on_path {
                true => vec![brew.join("bin")],
                false => Vec::new(),
            },
            pathext: Vec::new(),
            env: homebrew_in(&brew),
        };
        let report = scan(Catalog::builtin(), &machine);
        use SourceKind::Homebrew;
        let found = &instances(&report, "codiff")[0];
        assert_eq!(found.path, Some(brew.join("bin/codiff")));
        assert!(found.cask);
        // Opening Codiff opens its app. Claude Code has none, and opens in a terminal.
        let app = apps.join("Codiff.app");
        assert_eq!(found.opens, Some(Opening::App { path: app }));
        let claude = &instances(&report, "claude-code")[0];
        assert_eq!(claude.opens, Some(Opening::Terminal));
        assert_eq!(
            summary(&report, "codiff"),
            [(
                Homebrew,
                Some("codiff"),
                Some("2.1.0"),
                Standing::Recommended,
                on_path
            )]
        );
        assert_eq!(
            summary(&report, "claude-code"),
            [(
                Homebrew,
                Some("claude-code"),
                Some("2.1.337"),
                Standing::OtherSource,
                on_path
            )]
        );
        assert!(report.others.is_empty(), "{:?}", report.others);
        let stray = |stray: &&Stray| stray.path.starts_with(&brew);
        assert_eq!(report.strays.iter().find(stray), None);
    }
}

/// Homebrew may link `rustup` alone into the prefix's `bin` while its keg also has `cargo`. A tool
/// that installs through cargo runs the `cargo` of that keg. On the macOS runner, installing bacon
/// found no `cargo` beside `/opt/homebrew/bin/rustup`.
#[test]
fn cargo_is_found_in_the_keg_of_a_rustup_linked_alone() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path().canonicalize().unwrap();
    let (home, brew) = (base.join("home"), base.join("brew"));
    std::fs::create_dir_all(&home).unwrap();
    executable(&brew.join("bin/brew"), "Homebrew 5.0.4");
    formula(&brew, "rustup", "1.29.3", &["rustup"], true);
    let keg = brew.join("Cellar/rustup/1.29.3");
    executable(&keg.join("bin/cargo"), "cargo 1.100.1");
    let machine = Machine {
        platform: Platform::Macos,
        arch: Arch::Arm64,
        home,
        path: Vec::new(),
        pathext: Vec::new(),
        env: homebrew_in(&brew),
    };
    let catalog = Catalog::builtin();
    let report = scan(catalog, &machine);
    let request = Request {
        action: Action::Install,
        tool: "bacon".to_string(),
        instance: None,
        path: None,
        recipe: None,
    };
    let program = match tasks::plan(catalog, &machine, &report, &request) {
        Ok(plan) => match plan.steps.into_iter().next() {
            Some(Step::Run { program, .. }) => program,
            other => panic!("{other:?}"),
        },
        Err(refusal) => panic!("{refusal:?}"),
    };
    assert_eq!(
        std::fs::canonicalize(&program).ok(),
        Some(keg.join("bin/cargo")),
        "{program}"
    );
}

/// npm keeps no record of its global packages, so the scan asks npm. A window started from the
/// Dock has no npm on PATH: the scan asks the npm of Vite+, in Vite+'s `bin` directory, and the
/// npm of Homebrew's Node.js, in the prefix's `bin`. On the Linux runners gemini-cli installed
/// through the npm of the Node.js that Vite+ keeps, and the scan did not find it. Homebrew's npm
/// starts with `#!/usr/bin/env node`: on the macOS runner the system's PATH had no `node`, and the
/// scan did not find what `/opt/homebrew/bin/npm` had just installed.
#[test]
fn global_npm_packages_are_found_when_npm_is_off_path() {
    use std::os::unix::fs::PermissionsExt;
    let listed = r#"{"dependencies": {"npm": {"version": "11.21.3"}, "@google/gemini-cli": {"version": "0.73.0"}}}"#;
    for layout in ["Vite+", "Homebrew"] {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().canonicalize().unwrap();
        let (home, brew) = (base.join("home"), base.join("brew"));
        std::fs::create_dir_all(&home).unwrap();
        executable(&brew.join("bin/brew"), "Homebrew 5.0.4");
        match layout {
            "Vite+" => {
                // Vite+'s shims: `npm` runs the npm of the Node.js Vite+ keeps, and npm links
                // the package's command beside them.
                let bin = home.join(".local/share/vite-plus/bin");
                vite_plus(
                    &bin.join("vp"),
                    "0.3.2",
                    r#"{"node": [{"version": "26.15.0", "current": true, "default": false}], "package_managers": {}}"#,
                    r#"{"node": {"version": "26.15.0", "source": "lts", "installed": true, "mode": "managed"}}"#,
                );
                link(&bin.join("vp"), &bin.join("node"));
                executable(&bin.join("npm"), listed);
                executable(&bin.join("gemini"), "gemini, not asked");
            }
            _ => {
                // Homebrew's npm is a script that `env` hands to the first `node` on PATH. The
                // `node` in the prefix's `bin` answers for it here.
                formula(&brew, "node", "25.2.1", &[], true);
                let node = brew.join("Cellar/node/25.2.1/bin/node");
                let package = brew.join("lib/node_modules/@google/gemini-cli");
                let at = format!(r#""0.73.0", "path": "{}""#, package.display());
                executable(&node, &listed.replace(r#""0.73.0""#, &at));
                link(&node, &brew.join("bin/node"));
                let npm = brew.join("lib/node_modules/npm/bin/npm-cli.js");
                write(&npm, "#!/usr/bin/env node\n");
                std::fs::set_permissions(&npm, std::fs::Permissions::from_mode(0o755)).unwrap();
                link(&npm, &brew.join("bin/npm"));
                write(
                    &package.join("package.json"),
                    r#"{"name": "@google/gemini-cli", "version": "0.73.0"}"#,
                );
                executable(&package.join("dist/index.js"), "gemini, not asked");
                link(&package.join("dist/index.js"), &brew.join("bin/gemini"));
            }
        }
        let machine = Machine {
            platform: Platform::Linux,
            arch: Arch::X64,
            home,
            path: Vec::new(),
            pathext: Vec::new(),
            env: homebrew_in(&brew),
        };
        let report = scan(Catalog::builtin(), &machine);
        let found = report.tools.iter().find(|tool| tool.id == "gemini-cli");
        let npm = found.and_then(|tool| {
            let npm = |instance: &&Instance| instance.source == SourceKind::Npm;
            tool.instances.iter().find(npm)
        });
        assert_eq!(
            npm.map(|instance| (instance.package.as_deref(), instance.version.as_deref())),
            Some((Some("@google/gemini-cli"), Some("0.73.0"))),
            "{layout}: {found:?}"
        );
        // npm linked the command into Homebrew's `bin`, off PATH too: the list shows where it is.
        if layout == "Homebrew" {
            let path = npm.and_then(|instance| instance.path.clone());
            assert_eq!(path, Some(brew.join("bin/gemini")));
            assert!(!npm.unwrap().on_path);
        }
    }
}

#[test]
fn lists_what_the_user_installed_outside_the_catalog() {
    let fixture = fixture();
    let others: Vec<(SourceKind, &str, Option<&str>)> = fixture
        .report
        .others
        .iter()
        .map(|other| {
            let instance = &other.instances[0];
            let version = instance.version.as_deref();
            (instance.source, other.name.as_str(), version)
        })
        .collect();
    // pcre2 came in as a dependency, so it is after what the user asked for.
    assert_eq!(
        others,
        [
            (SourceKind::Homebrew, "wget", Some("1.25.0")),
            (SourceKind::Npm, "typescript", Some("5.9.3")),
            (SourceKind::Cargo, "cargo-deny", Some("0.19.0")),
            (SourceKind::Homebrew, "pcre2", Some("10.47")),
        ]
    );
}

#[test]
fn the_report_serializes_for_the_interface() {
    let fixture = fixture();
    let json = serde_json::to_value(&fixture.report).unwrap();
    let uv = json["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["id"] == "uv")
        .unwrap();
    assert_eq!(uv["recipe_source"], "script");
    assert_eq!(uv["category"], "package-managers");
    assert_eq!(uv["instances"][1]["source"], "homebrew");
    assert_eq!(uv["instances"][1]["standing"], "other-source");
    assert_eq!(json["platform"], "macos");
    assert_eq!(json["home"], fixture.home.display().to_string());
}

#[test]
fn npm_owns_the_commands_it_linked_and_no_others() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path().canonicalize().unwrap();
    let (home, brew) = (base.join("home"), base.join("brew"));
    let node = home.join(".nvm/versions/node/v24.1.0");
    executable(&node.join("bin/node"), "v24.1.0");

    // A package installed with the npm of a Node.js that a version manager keeps.
    let package = node.join("lib/node_modules/@google/gemini-cli");
    write(
        &package.join("package.json"),
        r#"{"name": "@google/gemini-cli", "version": "0.73.0"}"#,
    );
    executable(&package.join("dist/index.js"), "gemini, not asked");
    link(&package.join("dist/index.js"), &node.join("bin/gemini"));

    // corepack comes with Node.js. Its pnpm is no package of its own.
    let corepack = node.join("lib/node_modules/corepack");
    write(
        &corepack.join("package.json"),
        r#"{"name": "corepack", "version": "0.34.0"}"#,
    );
    executable(&corepack.join("dist/pnpm.js"), "10.27.0");
    link(&corepack.join("dist/pnpm.js"), &node.join("bin/pnpm"));

    // A version manager that is a global npm package itself. Its shim for pnpm ends in that
    // package, and is the version manager's.
    let manager = brew.join("lib/node_modules/vite-plus-cli");
    write(
        &manager.join("package.json"),
        r#"{"name": "vite-plus-cli", "version": "1.10.0"}"#,
    );
    executable(&manager.join("bin/vp"), "12.28.0");
    link(&manager.join("bin/vp"), &brew.join("bin/vp"));
    link(
        &brew.join("bin/vp"),
        &home.join(".local/share/vite-plus/bin/pnpm"),
    );

    let machine = Machine {
        platform: Platform::Macos,
        arch: Arch::Arm64,
        home: home.clone(),
        path: vec![
            home.join(".local/share/vite-plus/bin"),
            node.join("bin"),
            brew.join("bin"),
        ],
        pathext: Vec::new(),
        env: homebrew_in(&brew),
    };
    let report = scan(Catalog::builtin(), &machine);
    use SourceKind::*;

    assert_eq!(
        summary(&report, "gemini-cli"),
        [(
            Npm,
            Some("@google/gemini-cli"),
            Some("0.73.0"),
            Standing::Recommended,
            true
        )]
    );
    let pnpm: Vec<_> = instances(&report, "pnpm")
        .iter()
        .map(|i| (i.source, i.manager.as_deref(), i.package.as_deref()))
        .collect();
    assert_eq!(pnpm, [(VitePlus, None, None), (Manager, Some("nvm"), None)]);
}

#[test]
fn a_formula_that_wraps_an_npm_package_is_homebrews() {
    // `brew install gemini-cli` installs the npm package inside the keg: the keg's `bin` links
    // to `libexec/bin`, which links into `libexec/lib/node_modules`. nx and qwen-code are laid
    // out the same way.
    let root = tempfile::tempdir().unwrap();
    let base = root.path().canonicalize().unwrap();
    let (home, brew) = (base.join("home"), base.join("brew"));
    formula(&brew, "gemini-cli", "0.22.4", &[], true);
    let keg = brew.join("Cellar/gemini-cli/0.22.4");
    let package = keg.join("libexec/lib/node_modules/@google/gemini-cli");
    write(
        &package.join("package.json"),
        r#"{"name": "@google/gemini-cli", "version": "0.22.4"}"#,
    );
    executable(&package.join("dist/index.js"), "gemini, not asked");
    link(
        &package.join("dist/index.js"),
        &keg.join("libexec/bin/gemini"),
    );
    link(&keg.join("libexec/bin/gemini"), &keg.join("bin/gemini"));
    link(&keg.join("bin/gemini"), &brew.join("bin/gemini"));

    let machine = Machine {
        platform: Platform::Macos,
        arch: Arch::Arm64,
        home,
        path: vec![brew.join("bin")],
        pathext: Vec::new(),
        env: homebrew_in(&brew),
    };
    let report = scan(Catalog::builtin(), &machine);
    assert_eq!(
        summary(&report, "gemini-cli"),
        [(
            SourceKind::Homebrew,
            Some("gemini-cli"),
            Some("0.22.4"),
            Standing::OtherSource,
            true
        )]
    );
}

#[test]
fn vite_plus_is_the_tool_among_its_own_shims() {
    // Vite+ keeps `vp` in the bin directory where it puts its shims for node and pnpm. The shims
    // are the version manager's; `vp` is the tool, from the install script or the Homebrew tap.
    // `vpr` and `vpx` beside it are the same executable: one installation, not three.
    let machine = |home: &PathBuf, brew: &PathBuf| Machine {
        platform: Platform::Macos,
        arch: Arch::Arm64,
        home: home.clone(),
        path: vec![home.join(".local/share/vite-plus/bin"), brew.join("bin")],
        pathext: Vec::new(),
        env: homebrew_in(brew),
    };
    let summarize = |report: &Report, id: &str| -> Vec<(SourceKind, Option<String>, Standing)> {
        instances(report, id)
            .iter()
            .map(|i| (i.source, i.manager.clone(), i.standing))
            .collect()
    };

    // The install script: vp links to `current`, which links to the version it installed. Before
    // Vite+ 0.3.0 the same layout sat in ~/.vite-plus.
    use SourceKind::*;
    for data in [".local/share/vite-plus", ".vite-plus"] {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().canonicalize().unwrap();
        let (home, brew) = (base.join("home"), base.join("brew"));
        let data = home.join(data);
        executable(&data.join("1.10.0/bin/vp"), "vp v1.10.0");
        link(&data.join("1.10.0"), &data.join("current"));
        for bin in ["vp", "vpr", "vpx"] {
            link(&data.join("current/bin/vp"), &data.join("bin").join(bin));
        }
        link(&data.join("bin/vp"), &data.join("bin/node"));
        let mut machine = machine(&home, &brew);
        machine.path[0] = data.join("bin");
        let report = scan(Catalog::builtin(), &machine);
        assert_eq!(
            summary(&report, "vite-plus"),
            [(Script, None, Some("1.10.0"), Standing::Recommended, true)]
        );
        // With Vite+ installed, Node.js has one method: through Vite+.
        assert_eq!(
            summarize(&report, "node"),
            [(VitePlus, None, Standing::Recommended)]
        );
    }

    // The Homebrew tap: the shims and vp in the data directory link to Homebrew's vp.
    let root = tempfile::tempdir().unwrap();
    let base = root.path().canonicalize().unwrap();
    let (home, brew) = (base.join("home"), base.join("brew"));
    formula(&brew, "vp", "1.10.0", &[], true);
    let keg = brew.join("Cellar/vp/1.10.0");
    executable(&keg.join("libexec/vp"), "vp v1.10.0");
    for bin in ["vp", "vpr", "vpx"] {
        link(&keg.join("libexec/vp"), &keg.join("bin").join(bin));
        link(&keg.join("bin").join(bin), &brew.join("bin").join(bin));
    }
    let data = home.join(".local/share/vite-plus");
    link(&brew.join("bin/vp"), &data.join("bin/vp"));
    link(&brew.join("bin/vp"), &data.join("bin/node"));
    let report = scan(Catalog::builtin(), &machine(&home, &brew));
    assert_eq!(
        summary(&report, "vite-plus"),
        [(
            Homebrew,
            Some("vp"),
            Some("1.10.0"),
            Standing::OtherSource,
            true
        )]
    );
    assert_eq!(
        summarize(&report, "node"),
        [(VitePlus, None, Standing::Recommended)]
    );
}

#[test]
fn homebrew_itself_is_what_its_installer_put_in_the_prefix() {
    // On Apple silicon the prefix is Homebrew's own repository, `bin/brew` a file in it. On an
    // Intel Mac and on Linux, `bin/brew` links into the repository at `<prefix>/Homebrew`. Neither
    // is a formula in the Cellar. A window's PATH may not have the prefix at all.
    let output = "Homebrew 5.0.4";
    for layout in ["repository", "linked", "off PATH"] {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().canonicalize().unwrap();
        let (home, brew) = (base.join("home"), base.join("brew"));
        match layout {
            "repository" => executable(&brew.join("bin/brew"), output),
            _ => {
                executable(&brew.join("Homebrew/bin/brew"), output);
                link(&brew.join("Homebrew/bin/brew"), &brew.join("bin/brew"));
            }
        }
        std::fs::create_dir_all(brew.join("Cellar")).unwrap();
        let on_path = layout != "off PATH";
        let machine = Machine {
            platform: Platform::Macos,
            arch: Arch::Arm64,
            home: home.clone(),
            path: if on_path {
                vec![brew.join("bin")]
            } else {
                Vec::new()
            },
            pathext: Vec::new(),
            env: homebrew_in(&brew),
        };
        let report = scan(Catalog::builtin(), &machine);
        assert_eq!(
            summary(&report, "homebrew"),
            [(
                SourceKind::Script,
                None,
                Some("5.0.4"),
                Standing::Recommended,
                on_path
            )],
            "{layout}"
        );
    }
}

#[test]
fn a_portable_package_from_winget_is_known_by_where_winget_keeps_it() {
    // WinGet keeps jq in `Packages\jqlang.jq_<source>` and links `jq.exe` into `Links`, which a
    // program started before the install does not have on PATH. WinGet may also copy the command
    // into `Links` instead of linking it.
    for layout in ["linked", "linked, on PATH", "copied"] {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().canonicalize().unwrap();
        let local = base.join("AppData/Local");
        let winget = local.join("Microsoft/WinGet");
        let package =
            winget.join("Packages/jqlang.jq_Microsoft.Winget.Source_8wekyb3d8bbwe/jq.exe");
        executable(&package, "jq-1.8.2");
        let command = winget.join("Links/jq.exe");
        match layout {
            "copied" => executable(&command, "jq-1.8.2"),
            _ => link(&package, &command),
        }
        let on_path = layout == "linked, on PATH";
        let machine = Machine {
            platform: Platform::Windows,
            arch: Arch::X64,
            home: base.join("home"),
            path: if on_path {
                vec![winget.join("Links")]
            } else {
                Vec::new()
            },
            pathext: vec![".exe".to_string()],
            env: BTreeMap::from([("LOCALAPPDATA".to_string(), local.display().to_string())]),
        };
        let report = scan(Catalog::builtin(), &machine);
        assert_eq!(
            summary(&report, "jq"),
            [(
                SourceKind::Winget,
                Some("jqlang.jq"),
                Some("1.8.2"),
                Standing::Recommended,
                on_path
            )],
            "{layout}"
        );
    }
}

#[test]
fn the_report_says_which_tools_are_installed_more_than_once() {
    // uv is there twice, and PATH resolves to the newer one. No other tool is there twice.
    let fixture = fixture();
    let expected = Finding {
        kind: Kind::Duplicate,
        tool: "uv".to_string(),
        active: Some(0),
        newer: Vec::new(),
    };
    assert_eq!(fixture.report.findings, [expected]);
    let json = serde_json::to_value(&fixture.report).unwrap();
    assert_eq!(json["findings"][0]["kind"], "duplicate");
    // A report from before the findings reads as one without any.
    let mut old = json.clone();
    old.as_object_mut().unwrap().remove("findings");
    let old: Report = serde_json::from_value(old).unwrap();
    assert_eq!(old.findings, []);
}

#[test]
fn the_report_says_when_path_resolves_to_an_older_version() {
    let root = tempfile::tempdir().unwrap();
    let (home, brew) = (root.path().join("home"), root.path().join("brew"));
    // cargo built ripgrep 14.1.0 long ago, and its directory is before Homebrew's on PATH.
    executable(&home.join(".cargo/bin/rg"), "ripgrep 14.1.0");
    write(
        &home.join(".cargo/.crates2.json"),
        r#"{"installs": {"ripgrep 14.1.0 (registry+https://github.com/rust-lang/crates.io-index)": {"bins": ["rg"]}}}"#,
    );
    formula(&brew, "ripgrep", "15.1.0", &["rg"], true);
    // fd is there twice too, with the newer one first.
    executable(&home.join(".cargo/bin/fd"), "fd 10.5.2");
    formula(&brew, "fd", "10.3.0", &["fd"], true);
    // Homebrew has two versions of Node.js, and links neither: PATH resolves `node` to none.
    formula(&brew, "node@20", "20.19.6", &[], true);
    formula(&brew, "node@24", "24.13.0", &[], true);
    for keg in ["node@20/20.19.6", "node@24/24.13.0"] {
        executable(&brew.join("Cellar").join(keg).join("bin/node"), "not asked");
    }
    formula(&brew, "jq", "1.8.2", &["jq"], true);
    let machine = Machine {
        platform: Platform::Macos,
        arch: Arch::Arm64,
        home: home.clone(),
        path: vec![home.join(".cargo/bin"), brew.join("bin")],
        pathext: Vec::new(),
        env: homebrew_in(&brew),
    };
    let report = scan(Catalog::builtin(), &machine);

    use SourceKind::{Cargo, Homebrew};
    let versions = |id: &str| -> Vec<(SourceKind, Option<&str>, bool)> {
        let all = instances(&report, id).iter();
        all.map(|i| (i.source, i.version.as_deref(), i.active))
            .collect()
    };
    assert_eq!(
        versions("ripgrep"),
        [
            (Cargo, Some("14.1.0"), true),
            (Homebrew, Some("15.1.0"), false)
        ]
    );
    assert_eq!(
        versions("node"),
        [
            (Homebrew, Some("20.19.6"), false),
            (Homebrew, Some("24.13.0"), false)
        ]
    );
    let found = |kind, tool: &str, active, newer: &[usize]| Finding {
        kind,
        tool: tool.to_string(),
        active,
        newer: newer.to_vec(),
    };
    assert_eq!(
        report.findings,
        [
            found(Kind::Shadowed, "ripgrep", Some(0), &[1]),
            found(Kind::Duplicate, "fd", Some(0), &[]),
            found(Kind::Duplicate, "node", None, &[]),
        ]
    );
}

#[test]
fn vite_plus_says_which_node_and_pnpm_it_keeps() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path().canonicalize().unwrap();
    let (home, brew) = (base.join("home"), base.join("brew"));
    let data = home.join(".local/share/vite-plus");
    // Homebrew's node is on PATH after Vite+'s shims.
    formula(&brew, "node", "25.2.1", &["node"], true);
    let machine = Machine {
        platform: Platform::Macos,
        arch: Arch::Arm64,
        home: home.clone(),
        path: vec![data.join("bin"), brew.join("bin")],
        pathext: Vec::new(),
        env: homebrew_in(&brew),
    };
    let lay_out = |list: &str, current: &str, pnpm: &str| {
        let _ = std::fs::remove_dir_all(&data);
        let managers = [("pnpm", pnpm)];
        vite_plus_with(
            &data.join("current/bin/vp"),
            "1.10.0",
            list,
            current,
            &managers,
        );
        for bin in ["vp", "node", "npm", "npx", "pnpm"] {
            link(&data.join("current/bin/vp"), &data.join("bin").join(bin));
        }
        scan(Catalog::builtin(), &machine)
    };
    type Seen = (SourceKind, Option<String>, bool, bool, Standing);
    let seen = |report: &Report, id: &str| -> Vec<Seen> {
        let all = instances(report, id).iter();
        all.map(|i| (i.source, i.version.clone(), i.held, i.active, i.standing))
            .collect()
    };
    let version = |text: &str| Some(text.to_string());
    use SourceKind::{Homebrew, VitePlus};
    use Standing::{OtherSource, Recommended};

    // The user set Node.js 24 and pnpm 12.29.0 as Vite+'s defaults. With Vite+ installed, its
    // method is the only one, and Homebrew's node is from another source.
    let list = r#"{"node": [{"version": "24.24.0", "current": true, "default": true}, {"version": "26.15.0", "current": false, "default": false}],
        "package_managers": {"pnpm": [{"version": "12.29.0", "current": false, "default": true}]}}"#;
    let current = |mode: &str| {
        format!(
            r#"{{"node": {{"version": "24.24.0", "source": "default", "installed": true, "mode": "{mode}"}}}}"#
        )
    };
    let pnpm = manager_current("pnpm", "12.29.0", "default", true);
    let report = lay_out(list, &current("managed"), &pnpm);
    assert_eq!(
        seen(&report, "node"),
        [
            (VitePlus, version("24.24.0"), true, true, Recommended),
            (Homebrew, version("25.2.1"), false, false, OtherSource)
        ]
    );
    assert_eq!(
        seen(&report, "pnpm"),
        [(VitePlus, version("12.29.0"), true, true, Recommended)]
    );

    // `vp env off node`: the shims run the Node.js found on PATH after them.
    let report = lay_out(list, &current("system_first"), &pnpm);
    let active: Vec<bool> = instances(&report, "node")
        .iter()
        .map(|i| i.active)
        .collect();
    assert_eq!(active, [false, true]);

    // Following the newest LTS and npm's newest pnpm, Vite+ has downloaded neither yet: a shim
    // alone is no installation. The report says what the shims would download.
    let fresh = r#"{"node": {"version": "26.15.0", "source": "lts", "installed": false, "mode": "managed"}}"#;
    let latest = manager_current("pnpm", "12.29.0", "registry fallback", false);
    let report = lay_out(
        r#"{"node": [], "package_managers": {"pnpm": []}}"#,
        fresh,
        &latest,
    );
    assert_eq!(
        seen(&report, "node"),
        [(Homebrew, version("25.2.1"), false, true, OtherSource)]
    );
    assert!(report.tools.iter().all(|tool| tool.id != "pnpm"));
    assert_eq!(pending(&report), [("node", "26.15.0"), ("pnpm", "12.29.0")]);

    // Vite+'s install script keeps a Node.js and a pnpm of its own, to install Vite+'s package.
    // `vp env list` shows them beside the user's, and the shims run neither.
    let report = lay_out(
        r#"{"node": [{"version": "24.23.0", "current": false, "default": false}],
            "package_managers": {"pnpm": [{"version": "10.34.9", "current": false, "default": false}]}}"#,
        fresh,
        &latest,
    );
    assert_eq!(
        seen(&report, "node"),
        [(Homebrew, version("25.2.1"), false, true, OtherSource)]
    );
    assert!(report.tools.iter().all(|tool| tool.id != "pnpm"));
    assert_eq!(pending(&report), [("node", "26.15.0"), ("pnpm", "12.29.0")]);

    // The user downloaded the newest LTS and pnpm. Another LTS and another pnpm came out since:
    // the shims would download those, so Toolup shows what they would download.
    let report = lay_out(
        r#"{"node": [{"version": "24.23.0", "current": false, "default": false}, {"version": "26.15.0", "current": false, "default": false}],
            "package_managers": {"pnpm": [{"version": "10.34.9", "current": false, "default": false}, {"version": "12.29.0", "current": false, "default": false}]}}"#,
        r#"{"node": {"version": "26.16.0", "source": "lts", "installed": false, "mode": "managed"}}"#,
        &manager_current("pnpm", "12.30.1", "registry fallback", false),
    );
    assert!(report.tools.iter().all(|tool| tool.id != "pnpm"));
    assert_eq!(pending(&report), [("node", "26.16.0"), ("pnpm", "12.30.1")]);

    // Downloaded, they are installations of the version the shims run.
    let report = lay_out(
        r#"{"node": [{"version": "24.23.0", "current": false, "default": false}, {"version": "26.16.0", "current": true, "default": false}],
            "package_managers": {"pnpm": [{"version": "10.34.9", "current": false, "default": false}, {"version": "12.30.1", "current": false, "default": false}]}}"#,
        r#"{"node": {"version": "26.16.0", "source": "lts", "installed": true, "mode": "managed"}}"#,
        &manager_current("pnpm", "12.30.1", "registry fallback", true),
    );
    assert_eq!(
        seen(&report, "node"),
        [
            (VitePlus, version("26.16.0"), false, true, Recommended),
            (Homebrew, version("25.2.1"), false, false, OtherSource)
        ]
    );
    assert_eq!(
        seen(&report, "pnpm"),
        [(VitePlus, version("12.30.1"), false, true, Recommended)]
    );
    assert!(pending(&report).is_empty());

    // Without the registry, `vp env current pnpm` does not answer: the pnpm Vite+ keeps is of an
    // unknown version.
    let report = lay_out(
        r#"{"node": [], "package_managers": {"pnpm": [{"version": "12.30.1", "current": false, "default": false}]}}"#,
        fresh,
        "not JSON",
    );
    assert_eq!(
        seen(&report, "pnpm"),
        [(VitePlus, None, false, true, Recommended)]
    );
}

#[test]
fn vite_plus_holds_only_an_exact_default() {
    // Since Vite+ 1.11 (voidzero-dev/vite-plus#3806), `vp env list` also marks as the default the
    // version a floating default resolves to: `lts` for Node.js, `latest` for npm. Only
    // `vp env default <component>` tells an exact version from those. These answers are what
    // Vite+ 1.11.1 printed after `vp env default lts`, `vp env default npm@latest` and
    // `vp env default pnpm@10.34.10`.
    let root = tempfile::tempdir().unwrap();
    let base = root.path().canonicalize().unwrap();
    let home = base.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let data = home.join(".local/share/vite-plus");
    let config = home.join(".config/vite-plus/config.json");
    let config = config.display();
    let list = r#"{"node": [{"version": "24.24.0", "current": false, "default": false}, {"version": "26.15.1", "current": true, "default": true}],
        "package_managers": {"bun": [], "npm": [{"version": "12.2.3", "current": false, "default": true}], "pnpm": [{"version": "10.34.10", "current": false, "default": true}], "yarn": []}}"#;
    let current = r#"{"node": {"version": "26.15.1", "source": "default", "installed": true, "mode": "managed"}}"#;
    let answers = [
        ("env list --json", list.to_string()),
        ("env current --json", current.to_string()),
        (
            "env current npm --json",
            manager_current("npm", "12.2.3", "default", true),
        ),
        (
            "env current pnpm --json",
            manager_current("pnpm", "10.34.10", "default", true),
        ),
        (
            "env default node",
            format!(
                "Default Node.js version: lts\n  Currently resolves to: 26.15.1\n  Set via: {config}"
            ),
        ),
        (
            "env default npm",
            format!("Default npm version: latest\n  Set via: {config}"),
        ),
        (
            "env default pnpm",
            format!("Default pnpm version: 10.34.10\n  Set via: {config}"),
        ),
    ];
    let cases: String = answers
        .iter()
        .map(|(asked, answer)| format!("\"{asked}\") cat <<'END'\n{answer}\nEND\n;;\n"))
        .collect();
    common::script(
        &data.join("current/bin/vp"),
        &format!("case \"$*\" in\n{cases}*) echo \"vp v1.11.1\" ;;\nesac"),
    );
    for bin in ["vp", "node", "npm", "npx", "pnpm"] {
        link(&data.join("current/bin/vp"), &data.join("bin").join(bin));
    }
    let machine = Machine {
        platform: Platform::Macos,
        arch: Arch::Arm64,
        home: home.clone(),
        path: vec![data.join("bin")],
        pathext: Vec::new(),
        // An empty Homebrew prefix: the macOS runner's own Homebrew has a `node`.
        env: BTreeMap::from([(
            "HOMEBREW_PREFIX".to_string(),
            base.join("brew").display().to_string(),
        )]),
    };
    let report = scan(Catalog::builtin(), &machine);
    let held = |id: &str| -> Vec<(SourceKind, Option<String>, bool)> {
        let all = instances(&report, id).iter();
        all.map(|i| (i.source, i.version.clone(), i.held)).collect()
    };
    let version = |text: &str| Some(text.to_string());
    use SourceKind::VitePlus;
    assert_eq!(held("node"), [(VitePlus, version("26.15.1"), false)]);
    assert_eq!(held("npm"), [(VitePlus, version("12.2.3"), false)]);
    assert_eq!(held("pnpm"), [(VitePlus, version("10.34.10"), true)]);
}

#[test]
fn vite_plus_keeps_node_where_path_does_not_look_yet() {
    // Toolup started before Vite+'s install script added its `bin` to the shell's profile, or
    // from the Dock: its PATH lacks that directory. `VP_HOME` may move Vite+ anywhere.
    let list = r#"{"node": [{"version": "26.15.0", "current": true, "default": false}], "package_managers": {"pnpm": []}}"#;
    let current = r#"{"node": {"version": "26.15.0", "source": "lts", "installed": true, "mode": "managed"}}"#;
    for vp_home in [None, Some("opt/vp")] {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().canonicalize().unwrap();
        let home = base.join("home");
        // `vp env` runs in the home directory.
        std::fs::create_dir_all(&home).unwrap();
        let data = match vp_home {
            None => home.join(".local/share/vite-plus"),
            Some(dir) => base.join(dir),
        };
        vite_plus(&data.join("current/bin/vp"), "1.10.0", list, current);
        for bin in ["vp", "node", "npm", "pnpm"] {
            link(&data.join("current/bin/vp"), &data.join("bin").join(bin));
        }
        // An empty Homebrew prefix: the macOS runner's own Homebrew has a `node`.
        let mut env = BTreeMap::from([(
            "HOMEBREW_PREFIX".to_string(),
            base.join("brew").display().to_string(),
        )]);
        if vp_home.is_some() {
            env.insert("VP_HOME".to_string(), data.display().to_string());
        }
        let machine = Machine {
            platform: Platform::Macos,
            arch: Arch::Arm64,
            home: home.clone(),
            path: vec![base.join("usr/bin")],
            pathext: Vec::new(),
            env,
        };
        let report = scan(Catalog::builtin(), &machine);
        let node: Vec<_> = instances(&report, "node")
            .iter()
            .map(|i| (i.source, i.version.as_deref(), i.on_path, i.path.clone()))
            .collect();
        assert_eq!(
            node,
            [(
                SourceKind::VitePlus,
                Some("26.15.0"),
                false,
                Some(data.join("bin/node"))
            )],
            "VP_HOME {vp_home:?}"
        );
    }
}

#[test]
fn vite_plus_keeps_npm_yarn_and_bun_and_a_node_keeps_its_own() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path().canonicalize().unwrap();
    let (home, brew) = (base.join("home"), base.join("brew"));
    let data = home.join(".local/share/vite-plus");
    std::fs::create_dir_all(&home).unwrap();

    // Homebrew's node@24 ships Corepack, enabled into Homebrew's bin. Its `yarn` would download a
    // Yarn first: the scan does not run it, and so does not learn this version.
    let corepack = brew.join("Cellar/node@24/24.13.0/lib/node_modules/corepack");
    write(
        &corepack.join("package.json"),
        r#"{"name": "corepack", "version": "0.34.0"}"#,
    );
    executable(&corepack.join("dist/yarn.js"), "1.22.22");
    link(&corepack.join("dist/yarn.js"), &brew.join("bin/yarn"));
    // `npm install -g bun` with Homebrew's npm.
    let package = brew.join("lib/node_modules/bun");
    write(
        &package.join("package.json"),
        r#"{"name": "bun", "version": "1.4.4"}"#,
    );
    executable(&package.join("bin/bun.exe"), "1.4.4");
    link(&package.join("bin/bun.exe"), &brew.join("bin/bun"));

    // Vite+'s Node.js, with the npm that comes with it.
    let node = data.join("js_runtime/node/26.15.0");
    executable(&node.join("bin/node"), "v26.15.0");
    write(
        &node.join("lib/node_modules/npm/package.json"),
        r#"{"name": "npm", "version": "11.21.3"}"#,
    );
    let machine = Machine {
        platform: Platform::Macos,
        arch: Arch::Arm64,
        home: home.clone(),
        path: vec![data.join("bin"), brew.join("bin")],
        pathext: Vec::new(),
        env: homebrew_in(&brew),
    };
    // What `vp env current` says of each package manager: the version the shims run, and whether
    // Vite+ downloaded it. An npm of Vite+'s own runs only as the default.
    let kept = |npm: bool, yarn: bool, bun: bool| -> Vec<(&str, String)> {
        let npm = match npm {
            true => manager_current("npm", "12.2.3", "default", true),
            false => manager_current("npm", "unknown", "Node.js bundled npm", false),
        };
        vec![
            ("npm", npm),
            (
                "yarn",
                manager_current("yarn", "4.19.0", "registry fallback", yarn),
            ),
            (
                "bun",
                match bun {
                    true => manager_current("bun", "1.4.5", "default", true),
                    false => manager_current("bun", "1.4.5", "registry fallback", false),
                },
            ),
        ]
    };
    let lay_out = |managers: &str, currents: Vec<(&str, String)>, installed: bool, mode: &str| {
        let list = format!(
            r#"{{"node": [{{"version": "26.15.0", "current": true, "default": false}}], "package_managers": {managers}}}"#
        );
        let current = format!(
            r#"{{"node": {{"version": "26.15.0", "source": "lts", "bin_path": "{}", "installed": {installed}, "mode": "{mode}"}}}}"#,
            node.join("bin/node").display()
        );
        let _ = std::fs::remove_dir_all(data.join("bin"));
        let currents: Vec<(&str, &str)> = currents.iter().map(|(m, a)| (*m, a.as_str())).collect();
        vite_plus_with(
            &data.join("current/bin/vp"),
            "1.10.0",
            &list,
            &current,
            &currents,
        );
        for bin in ["vp", "node", "npm", "npx", "pnpm", "yarn", "bun", "bunx"] {
            link(&data.join("current/bin/vp"), &data.join("bin").join(bin));
        }
        scan(Catalog::builtin(), &machine)
    };
    type Seen = (
        SourceKind,
        Option<String>,
        Option<String>,
        bool,
        bool,
        Standing,
    );
    let seen = |report: &Report, id: &str| -> Vec<Seen> {
        let all = instances(report, id).iter();
        all.map(|i| {
            let manager = i.manager.clone();
            (
                i.source,
                manager,
                i.version.clone(),
                i.held,
                i.active,
                i.standing,
            )
        })
        .collect()
    };
    let text = |text: &str| Some(text.to_string());
    let node_js = || text("Node.js");
    use SourceKind::{Manager, Npm, VitePlus};
    use Standing::{OtherSource, ReadOnly, Recommended};

    // Vite+ keeps one of each. The user set Bun 1.4.5 as Vite+'s default.
    let report = lay_out(
        r#"{"npm": [{"version": "12.2.3", "current": false, "default": false}],
            "pnpm": [],
            "yarn": [{"version": "4.19.0", "current": false, "default": false}],
            "bun": [{"version": "1.4.5", "current": false, "default": true}]}"#,
        kept(true, true, true),
        true,
        "managed",
    );
    assert_eq!(
        seen(&report, "npm"),
        [(VitePlus, None, text("12.2.3"), false, true, Recommended)]
    );
    assert_eq!(
        seen(&report, "yarn"),
        [
            (VitePlus, None, text("4.19.0"), false, true, Recommended),
            (Manager, node_js(), None, false, false, ReadOnly)
        ]
    );
    assert_eq!(
        seen(&report, "bun"),
        [
            (VitePlus, None, text("1.4.5"), true, true, Recommended),
            (Npm, None, text("1.4.4"), false, false, OtherSource)
        ]
    );
    assert!(report.tools.iter().all(|tool| tool.id != "pnpm"));
    assert!(pending(&report).is_empty());

    // Vite+ keeps no npm and no Yarn. Its `npm` runs the npm of its Node.js, which belongs to that
    // Node.js. Its `yarn` would download a Yarn: Corepack's runs.
    let none = r#"{"npm": [], "pnpm": [], "yarn": [], "bun": []}"#;
    let report = lay_out(none, kept(false, false, false), true, "managed");
    assert_eq!(
        seen(&report, "npm"),
        [(Manager, node_js(), text("11.21.3"), false, true, ReadOnly)]
    );
    assert_eq!(
        seen(&report, "yarn"),
        [(Manager, node_js(), None, false, true, ReadOnly)]
    );
    assert_eq!(
        seen(&report, "bun"),
        [(Npm, None, text("1.4.4"), false, true, OtherSource)]
    );
    // Vite+'s `yarn` and `bun` would download the version `vp env current` names. Its `npm` runs
    // the npm of its Node.js.
    assert_eq!(pending(&report), [("bun", "1.4.5"), ("yarn", "4.19.0")]);

    // Its Node.js is not downloaded yet, or the shims run another Node.js first: its `npm` runs
    // no npm of Vite+'s.
    for (installed, mode) in [(false, "managed"), (true, "system_first")] {
        let report = lay_out(none, kept(false, false, false), installed, mode);
        assert!(report.tools.iter().all(|tool| tool.id != "npm"), "{mode}");
    }
}

#[test]
fn bun_from_its_script_is_found_where_the_script_puts_it() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path().canonicalize().unwrap();
    let home = base.join("home");
    executable(&home.join(".bun/bin/bun"), "1.4.5");
    // The script adds `~/.bun/bin` to the shell's profile, which this PATH has not read yet. The
    // Homebrew prefix is empty, so a `bun` in the machine's own Homebrew stays out.
    let machine = Machine {
        platform: Platform::Macos,
        arch: Arch::Arm64,
        home: home.clone(),
        path: vec![],
        pathext: Vec::new(),
        env: BTreeMap::from([(
            "HOMEBREW_PREFIX".to_string(),
            base.join("brew").display().to_string(),
        )]),
    };
    let report = scan(Catalog::builtin(), &machine);
    assert_eq!(
        summary(&report, "bun"),
        [(
            SourceKind::Script,
            None,
            Some("1.4.5"),
            Standing::Recommended,
            false
        )]
    );
    let bun = report.tools.iter().find(|tool| tool.id == "bun").unwrap();
    assert_eq!(bun.recipe_source, Some(SourceKind::VitePlus));
}

#[test]
fn go_from_its_own_package_is_found_off_path() {
    // Go's package adds `/usr/local/go/bin` to PATH through `/etc/paths.d`: a window started from
    // the Dock does not have it.
    let root = tempfile::tempdir().unwrap();
    let base = root.path().canonicalize().unwrap();
    let go = base.join("usr/local/go");
    executable(&go.join("bin/go"), "go version go1.27.5 darwin/arm64");
    executable(&go.join("bin/gofmt"), "gofmt, not asked");
    let mut env = homebrew_in(&base.join("brew"));
    env.insert("GOROOT".to_string(), go.display().to_string());
    let machine = Machine {
        platform: Platform::Macos,
        arch: Arch::Arm64,
        home: base.join("home"),
        path: vec![base.join("system")],
        pathext: Vec::new(),
        env,
    };
    let report = scan(Catalog::builtin(), &machine);
    let version = Some("1.27.5");
    let from_the_package = (
        SourceKind::Unknown,
        None,
        version,
        Standing::ReadOnly,
        false,
    );
    assert_eq!(summary(&report, "go"), [from_the_package]);
    let instance = &instances(&report, "go")[0];
    assert_eq!(instance.path, Some(go.join("bin/go")));
    assert!(!instance.on_path);
    // `gofmt` beside it is Go's too.
    let beside = |stray: &toolup_core::outside::Stray| stray.path.starts_with(&go);
    assert!(!report.strays.iter().any(beside), "{:?}", report.strays);
}
