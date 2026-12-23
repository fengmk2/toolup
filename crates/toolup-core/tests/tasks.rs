//! Plans, the update check and the task runner, on a machine built in a temporary directory.
//! `brew`, `sh`, `npm`, `cargo`, `uv` and the tools are shell scripts that act the part: nothing
//! here installs software or reaches the network.
#![cfg(unix)]

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{executable, formula, link, script, write};
use toolup_core::catalog::{FILES, Text};
use toolup_core::history::History;
use toolup_core::latest::{self, Web};
use toolup_core::machine::Arch;
use toolup_core::rules::{self, Choice, Rule};
use toolup_core::scan::{Standing, ToolReport};
use toolup_core::tasks::{
    Action, Event, Plan, Refusal, Replaced, Request, Status, Step, again, plan,
};
use toolup_core::{Catalog, Machine, Platform, Report, SourceKind, Tasks, scan};

const BREW: &str = r#"prefix="${0%/bin/brew}"
echo "$*" >> "$prefix/calls"
case "$1 $2" in
  "outdated --formula")
    if [ -z "$4" ]; then
      cat "$prefix/outdated.json" || exit 1
    elif grep -qx "${4%/*}" "$prefix/trusted" 2>/dev/null; then
      echo '{"formulae": [], "casks": []}'
    else
      # Homebrew 7 loads a formula from another tap only when the user trusts the tap.
      echo "Error: Refusing to load formula $4 from untrusted tap ${4%/*}." >&2
      echo "Run \`brew trust --formula $4\` or \`brew trust ${4%/*}\` to trust it." >&2
      exit 1
    fi ;;
  "outdated --cask")
    # Homebrew names a cask by its last part, and lists nothing for one that is up to date.
    if [ -e "$prefix/untrusted" ]; then
      echo "Error: Refusing to load cask $4 from untrusted tap ${4%/*}." >&2
      exit 1
    fi
    cat "$prefix/casks.json" ;;
  "install --cask")
    app="${prefix%/*}/Applications/Codiff.app/Contents/Resources/app/bin/codiff-app"
    room="$prefix/Caskroom/codiff"
    mkdir -p "${app%/*}" "$prefix/Cellar" "$room/.metadata" "$room/2.0.0"
    printf '#!/bin/sh\necho codiff v2.0.0\n' > "$app"
    chmod +x "$app"
    echo '{"source": {"tap": "nkzw-tech/tap", "version": "2.0.0"}, "uninstall_artifacts": [{"binary": ["'"$app"'", {"target": "codiff"}]}]}' > "$room/.metadata/INSTALL_RECEIPT.json"
    ln -s "$app" "$prefix/bin/codiff" ;;
  "uninstall --cask")
    rm -rf "$prefix/Caskroom/$3" "${prefix%/*}/Applications/Codiff.app" "$prefix/bin/$3" ;;
  "install fd")
    echo "==> Fetching fd"
    printf '\033[1;32m==>\033[0m Pouring fd--10.3.0.arm64_tahoe.bottle.tar.gz\r\n'
    mkdir -p "$prefix/Cellar/fd/10.3.0/bin" "$prefix/opt"
    printf '#!/bin/sh\necho fd 10.3.0\n' > "$prefix/Cellar/fd/10.3.0/bin/fd"
    chmod +x "$prefix/Cellar/fd/10.3.0/bin/fd"
    echo '{"installed_on_request": true}' > "$prefix/Cellar/fd/10.3.0/INSTALL_RECEIPT.json"
    ln -s "$prefix/Cellar/fd/10.3.0" "$prefix/opt/fd"
    ln -s "$prefix/Cellar/fd/10.3.0/bin/fd" "$prefix/bin/fd" ;;
  "uninstall fd")
    rm -rf "$prefix/Cellar/fd" "$prefix/opt/fd" "$prefix/bin/fd"
    echo "Uninstalling $prefix/Cellar/fd/10.3.0... (14 files, 2.9MB)" ;;
  "uninstall node")
    rm -rf "$prefix/Cellar/node" "$prefix/opt/node" "$prefix/bin/node"
    echo "Uninstalling $prefix/Cellar/node/25.2.1... (2,016 files, 75MB)" ;;
  "uninstall uv")
    rm -rf "$prefix/Cellar/uv" "$prefix/opt/uv" "$prefix/bin/uv" "$prefix/bin/uvx"
    echo "Uninstalling $prefix/Cellar/uv/0.9.8_1... (14 files, 40MB)" ;;
  "install broken")
    echo "==> Fetching broken"
    echo 'Error: No available formula with the name "broken".' >&2
    exit 1 ;;
  "upgrade slow")
    echo "==> Upgrading slow"
    sleep 60 &
    echo $! > "$prefix/slow.pid"
    wait ;;
  "upgrade first")
    echo "start first" >> "$prefix/order"
    # A task of another source runs meanwhile.
    tries=0
    until [ -e "$prefix/other-source-ran" ]; do
      tries=$((tries + 1))
      [ "$tries" -gt 100 ] && exit 1
      sleep 0.1
    done
    echo "end first" >> "$prefix/order" ;;
  "upgrade "*)
    echo "start $2" >> "$prefix/order"
    echo "end $2" >> "$prefix/order" ;;
esac"#;

/// The official installer of uv, as far as these tests care: it puts `uv` and `uvx` in place.
const SH: &str = r#"echo "sh $*" >> "$HOME/calls"
echo "installing uv to $HOME/.local/bin"
mkdir -p "$HOME/.local/bin"
printf '#!/bin/sh\nPATH=/bin:/usr/bin\necho "$0 $*" >> "$HOME/calls"\necho "uv 0.13.13 (abc 2026-12-01)"\n' > "$HOME/.local/bin/uv"
cp "$HOME/.local/bin/uv" "$HOME/.local/bin/uvx"
chmod +x "$HOME/.local/bin/uv" "$HOME/.local/bin/uvx""#;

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

    /// What the test asked the program that logs at `at`. A scan asks Homebrew its version, which
    /// changes nothing, so that call is left out.
    fn calls(&self, at: &Path) -> Vec<String> {
        let text = std::fs::read_to_string(at.join("calls")).unwrap_or_default();
        let asked = text.lines().filter(|call| *call != "--version");
        asked.map(str::to_string).collect()
    }
}

/// The tool `id` in `report`.
fn found<'a>(report: &'a Report, id: &str) -> &'a ToolReport {
    let ids: Vec<&str> = report.tools.iter().map(|tool| tool.id.as_str()).collect();
    let tool = report.tools.iter().find(|tool| tool.id == id);
    tool.unwrap_or_else(|| panic!("the report has no {id}, only {ids:?}"))
}

/// The ids of the tools in `report`.
fn ids(report: &Report) -> Vec<&str> {
    report.tools.iter().map(|tool| tool.id.as_str()).collect()
}

/// A Mac with Homebrew and nothing from the catalog but what `tools` adds.
fn fixture(tools: impl FnOnce(&Path, &Path)) -> Fixture {
    let root = tempfile::tempdir().unwrap();
    // The scan compares real paths, and the temporary directory may sit behind a link.
    let base = root.path().canonicalize().unwrap();
    let (home, brew) = (base.join("home"), base.join("brew"));
    script(&brew.join("bin/brew"), BREW);
    script(&base.join("system/sh"), SH);
    std::fs::create_dir_all(&home).unwrap();
    tools(&home, &brew);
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

/// uv from its install script and from Homebrew, ripgrep and jq from Homebrew, rustup from its
/// script, bacon from cargo, and node from a version manager.
fn developer(home: &Path, brew: &Path) {
    let tool = |path: PathBuf, version: &str| {
        script(
            &path,
            &format!("echo \"$0 $*\" >> \"$HOME/calls\"\necho '{version}'"),
        );
    };
    tool(home.join(".local/bin/uv"), "uv 0.9.9 (abc 2026-11-20)");
    tool(home.join(".local/bin/uvx"), "uvx 0.9.9 (abc 2026-11-20)");
    tool(
        home.join(".cargo/bin/rustup"),
        "rustup 1.29.3 (e4f3ad6f8 2026-10-28)",
    );
    tool(home.join(".cargo/bin/bacon"), "bacon 3.20.1");
    write(
        &home.join(".cargo/.crates2.json"),
        r#"{"installs": {"bacon 3.20.1 (registry+https://github.com/rust-lang/crates.io-index)": {"bins": ["bacon"]}}}"#,
    );
    tool(
        home.join(".nvm/versions/node/v26.14.0/bin/node"),
        "v26.14.0",
    );
    common::link(
        &home.join(".nvm/versions/node/v26.14.0/bin/node"),
        &home.join(".local/bin/node"),
    );
    formula(brew, "uv", "0.9.8_1", &["uv", "uvx"], true);
    formula(brew, "ripgrep", "15.1.0", &["rg"], true);
    formula(brew, "jq", "1.8.2", &["jq"], true);
    formula(brew, "gh", "2.103.3", &["gh"], true);
}

fn request(action: Action, tool: &str, instance: Option<usize>) -> Request {
    Request {
        action,
        tool: tool.to_string(),
        instance,
        path: None,
        recipe: None,
    }
}

/// The place of the tool's installation from `source` in the report.
fn instance(report: &Report, tool: &str, source: SourceKind) -> Option<usize> {
    let found = report.tools.iter().find(|found| found.id == tool)?;
    found
        .instances
        .iter()
        .position(|instance| instance.source == source)
}

fn lines(plan: &Plan) -> Vec<String> {
    plan.steps.iter().map(Step::line).collect()
}

#[test]
fn a_plan_lists_the_commands_before_anything_runs() {
    let fixture = fixture(developer);
    let (catalog, machine, report) = (Catalog::builtin(), &fixture.machine, fixture.scan());
    let planned = |action: Action, tool: &str, source: Option<SourceKind>| {
        let instance = source.and_then(|source| instance(&report, tool, source));
        plan(catalog, machine, &report, &request(action, tool, instance))
    };
    let home = fixture.home.display();
    use Action::*;

    // Install: the catalog's method for this platform.
    let fd = planned(Install, "fd", None).unwrap();
    assert_eq!(
        (fd.source, lines(&fd)),
        (SourceKind::Homebrew, vec!["brew install fd".to_string()])
    );
    assert_eq!(
        planned(Install, "ripgrep", None),
        Err(Refusal::AlreadyInstalled)
    );
    // Git's download page lists Homebrew first for macOS.
    let git = planned(Install, "git", None).unwrap();
    assert_eq!(
        (git.source, lines(&git)),
        (SourceKind::Homebrew, vec!["brew install git".to_string()])
    );
    // Node.js on a machine without Vite+: the recommended method installs Vite+ first, by its
    // script, and runs the `vp` that script puts in place.
    let node = planned(Install, "node", None).unwrap();
    let vp = format!("{home}/.local/share/vite-plus/bin/vp");
    assert_eq!(
        (node.source, node.recipe, lines(&node)),
        (
            SourceKind::VitePlus,
            Some(0),
            vec![
                "sh -c 'curl -fsSL https://vite.plus | bash'".to_string(),
                format!("{vp} env on node"),
                format!("{vp} env install lts"),
            ]
        )
    );
    let gemini = planned(Install, "gemini-cli", None).unwrap();
    assert_eq!(
        (gemini.source, lines(&gemini)),
        (
            SourceKind::Npm,
            vec!["npm install -g @google/gemini-cli".to_string()]
        )
    );
    assert_eq!(
        planned(Install, "no-such-tool", None),
        Err(Refusal::UnknownTool)
    );

    // Update and uninstall: through the source of the installation. A tool's own command runs
    // the executable of that installation, whatever PATH would pick.
    let uv = planned(Update, "uv", Some(SourceKind::Script)).unwrap();
    assert_eq!(
        (uv.source, lines(&uv)),
        (
            SourceKind::Script,
            vec![format!("{home}/.local/bin/uv self update")]
        )
    );
    let uv = planned(Update, "uv", Some(SourceKind::Homebrew)).unwrap();
    assert_eq!(
        (uv.source, lines(&uv)),
        (SourceKind::Homebrew, vec!["brew upgrade uv".to_string()])
    );
    let uv = planned(Uninstall, "uv", Some(SourceKind::Script)).unwrap();
    assert_eq!(
        uv.steps,
        [
            Step::Remove {
                path: fixture.home.join(".local/bin/uv")
            },
            Step::Remove {
                path: fixture.home.join(".local/bin/uvx")
            }
        ]
    );
    let rustup = planned(Uninstall, "rustup", Some(SourceKind::Script)).unwrap();
    assert_eq!(
        lines(&rustup),
        [format!("{home}/.cargo/bin/rustup self uninstall -y")]
    );
    let jq = planned(Uninstall, "jq", Some(SourceKind::Homebrew)).unwrap();
    assert_eq!(lines(&jq), ["brew uninstall jq"]);
    // The catalog says what rustup's own uninstall command deletes, for the user to read.
    assert_eq!(
        rustup.also_deletes,
        [fixture.home.join(".cargo"), fixture.home.join(".rustup")]
    );
    assert!(jq.also_deletes.is_empty());

    // What Toolup shows and does not change.
    assert_eq!(
        planned(Update, "node", Some(SourceKind::Manager)),
        Err(Refusal::ReadOnly)
    );
    let bacon = planned(Update, "bacon", Some(SourceKind::Cargo)).unwrap();
    assert_eq!(
        (bacon.source, lines(&bacon)),
        (
            SourceKind::Cargo,
            vec!["cargo install --locked bacon".to_string()]
        )
    );
    assert_eq!(planned(Update, "uv", None), Err(Refusal::NoInstance));
    assert_eq!(
        plan(catalog, machine, &report, &request(Update, "uv", Some(9))),
        Err(Refusal::NoInstance)
    );
}

#[test]
fn installing_needs_the_tools_the_recipe_requires() {
    let fixture = fixture(|_, _| {});
    let report = fixture.scan();
    let planned = plan(
        Catalog::builtin(),
        &fixture.machine,
        &report,
        &request(Action::Install, "pre-commit", None),
    );
    assert_eq!(
        planned,
        Err(Refusal::Requires {
            tools: vec!["uv".to_string()]
        })
    );

    // Git on Linux comes from the distribution, through a package manager that needs root.
    let linux = Machine {
        platform: Platform::Linux,
        ..fixture.machine.clone()
    };
    let planned = plan(
        Catalog::builtin(),
        &linux,
        &report,
        &request(Action::Install, "git", None),
    );
    assert_eq!(planned, Err(Refusal::NoRecipe));
}

#[test]
fn winget_installs_updates_and_uninstalls_its_packages() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path().canonicalize().unwrap();
    let local = base.join("AppData/Local");
    let machine = Machine {
        platform: Platform::Windows,
        arch: Arch::X64,
        home: base.join("home"),
        path: Vec::new(),
        pathext: vec![".exe".to_string()],
        env: BTreeMap::from([("LOCALAPPDATA".to_string(), local.display().to_string())]),
    };
    let planned = |report: &Report, action, tool, instance| {
        let request = request(action, tool, instance);
        let plan = plan(Catalog::builtin(), &machine, report, &request)?;
        Ok((plan.source, lines(&plan)))
    };
    let winget = |words: &str| {
        Ok((
            SourceKind::Winget,
            vec![format!("winget {words} --silent --disable-interactivity")],
        ))
    };

    // An install asks for the installer that installs for the current user.
    let report = scan(Catalog::builtin(), &machine);
    for (tool, id) in [
        ("jq", "jqlang.jq"),
        ("git", "Git.Git"),
        ("gh", "GitHub.cli"),
    ] {
        assert_eq!(
            planned(&report, Action::Install, tool, None),
            winget(&format!(
                "install --id {id} --exact --source winget --scope user"
            )),
            "{tool}"
        );
    }

    // jq, once WinGet installed it. An update or an uninstall finds it in whatever scope it is.
    let package = local
        .join("Microsoft/WinGet/Packages/jqlang.jq_Microsoft.Winget.Source_8wekyb3d8bbwe/jq.exe");
    executable(&package, "jq-1.8.2");
    link(&package, &local.join("Microsoft/WinGet/Links/jq.exe"));
    let report = scan(Catalog::builtin(), &machine);
    let jq = instance(&report, "jq", SourceKind::Winget);
    assert!(jq.is_some(), "{:?}", found(&report, "jq").instances);
    assert_eq!(
        planned(&report, Action::Install, "jq", None),
        Err(Refusal::AlreadyInstalled)
    );
    assert_eq!(
        planned(&report, Action::Update, "jq", jq),
        winget("upgrade --id jqlang.jq --exact --source winget")
    );
    assert_eq!(
        planned(&report, Action::Uninstall, "jq", jq),
        winget("uninstall --id jqlang.jq --exact --source winget")
    );
}

#[test]
fn scoop_installs_updates_and_uninstalls_its_apps() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().canonicalize().unwrap().join("home");
    let scoop = home.join("scoop");
    let machine = Machine {
        platform: Platform::Windows,
        arch: Arch::X64,
        home: home.clone(),
        path: vec![scoop.join("shims")],
        pathext: vec![".exe".to_string()],
        env: BTreeMap::new(),
    };
    // ripgrep and bat through Scoop, bat from the extras bucket.
    let recipe = |id: &str, scoop: &str| {
        let text = FILES
            .iter()
            .find(|(name, _)| *name == format!("{id}.toml"))
            .unwrap()
            .1;
        let (start, end) = (
            text.find("[[recipe]]\nplatforms = [\"windows\"]").unwrap(),
            text.len(),
        );
        let windows = &text[start..end];
        let end = windows[1..]
            .find("[[recipe]]")
            .map_or(windows.len(), |at| at + 1);
        text.replace(&windows[..end], &format!("[[recipe]]\nplatforms = [\"windows\"]\nsource = \"scoop\"\n{scoop}\ndocs = \"https://scoop.sh\"\n\n[recipe.reason]\nen = \"Scoop.\"\nzh = \"Scoop。\"\n\n"))
    };
    let files = [
        (
            "homebrew.toml".to_string(),
            FILES
                .iter()
                .find(|(name, _)| *name == "homebrew.toml")
                .unwrap()
                .1
                .to_string(),
        ),
        (
            "ripgrep.toml".to_string(),
            recipe("ripgrep", "package = \"ripgrep\""),
        ),
        (
            "bat.toml".to_string(),
            recipe("bat", "package = \"bat\"\nbucket = \"extras\""),
        ),
    ];
    let (catalog, problems) = Catalog::parse(
        files
            .iter()
            .map(|(name, text)| (name.as_str(), text.as_str())),
    );
    assert!(problems.is_empty(), "{problems:?}");
    let planned = |report: &Report, action, tool, instance| {
        let plan = plan(&catalog, &machine, report, &request(action, tool, instance))?;
        Ok((plan.source, lines(&plan)))
    };
    let scoop_does = |lines: &[&str]| {
        Ok((
            SourceKind::Scoop,
            lines
                .iter()
                .map(|line| line.to_string())
                .collect::<Vec<_>>(),
        ))
    };

    // An app from another bucket adds the bucket first, once.
    let report = scan(&catalog, &machine);
    assert_eq!(
        planned(&report, Action::Install, "ripgrep", None),
        scoop_does(&["scoop install ripgrep"])
    );
    assert_eq!(
        planned(&report, Action::Install, "bat", None),
        scoop_does(&["scoop bucket add extras", "scoop install extras/bat"])
    );
    std::fs::create_dir_all(scoop.join("buckets/extras/bucket")).unwrap();
    assert_eq!(
        planned(&report, Action::Install, "bat", None),
        scoop_does(&["scoop install extras/bat"])
    );

    // ripgrep, once Scoop installed it: its shim names the executable in the app's directory.
    let rg = scoop.join("apps/ripgrep/15.0.0/rg.exe");
    executable(&rg, "ripgrep 15.0.0");
    executable(&scoop.join("shims/rg.exe"), "ripgrep 15.0.0");
    write(
        &scoop.join("shims/rg.shim"),
        &format!("path = \"{}\"\n", rg.display()),
    );
    write(
        &scoop.join("apps/ripgrep/current/install.json"),
        r#"{"bucket": "main"}"#,
    );
    write(
        &scoop.join("buckets/main/bucket/ripgrep.json"),
        r#"{"version": "15.1.0"}"#,
    );
    let report = scan(&catalog, &machine);
    let ripgrep = instance(&report, "ripgrep", SourceKind::Scoop);
    assert!(
        ripgrep.is_some(),
        "{:?}",
        found(&report, "ripgrep").instances
    );
    assert_eq!(
        planned(&report, Action::Install, "ripgrep", None),
        Err(Refusal::AlreadyInstalled)
    );
    assert_eq!(
        planned(&report, Action::Update, "ripgrep", ripgrep),
        scoop_does(&["scoop update ripgrep"])
    );
    assert_eq!(
        planned(&report, Action::Uninstall, "ripgrep", ripgrep),
        scoop_does(&["scoop uninstall ripgrep"])
    );

    // The update check reads the app's bucket.
    let report = latest::check(report, &catalog, &machine, &Pages(&[]));
    assert_eq!(
        checked(&report, "ripgrep"),
        [(SourceKind::Scoop, Some("15.0.0"), Some("15.1.0"), true)]
    );
}

#[test]
fn installing_through_homebrew_needs_homebrew() {
    // A Mac without Homebrew: `brew install` could only fail, so the app asks for Homebrew first.
    let fixture = fixture(|_, _| {});
    std::fs::remove_file(fixture.brew.join("bin/brew")).unwrap();
    let report = fixture.scan();
    for tool in ["bat", "fd", "gh", "git", "jq", "ripgrep"] {
        assert_eq!(
            plan(
                Catalog::builtin(),
                &fixture.machine,
                &report,
                &request(Action::Install, tool, None),
            ),
            Err(Refusal::Requires {
                tools: vec!["homebrew".to_string()]
            }),
            "{tool}"
        );
    }
}

#[test]
fn homebrew_updates_itself_and_leaves_installing_to_its_installer() {
    // Homebrew six commits past its 7.0.21 tag, as a developer's checkout is.
    const HOMEBREW: &str = r#"prefix="${0%/bin/brew}"
echo "$*" >> "$prefix/calls"
case "$*" in
  "--version") echo "Homebrew 7.0.21-6-gd0bf59d" ;;
  "update") echo "Updated Homebrew from 7.0.21 to 7.0.22." ;;
esac"#;
    let fixture = fixture(|_, brew| script(&brew.join("bin/brew"), HOMEBREW));
    let checked = |pages: &'static [(&'static str, &'static str)]| {
        latest::check(
            fixture.scan(),
            Catalog::builtin(),
            &fixture.machine,
            &Pages(pages),
        )
    };

    // The installer put it there: Toolup counts it as the recipe's, and asks GitHub for the
    // latest release. The checkout is not behind the tag it started from.
    let report = checked(&[HOMEBREW_RELEASE]);
    let brew = &found(&report, "homebrew").instances[0];
    assert_eq!(
        (brew.source, brew.standing, brew.version.as_deref()),
        (
            SourceKind::Script,
            Standing::Recommended,
            Some("7.0.21-6-gd0bf59d")
        )
    );
    assert_eq!(
        (brew.latest.as_deref(), brew.outdated),
        (Some("7.0.21"), false)
    );
    let report = checked(&[(
        HOMEBREW_RELEASE.0,
        "https://github.com/Homebrew/brew/releases/tag/7.0.22",
    )]);
    let brew = &found(&report, "homebrew").instances[0];
    assert_eq!(
        (brew.latest.as_deref(), brew.outdated),
        (Some("7.0.22"), true)
    );

    // `brew update` updates it, with Homebrew's own executable.
    let planned = |action: Action| {
        plan(
            Catalog::builtin(),
            &fixture.machine,
            &report,
            &request(action, "homebrew", Some(0)),
        )
    };
    let update = planned(Action::Update).unwrap();
    assert_eq!(
        lines(&update),
        [format!(
            "{} update",
            fixture.brew.join("bin/brew").display()
        )]
    );
    let tasks = Arc::new(Tasks::default());
    let id = tasks.start(update, fixture.machine.clone());
    let told = follow(&tasks).remove(&id).unwrap();
    assert_eq!(told.statuses.last(), Some(&Status::Succeeded), "{told:?}");
    assert_eq!(fixture.calls(&fixture.brew), ["update"]);

    // Its installer and its uninstaller ask for an administrator password: Toolup runs neither.
    assert_eq!(planned(Action::Uninstall), Err(Refusal::NoRecipe));
    std::fs::remove_file(fixture.brew.join("bin/brew")).unwrap();
    let report = fixture.scan();
    assert_eq!(
        plan(
            Catalog::builtin(),
            &fixture.machine,
            &report,
            &request(Action::Install, "homebrew", None),
        ),
        Err(Refusal::NoRecipe)
    );

    // Homebrew does not run on Windows: nothing installs it there.
    let windows = Machine {
        platform: Platform::Windows,
        ..fixture.machine.clone()
    };
    assert_eq!(
        plan(
            Catalog::builtin(),
            &windows,
            &report,
            &request(Action::Install, "homebrew", None),
        ),
        Err(Refusal::NoRecipe)
    );
}

/// Where GitHub sends a request for Homebrew's latest release.
const HOMEBREW_RELEASE: (&str, &str) = (
    "https://github.com/Homebrew/brew/releases/latest",
    "https://github.com/Homebrew/brew/releases/tag/7.0.21",
);

/// The crates.io index of bacon: one line per release. 3.27.0 was yanked, and 3.28.0-rc.1 is a
/// pre-release.
const BACON_INDEX: (&str, &str) = (
    "https://index.crates.io/ba/co/bacon",
    r#"{"name":"bacon","vers":"3.9.1","deps":[],"yanked":false}
{"name":"bacon","vers":"3.26.0","deps":[],"yanked":false}
{"name":"bacon","vers":"3.27.0","deps":[],"yanked":true}
{"name":"bacon","vers":"3.28.0-rc.1","deps":[],"yanked":false}
"#,
);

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

/// (source, version, latest, outdated)
type Checked<'a> = (SourceKind, Option<&'a str>, Option<&'a str>, bool);

fn checked<'a>(report: &'a Report, tool: &str) -> Vec<Checked<'a>> {
    let found = report.tools.iter().find(|found| found.id == tool).unwrap();
    let row = |i: &'a toolup_core::scan::Instance| {
        (
            i.source,
            i.version.as_deref(),
            i.latest.as_deref(),
            i.outdated,
        )
    };
    found.instances.iter().map(row).collect()
}

#[test]
fn the_update_check_asks_each_source_for_its_latest_version() {
    let fixture = fixture(developer);
    write(
        &fixture.brew.join("outdated.json"),
        r#"{"formulae": [
            {"name": "ripgrep", "installed_versions": ["15.1.0"], "current_version": "16.0.0", "pinned": false},
            {"name": "uv", "installed_versions": ["0.9.8_1"], "current_version": "0.13.13_1", "pinned": false},
            {"name": "gh", "installed_versions": ["2.103.3"], "current_version": "2.106.1", "pinned": true, "pinned_version": "2.103.3"}
        ], "casks": []}"#,
    );
    let web = Pages(&[
        HOMEBREW_RELEASE,
        (
            "https://github.com/astral-sh/uv/releases/latest",
            "https://github.com/astral-sh/uv/releases/tag/0.13.13",
        ),
        (
            "https://static.rust-lang.org/rustup/release-stable.toml",
            "schema-version = '1'\nversion = '1.29.3'\n",
        ),
        BACON_INDEX,
    ]);
    let report = latest::check(fixture.scan(), Catalog::builtin(), &fixture.machine, &web);
    assert!(report.checked);
    assert_eq!(report.problems, Vec::<String>::new());
    assert_eq!(
        fixture.calls(&fixture.brew),
        ["outdated --formula --json=v2"]
    );

    use SourceKind::*;
    assert_eq!(
        checked(&report, "uv"),
        [
            (Script, Some("0.9.9"), Some("0.13.13"), true),
            (Homebrew, Some("0.9.8"), Some("0.13.13"), true)
        ]
    );
    assert_eq!(
        checked(&report, "rustup"),
        [(Script, Some("1.29.3"), Some("1.29.3"), false)]
    );
    assert_eq!(
        checked(&report, "ripgrep"),
        [(Homebrew, Some("15.1.0"), Some("16.0.0"), true)]
    );
    // Homebrew offers nothing newer for jq. gh is pinned there, so it stays as it is.
    assert_eq!(
        checked(&report, "jq"),
        [(Homebrew, Some("1.8.2"), Some("1.8.2"), false)]
    );
    assert_eq!(
        checked(&report, "gh"),
        [(Homebrew, Some("2.103.3"), Some("2.103.3"), false)]
    );
    // cargo installs from crates.io, so its index answers for a crate: the newest release that
    // is neither yanked nor a pre-release.
    assert_eq!(
        checked(&report, "bacon"),
        [(Cargo, Some("3.20.1"), Some("3.26.0"), true)]
    );
    // An installation Toolup does not manage.
    assert_eq!(
        checked(&report, "node"),
        [(Manager, Some("26.14.0"), None, false)]
    );

    // The report goes to the interface and comes back with a request.
    let json = serde_json::to_string(&report).unwrap();
    let back: Report = serde_json::from_str(&json).unwrap();
    assert_eq!(checked(&back, "uv"), checked(&report, "uv"));
}

#[test]
fn the_update_check_says_what_it_could_not_find_out() {
    // No `outdated.json`: the fake brew fails. No pages: the network fails.
    let fixture = fixture(developer);
    let report = latest::check(
        fixture.scan(),
        Catalog::builtin(),
        &fixture.machine,
        &Pages(&[]),
    );
    assert!(report.checked);
    assert_eq!(report.problems.len(), 5, "{:?}", report.problems);
    assert!(
        report.problems[0].starts_with("Homebrew: `brew outdated` printed no JSON"),
        "{:?}",
        report.problems
    );
    assert_eq!(
        report.problems[1..],
        [
            "bacon: no page at https://index.crates.io/ba/co/bacon",
            "Homebrew: no page at https://github.com/Homebrew/brew/releases/latest",
            "rustup: no page at https://static.rust-lang.org/rustup/release-stable.toml",
            "uv: no page at https://github.com/astral-sh/uv/releases/latest"
        ]
    );
    assert_eq!(
        checked(&report, "ripgrep"),
        [(SourceKind::Homebrew, Some("15.1.0"), None, false)]
    );
    assert_eq!(
        checked(&report, "uv")[0],
        (SourceKind::Script, Some("0.9.9"), None, false)
    );
}

/// A formula from `tap`, with its executables linked into `bin`. Homebrew names the tap in the
/// keg's receipt.
fn formula_from(brew: &Path, tap: &str, name: &str, keg: &str, bins: &[&str]) {
    formula(brew, name, keg, bins, true);
    write(
        &brew
            .join("Cellar")
            .join(name)
            .join(keg)
            .join("INSTALL_RECEIPT.json"),
        &format!(r#"{{"installed_on_request": true, "source": {{"tap": "{tap}"}}}}"#),
    );
}

#[test]
fn the_update_check_says_when_homebrew_does_not_trust_a_formulas_tap() {
    // Homebrew 7 loads a formula from another tap only when the user trusts the tap.
    // `brew outdated` leaves out the others without a word, as it leaves out a formula with no
    // newer version.
    let fixture = fixture(|_, brew| {
        formula_from(brew, "homebrew/core", "jq", "1.8.2", &["jq"]);
        formula_from(brew, "friend/tools", "fd", "10.3.0", &["fd"]);
        formula_from(brew, "someone/tools", "ripgrep", "15.1.0", &["rg"]);
    });
    write(&fixture.brew.join("trusted"), "friend/tools\n");
    write(
        &fixture.brew.join("outdated.json"),
        r#"{"formulae": [], "casks": []}"#,
    );
    let report = latest::check(
        fixture.scan(),
        Catalog::builtin(),
        &fixture.machine,
        &Pages(&[HOMEBREW_RELEASE]),
    );

    use SourceKind::Homebrew;
    assert_eq!(
        checked(&report, "jq"),
        [(Homebrew, Some("1.8.2"), Some("1.8.2"), false)]
    );
    assert_eq!(
        checked(&report, "fd"),
        [(Homebrew, Some("10.3.0"), Some("10.3.0"), false)]
    );
    // Homebrew did not say whether ripgrep has a newer version, and the report says why.
    assert_eq!(
        checked(&report, "ripgrep"),
        [(Homebrew, Some("15.1.0"), None, false)]
    );
    assert_eq!(report.problems.len(), 1, "{:?}", report.problems);
    let problem = &report.problems[0];
    assert!(problem.starts_with("ripgrep: "), "{problem}");
    assert!(problem.contains("untrusted tap someone/tools"), "{problem}");
    assert!(problem.contains("`brew trust someone/tools`"), "{problem}");

    // A formula from homebrew/core needs no second question.
    let mut calls = fixture.calls(&fixture.brew);
    assert_eq!(calls.remove(0), "outdated --formula --json=v2");
    calls.sort();
    assert_eq!(
        calls,
        [
            "outdated --formula --json=v2 friend/tools/fd",
            "outdated --formula --json=v2 someone/tools/ripgrep"
        ]
    );
}

/// What a task did, read from the events.
#[derive(Debug, Default)]
struct Told {
    statuses: Vec<Status>,
    message: Option<String>,
    lines: Vec<String>,
    /// The task's record in the history.
    file: Option<PathBuf>,
}

/// Reads the events until every task is over, and returns what each one did, by id.
fn follow(tasks: &Tasks) -> BTreeMap<u32, Told> {
    let mut told: BTreeMap<u32, Told> = BTreeMap::new();
    let (mut cursor, started) = (0, Instant::now());
    loop {
        let (next, events) = tasks.events(cursor, Duration::from_millis(200));
        cursor = next;
        for event in events {
            match event {
                Event::Task { id, .. } => drop(told.entry(id).or_default()),
                Event::Line { id, text } => told.entry(id).or_default().lines.push(text),
                Event::Status {
                    id,
                    status,
                    message,
                    file,
                    ..
                } => {
                    let task = told.entry(id).or_default();
                    task.statuses.push(status);
                    task.message = message;
                    task.file = file;
                }
            }
        }
        let over = |task: &Told| task.statuses.last().is_some_and(|status| status.is_over());
        if !told.is_empty() && told.values().all(over) {
            return told;
        }
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the tasks did not end: {told:?}"
        );
    }
}

fn brew(action: Action, verb: &str, formula: &str) -> Plan {
    Plan {
        tool: formula.to_string(),
        name: formula.to_string(),
        action,
        source: SourceKind::Homebrew,
        steps: vec![Step::Run {
            program: "brew".to_string(),
            args: vec![verb.to_string(), formula.to_string()],
            env: Vec::new(),
            first_in_path: None,
        }],
        also_deletes: Vec::new(),
        replaces: None,
        target: None,
        path: None,
        proxy: None,
        recipe: None,
    }
}

#[test]
fn installing_and_uninstalling_through_homebrew() {
    let fixture = fixture(|_, _| {});
    let catalog = Catalog::builtin();
    let report = fixture.scan();
    // Homebrew itself, and nothing installed through it.
    assert_eq!(ids(&report), ["homebrew"]);

    let tasks = Arc::new(Tasks::default());
    let install = plan(
        catalog,
        &fixture.machine,
        &report,
        &request(Action::Install, "fd", None),
    )
    .unwrap();
    let id = tasks.start(install, fixture.machine.clone());
    let told = follow(&tasks).remove(&id).unwrap();
    assert_eq!(
        told.statuses,
        [Status::Queued, Status::Running, Status::Succeeded]
    );
    // Every command and every line it printed, without the terminal's color codes.
    assert_eq!(
        told.lines,
        [
            "$ brew install fd",
            "==> Fetching fd",
            "==> Pouring fd--10.3.0.arm64_tahoe.bottle.tar.gz"
        ]
    );

    let report = fixture.scan();
    let fd = found(&report, "fd");
    assert_eq!(
        (fd.id.as_str(), fd.instances[0].source),
        ("fd", SourceKind::Homebrew)
    );
    assert_eq!(fd.instances[0].version.as_deref(), Some("10.3.0"));

    let uninstall = plan(
        catalog,
        &fixture.machine,
        &report,
        &request(Action::Uninstall, "fd", Some(0)),
    )
    .unwrap();
    let id = tasks.start(uninstall, fixture.machine.clone());
    let told = follow(&tasks).remove(&id).unwrap();
    assert_eq!(told.statuses.last(), Some(&Status::Succeeded));
    assert_eq!(ids(&fixture.scan()), ["homebrew"]);
    assert_eq!(fixture.calls(&fixture.brew), ["install fd", "uninstall fd"]);
}

/// The recipe names the cask with its tap, which Homebrew 7 then trusts. Homebrew knows the
/// installed cask by its last part.
#[test]
fn installing_updating_and_uninstalling_a_cask() {
    let fixture = fixture(|_, _| {});
    let catalog = Catalog::builtin();
    let tasks = Arc::new(Tasks::default());
    let run = |action: Action| {
        let report = fixture.scan();
        let instance = instance(&report, "codiff", SourceKind::Homebrew);
        let request = request(action, "codiff", instance);
        let plan = plan(catalog, &fixture.machine, &report, &request).unwrap();
        let id = tasks.start(plan, fixture.machine.clone());
        let told = follow(&tasks).remove(&id).unwrap();
        assert_eq!(told.statuses.last(), Some(&Status::Succeeded), "{told:?}");
        told.lines[0].clone()
    };
    assert_eq!(
        run(Action::Install),
        "$ brew install --cask nkzw-tech/tap/codiff"
    );
    let report = fixture.scan();
    let codiff = &found(&report, "codiff").instances[0];
    assert_eq!(
        (codiff.version.as_deref(), codiff.standing),
        (Some("2.0.0"), Standing::Recommended)
    );
    assert_eq!(run(Action::Update), "$ brew upgrade --cask codiff");
    assert_eq!(run(Action::Uninstall), "$ brew uninstall --cask codiff");
    assert_eq!(ids(&fixture.scan()), ["homebrew"]);
}

/// `brew outdated --formula` leaves out casks, so the check asks about each cask by its full name.
/// Homebrew compares the version it installed: an app that updated itself may be newer.
#[test]
fn the_update_check_asks_homebrew_about_a_cask() {
    let check = |running: &str, casks: Option<&str>| {
        let fixture = fixture(|home, brew| {
            let app = home.join("Applications/codiff-app");
            executable(&app, &format!("codiff v{running}"));
            common::cask(brew, "nkzw-tech/tap", "codiff", "1.18.2", &app, "codiff");
        });
        let none = r#"{"formulae": [], "casks": []}"#;
        write(&fixture.brew.join("outdated.json"), none);
        match casks {
            Some(casks) => write(&fixture.brew.join("casks.json"), casks),
            None => write(&fixture.brew.join("untrusted"), ""),
        }
        let web = Pages(&[HOMEBREW_RELEASE]);
        let report = latest::check(fixture.scan(), Catalog::builtin(), &fixture.machine, &web);
        assert_eq!(
            fixture.calls(&fixture.brew),
            [
                "outdated --formula --json=v2",
                "outdated --cask --json=v2 nkzw-tech/tap/codiff"
            ]
        );
        let codiff = &found(&report, "codiff").instances[0];
        let told = (codiff.latest.clone(), codiff.outdated);
        (told, report.problems)
    };
    let newer = r#"{"formulae": [], "casks": [{"name": "codiff", "installed_versions": ["1.18.2"], "current_version": "2.0.0", "pinned": false}]}"#;
    let pinned = newer.replace("false", "true");
    let none = r#"{"formulae": [], "casks": []}"#;
    let told = |latest: &str, outdated: bool| ((Some(latest.to_string()), outdated), Vec::new());
    assert_eq!(check("1.18.2", Some(newer)), told("2.0.0", true));
    assert_eq!(check("2.0.0", Some(newer)), told("2.0.0", false));
    assert_eq!(check("1.18.2", Some(&pinned)), told("1.18.2", false));
    assert_eq!(check("1.18.2", Some(none)), told("1.18.2", false));

    let (told, problems) = check("1.18.2", None);
    assert_eq!(told, (None, false));
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].starts_with("Codiff: Refusing to load cask nkzw-tech/tap/codiff"),
        "{problems:?}"
    );
}

#[test]
fn installing_updating_and_uninstalling_through_the_official_script() {
    let fixture = fixture(|_, _| {});
    let catalog = Catalog::builtin();
    let tasks = Arc::new(Tasks::default());
    let run = |action: Action| {
        let report = fixture.scan();
        let instance = instance(&report, "uv", SourceKind::Script);
        let plan = plan(
            catalog,
            &fixture.machine,
            &report,
            &request(action, "uv", instance),
        )
        .unwrap();
        let id = tasks.start(plan, fixture.machine.clone());
        follow(&tasks).remove(&id).unwrap()
    };

    let told = run(Action::Install);
    assert_eq!(told.statuses.last(), Some(&Status::Succeeded), "{told:?}");
    assert_eq!(
        told.lines[0],
        "$ sh -c 'curl -LsSf https://astral.sh/uv/install.sh | sh'"
    );
    let report = fixture.scan();
    let uv = &found(&report, "uv").instances[0];
    assert_eq!(
        (uv.source, uv.version.as_deref(), uv.on_path),
        (SourceKind::Script, Some("0.13.13"), true)
    );

    let told = run(Action::Update);
    let uv = fixture.home.join(".local/bin/uv");
    assert_eq!(told.lines[0], format!("$ {} self update", uv.display()));
    assert_eq!(told.statuses.last(), Some(&Status::Succeeded));

    let told = run(Action::Uninstall);
    assert_eq!(told.statuses.last(), Some(&Status::Succeeded));
    assert_eq!(
        told.lines,
        [
            format!("removed {}", uv.display()),
            format!("removed {}", fixture.home.join(".local/bin/uvx").display())
        ]
    );
    assert!(!uv.exists());
    assert_eq!(ids(&fixture.scan()), ["homebrew"]);
}

#[test]
fn a_failed_command_stops_the_task_and_keeps_its_output() {
    let fixture = fixture(|_, _| {});
    let tasks = Arc::new(Tasks::default());
    let mut plan = brew(Action::Install, "install", "broken");
    // Never reached.
    plan.steps.push(Step::Remove {
        path: fixture.home.join(".local/bin/uv"),
    });
    let id = tasks.start(plan, fixture.machine.clone());
    let told = follow(&tasks).remove(&id).unwrap();
    assert_eq!(
        told.statuses,
        [Status::Queued, Status::Running, Status::Failed]
    );
    assert_eq!(
        told.message.as_deref(),
        Some("`brew install broken` ended with exit status: 1")
    );
    assert_eq!(told.lines.len(), 3, "{:?}", told.lines);
    assert!(
        told.lines
            .contains(&r#"Error: No available formula with the name "broken"."#.to_string())
    );

    // A command that is not there. For `winget`, App Installer may not be registered yet, and
    // Scoop installs for one user.
    for (program, said) in [
        ("pipx", "`pipx` was not found on PATH"),
        ("scoop", "Scoop is not installed for this user"),
        (
            "winget",
            "run in PowerShell: Add-AppxPackage -RegisterByFamilyName",
        ),
    ] {
        let missing = Plan {
            steps: vec![Step::Run {
                program: program.to_string(),
                args: vec![],
                env: Vec::new(),
                first_in_path: None,
            }],
            ..brew(Action::Install, "install", "x")
        };
        let id = tasks.start(missing, fixture.machine.clone());
        let told = follow(&tasks).remove(&id).unwrap();
        let message = told.message.unwrap_or_default();
        assert!(message.contains(said), "{message}");
    }
}

/// Windows PowerShell 5.1 cannot load its own modules from the module directories of PowerShell 7.
/// A task started from a PowerShell 7 terminal inherits them in `PSModulePath`, and `powershell`
/// then lacks commands such as `Get-ExecutionPolicy` and `Get-FileHash`: the install scripts of
/// uv, Vite+, Claude Code and Bun failed that way on Windows. `powershell` gets the path without
/// PowerShell 7's directories, and `pwsh` gets it as it is.
#[test]
fn windows_powershell_runs_without_the_module_directories_of_powershell_7() {
    let mut fixture = fixture(|_, _| {});
    let seven = r"C:\Users\me\Documents\PowerShell\Modules;C:\Program Files\PowerShell\Modules;c:\program files\powershell\7\Modules";
    let windows = r"C:\Users\me\Documents\WindowsPowerShell\Modules;C:\Program Files\WindowsPowerShell\Modules;C:\WINDOWS\system32\WindowsPowerShell\v1.0\Modules;D:\tools\Modules";
    let inherited = format!("{seven};{windows}");
    fixture
        .machine
        .env
        .insert("PSModulePath".to_string(), inherited.clone());
    let tasks = Arc::new(Tasks::default());
    for (program, expected) in [("powershell", windows), ("pwsh", inherited.as_str())] {
        let path = fixture.home.join("bin").join(program);
        // `echo` of `sh` reads `\v` and `\t` in the paths as escapes.
        script(&path, "printf 'PSModulePath=%s\\n' \"$PSModulePath\"");
        let plan = Plan {
            steps: vec![Step::Run {
                program: path.display().to_string(),
                args: vec!["-NoProfile".to_string()],
                env: Vec::new(),
                first_in_path: None,
            }],
            ..brew(Action::Install, "install", "uv")
        };
        let id = tasks.start(plan, fixture.machine.clone());
        let told = follow(&tasks).remove(&id).unwrap();
        assert_eq!(told.statuses.last(), Some(&Status::Succeeded), "{told:?}");
        let said = told
            .lines
            .iter()
            .find(|line| line.starts_with("PSModulePath="));
        assert_eq!(
            said.map(String::as_str),
            Some(format!("PSModulePath={expected}").as_str()),
            "{program}"
        );
    }
}

#[test]
fn a_task_does_not_delete_outside_the_users_directories() {
    let fixture = fixture(|_, _| {});
    let outside = fixture.brew.join("keep/this");
    write(&outside, "kept");
    let plan = Plan {
        steps: vec![Step::Remove {
            path: outside.clone(),
        }],
        ..brew(Action::Uninstall, "uninstall", "x")
    };
    let tasks = Arc::new(Tasks::default());
    let id = tasks.start(plan, fixture.machine.clone());
    let told = follow(&tasks).remove(&id).unwrap();
    assert_eq!(told.statuses.last(), Some(&Status::Failed));
    assert!(
        told.message
            .unwrap()
            .ends_with("is not deep enough inside the home directory, so it was left alone")
    );
    assert!(outside.exists());
}

fn alive(pid: &str) -> bool {
    let status = std::process::Command::new("/bin/kill")
        .args(["-0", pid])
        .stderr(std::process::Stdio::null())
        .status();
    status.is_ok_and(|status| status.success())
}

#[test]
fn cancelling_ends_the_command_and_what_it_started() {
    let fixture = fixture(|_, _| {});
    let tasks = Arc::new(Tasks::default());
    let id = tasks.start(
        brew(Action::Update, "upgrade", "slow"),
        fixture.machine.clone(),
    );
    let waiting = tasks.start(
        brew(Action::Update, "upgrade", "second"),
        fixture.machine.clone(),
    );

    // Wait for the command to start its own child process.
    let pid_file = fixture.brew.join("slow.pid");
    let started = Instant::now();
    let pid = loop {
        let pid = std::fs::read_to_string(&pid_file)
            .unwrap_or_default()
            .trim()
            .to_string();
        if !pid.is_empty() {
            break pid;
        }
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the command did not start"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(alive(&pid));

    // A task that waits is cancelled at once, and never runs.
    tasks.cancel(waiting);
    tasks.cancel(id);
    tasks.cancel(99);
    let asked = Instant::now();
    let told = follow(&tasks);
    assert!(
        asked.elapsed() < Duration::from_secs(4),
        "cancelling took {:?}",
        asked.elapsed()
    );
    assert_eq!(
        told[&id].statuses,
        [Status::Queued, Status::Running, Status::Cancelled]
    );
    assert_eq!(
        told[&id].lines,
        ["$ brew upgrade slow", "==> Upgrading slow"]
    );
    assert_eq!(told[&waiting].statuses, [Status::Queued, Status::Cancelled]);
    assert_eq!(fixture.calls(&fixture.brew), ["upgrade slow"]);

    let asked = Instant::now();
    while alive(&pid) {
        assert!(
            asked.elapsed() < Duration::from_secs(3),
            "the child of the command is still running"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn tasks_of_one_source_take_turns_and_other_sources_do_not_wait() {
    let fixture = fixture(|_, _| {});
    script(
        &fixture.home.join(".local/bin/tool"),
        &format!(
            "touch '{}'",
            fixture.brew.join("other-source-ran").display()
        ),
    );
    let tasks = Arc::new(Tasks::default());
    // `brew upgrade first` ends only once the task of the other source has run.
    let first = tasks.start(
        brew(Action::Update, "upgrade", "first"),
        fixture.machine.clone(),
    );
    let second = tasks.start(
        brew(Action::Update, "upgrade", "second"),
        fixture.machine.clone(),
    );
    let third = tasks.start(
        brew(Action::Update, "upgrade", "third"),
        fixture.machine.clone(),
    );
    let other = Plan {
        source: SourceKind::Script,
        steps: vec![Step::Run {
            program: "tool".to_string(),
            args: vec![],
            env: Vec::new(),
            first_in_path: None,
        }],
        ..brew(Action::Update, "", "tool")
    };
    let other = tasks.start(other, fixture.machine.clone());

    let told = follow(&tasks);
    for id in [first, second, third, other] {
        assert_eq!(
            told[&id].statuses,
            [Status::Queued, Status::Running, Status::Succeeded],
            "task {id}"
        );
    }
    let order = std::fs::read_to_string(fixture.brew.join("order")).unwrap();
    let order: Vec<&str> = order.lines().collect();
    assert_eq!(
        order,
        [
            "start first",
            "end first",
            "start second",
            "end second",
            "start third",
            "end third"
        ]
    );
}

/// Plans `action` on the tool's installation from `source`, runs it, and returns what it did.
fn carry_out(machine: &Machine, action: Action, tool: &str, source: SourceKind) -> Told {
    let catalog = Catalog::builtin();
    let report = scan(catalog, machine);
    let instance = instance(&report, tool, source);
    let plan = plan(catalog, machine, &report, &request(action, tool, instance)).unwrap();
    let tasks = Arc::new(Tasks::default());
    let id = tasks.start(plan, machine.clone());
    follow(&tasks).remove(&id).unwrap()
}

/// npm, as far as these tests care. It works in its own prefix unless `--prefix` names another.
const NPM: &str = r#"own="${0%/bin/npm}"
prefix="$own"
[ "$3" = "--prefix" ] && prefix="$4"
package="$prefix/lib/node_modules/@google/gemini-cli"
case "$1" in
  ls)
    if [ -e "$own/lib/node_modules/@google/gemini-cli/package.json" ]; then
      echo "{\"dependencies\": {\"@google/gemini-cli\": $(cat "$own/lib/node_modules/@google/gemini-cli/package.json")}}"
    else
      echo '{"dependencies": {"npm": {"version": "11.21.3"}}}'
    fi ;;
  install)
    echo "npm $*" >> "$HOME/calls"
    mkdir -p "$package/dist" "$prefix/bin"
    echo '{"name": "@google/gemini-cli", "version": "0.73.0"}' > "$package/package.json"
    printf '#!/bin/sh\necho 0.73.0\n' > "$package/dist/index.js"
    chmod +x "$package/dist/index.js"
    ln -sf "$package/dist/index.js" "$prefix/bin/gemini"
    echo "changed 1 package in 2s" ;;
  uninstall)
    echo "npm $*" >> "$HOME/calls"
    rm -rf "$prefix/lib/node_modules/@google" "$prefix/bin/gemini"
    echo "removed 1 package in 1s" ;;
esac"#;

#[test]
fn npm_works_in_the_prefix_the_package_sits_in() {
    // Gemini CLI sits under Homebrew's prefix, where an earlier Node.js put it. The npm on PATH
    // belongs to a Node.js that a version manager keeps, and has a prefix of its own.
    let fixture = fixture(|home, brew| {
        let node = home.join(".nvm/versions/node/v24.1.0");
        common::executable(&node.join("bin/node"), "v24.1.0");
        script(&node.join("bin/npm"), NPM);
        let package = brew.join("lib/node_modules/@google/gemini-cli");
        write(
            &package.join("package.json"),
            r#"{"name": "@google/gemini-cli", "version": "0.20.0"}"#,
        );
        common::executable(&package.join("dist/index.js"), "0.20.0");
        common::link(&package.join("dist/index.js"), &brew.join("bin/gemini"));
    });
    let node = fixture.home.join(".nvm/versions/node/v24.1.0");
    let mut machine = fixture.machine.clone();
    machine.path.insert(0, node.join("bin"));
    let catalog = Catalog::builtin();
    let gemini = |report: &Report| {
        let found = report.tools.iter().find(|tool| tool.id == "gemini-cli");
        found
            .map(|found| found.instances.clone())
            .unwrap_or_default()
    };
    use SourceKind::Npm;

    let web = Pages(&[
        HOMEBREW_RELEASE,
        (
            "https://registry.npmjs.org/@google/gemini-cli/latest",
            r#"{"name": "@google/gemini-cli", "version": "0.73.0"}"#,
        ),
    ]);
    let report = latest::check(scan(catalog, &machine), catalog, &machine, &web);
    assert_eq!(report.problems, Vec::<String>::new());
    assert_eq!(
        checked(&report, "gemini-cli"),
        [(Npm, Some("0.20.0"), Some("0.73.0"), true)]
    );

    let brew = fixture.brew.display();
    let told = carry_out(&machine, Action::Update, "gemini-cli", Npm);
    assert_eq!(told.statuses.last(), Some(&Status::Succeeded), "{told:?}");
    assert_eq!(
        told.lines,
        [
            format!("$ npm install -g --prefix {brew} @google/gemini-cli@latest"),
            "changed 1 package in 2s".to_string()
        ]
    );
    let found = gemini(&scan(catalog, &machine));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].version.as_deref(), Some("0.73.0"));
    assert_eq!(found[0].path, Some(fixture.brew.join("bin/gemini")));

    let told = carry_out(&machine, Action::Uninstall, "gemini-cli", Npm);
    assert_eq!(told.statuses.last(), Some(&Status::Succeeded), "{told:?}");
    assert_eq!(
        told.lines[0],
        format!("$ npm uninstall -g --prefix {brew} @google/gemini-cli")
    );
    assert!(gemini(&scan(catalog, &machine)).is_empty());

    // A new install goes where the npm on PATH puts it: into the Node.js of the version manager.
    // npm linked the command there, so the installation is npm's and not the version manager's.
    let told = carry_out(&machine, Action::Install, "gemini-cli", Npm);
    assert_eq!(told.statuses.last(), Some(&Status::Succeeded), "{told:?}");
    assert_eq!(told.lines[0], "$ npm install -g @google/gemini-cli");
    let report = scan(catalog, &machine);
    let found = gemini(&report);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        (found[0].source, found[0].standing, found[0].path.clone()),
        (Npm, Standing::Recommended, Some(node.join("bin/gemini")))
    );
    assert_eq!(
        plan(
            catalog,
            &machine,
            &report,
            &request(Action::Install, "gemini-cli", None)
        ),
        Err(Refusal::AlreadyInstalled)
    );
    let update = request(Action::Update, "gemini-cli", Some(0));
    assert_eq!(
        lines(&plan(catalog, &machine, &report, &update).unwrap()),
        [format!(
            "npm install -g --prefix {} @google/gemini-cli@latest",
            node.display()
        )]
    );

    let home = fixture.home.display();
    assert_eq!(
        fixture.calls(&fixture.home),
        [
            format!("npm install -g --prefix {brew} @google/gemini-cli@latest"),
            format!("npm uninstall -g --prefix {brew} @google/gemini-cli"),
            "npm install -g @google/gemini-cli".to_string(),
        ],
        "{home}"
    );
}

#[test]
fn a_formula_that_wraps_an_npm_package_changes_through_homebrew() {
    // `brew install gemini-cli` keeps the npm package inside the keg, where npm must not write.
    let fixture = fixture(|_, brew| {
        formula(brew, "gemini-cli", "0.22.4", &[], true);
        let keg = brew.join("Cellar/gemini-cli/0.22.4");
        let package = keg.join("libexec/lib/node_modules/@google/gemini-cli");
        write(
            &package.join("package.json"),
            r#"{"name": "@google/gemini-cli", "version": "0.22.4"}"#,
        );
        common::executable(&package.join("dist/index.js"), "0.22.4");
        common::link(
            &package.join("dist/index.js"),
            &keg.join("libexec/bin/gemini"),
        );
        common::link(&keg.join("libexec/bin/gemini"), &keg.join("bin/gemini"));
        common::link(&keg.join("bin/gemini"), &brew.join("bin/gemini"));
    });
    let (catalog, report) = (Catalog::builtin(), fixture.scan());
    let planned = |action| {
        let asked = request(action, "gemini-cli", Some(0));
        plan(catalog, &fixture.machine, &report, &asked).map(|plan| (plan.source, lines(&plan)))
    };
    let homebrew = |line: &str| Ok((SourceKind::Homebrew, vec![line.to_string()]));
    assert_eq!(planned(Action::Update), homebrew("brew upgrade gemini-cli"));
    assert_eq!(
        planned(Action::Uninstall),
        homebrew("brew uninstall gemini-cli")
    );
}

#[test]
fn a_switch_to_npm_says_when_npm_did_not_list_what_it_installed() {
    // npm works in a prefix that is not on PATH, so its list alone says what is there. It
    // installs the package and prints no list after that.
    let fixture = fixture(|home, brew| {
        formula(brew, "gemini-cli", "0.22.4", &["gemini"], true);
        common::executable(&home.join(".local/bin/node"), "v26.15.0");
        script(
            &home.join(".local/bin/npm"),
            "[ \"$1\" = install ] && touch \"$0.broken\"\n[ -e \"$0.broken\" ] && echo 'npm is broken' || echo '{}'",
        );
    });
    let told = carry_out(
        &fixture.machine,
        Action::Migrate,
        "gemini-cli",
        SourceKind::Homebrew,
    );
    assert_eq!(told.statuses.last(), Some(&Status::Failed), "{told:?}");
    assert_eq!(
        told.message.as_deref(),
        Some(
            "npm did not say what it installed, so Toolup does not know whether Gemini CLI is \
             there. The old installation was left as it is."
        )
    );
    assert_eq!(fixture.calls(&fixture.brew), Vec::<String>::new());
}

/// cargo, as far as these tests care.
const CARGO: &str = r#"echo "cargo $*" >> "$HOME/calls"
case "$1" in
  install)
    echo "    Updating crates.io index" >&2
    printf '#!/bin/sh\necho bacon 3.26.0\n' > "$HOME/.cargo/bin/bacon"
    chmod +x "$HOME/.cargo/bin/bacon"
    echo '{"installs": {"bacon 3.26.0 (registry+https://github.com/rust-lang/crates.io-index)": {"bins": ["bacon"]}}}' > "$HOME/.cargo/.crates2.json"
    echo "   Installed package bacon v3.26.0" >&2 ;;
  uninstall)
    rm -f "$HOME/.cargo/bin/bacon"
    echo '{"installs": {}}' > "$HOME/.cargo/.crates2.json"
    echo "    Removing $HOME/.cargo/bin/bacon" >&2 ;;
esac"#;

#[test]
fn cargo_installs_updates_and_uninstalls_a_crate() {
    let fixture = fixture(|home, _| {
        common::executable(&home.join(".cargo/bin/rustup"), "rustup 1.29.3 (e4f3ad6f8)");
        script(&home.join(".cargo/bin/cargo"), CARGO);
        common::executable(&home.join(".cargo/bin/bacon"), "bacon 3.20.1");
        write(
            &home.join(".cargo/.crates2.json"),
            r#"{"installs": {"bacon 3.20.1 (registry+https://github.com/rust-lang/crates.io-index)": {"bins": ["bacon"]}}}"#,
        );
    });
    let (catalog, machine) = (Catalog::builtin(), &fixture.machine);
    const WEB: Pages = Pages(&[
        HOMEBREW_RELEASE,
        BACON_INDEX,
        (
            "https://static.rust-lang.org/rustup/release-stable.toml",
            "version = '1.29.3'\n",
        ),
    ]);
    use SourceKind::Cargo;

    let report = latest::check(scan(catalog, machine), catalog, machine, &WEB);
    assert_eq!(report.problems, Vec::<String>::new());
    assert_eq!(
        checked(&report, "bacon"),
        [(Cargo, Some("3.20.1"), Some("3.26.0"), true)]
    );

    // The catalog's recipe asks for `--locked`.
    let told = carry_out(machine, Action::Update, "bacon", Cargo);
    assert_eq!(told.statuses.last(), Some(&Status::Succeeded), "{told:?}");
    assert_eq!(told.lines[0], "$ cargo install --locked bacon");
    assert!(
        told.lines
            .contains(&"   Installed package bacon v3.26.0".to_string()),
        "{told:?}"
    );
    let report = latest::check(scan(catalog, machine), catalog, machine, &WEB);
    assert_eq!(
        checked(&report, "bacon"),
        [(Cargo, Some("3.26.0"), Some("3.26.0"), false)]
    );

    let told = carry_out(machine, Action::Uninstall, "bacon", Cargo);
    assert_eq!(told.statuses.last(), Some(&Status::Succeeded), "{told:?}");
    assert_eq!(told.lines[0], "$ cargo uninstall bacon");
    assert_eq!(instance(&scan(catalog, machine), "bacon", Cargo), None);

    let told = carry_out(machine, Action::Install, "bacon", Cargo);
    assert_eq!(told.statuses.last(), Some(&Status::Succeeded), "{told:?}");
    assert_eq!(
        fixture.calls(&fixture.home),
        [
            "cargo install --locked bacon",
            "cargo uninstall bacon",
            "cargo install --locked bacon"
        ]
    );

    // rustup's installer puts cargo in ~/.cargo/bin and adds that to PATH in the shell's profile.
    // A program that was running before does not have it on PATH: the step names cargo in full.
    let mut before = machine.clone();
    before.path.retain(|dir| !dir.ends_with(".cargo/bin"));
    let report = scan(catalog, &before);
    let uninstall = request(
        Action::Uninstall,
        "bacon",
        instance(&report, "bacon", Cargo),
    );
    assert_eq!(
        lines(&plan(catalog, &before, &report, &uninstall).unwrap()),
        [format!(
            "{}/.cargo/bin/cargo uninstall bacon",
            fixture.home.display()
        )]
    );
}

#[test]
fn a_crate_from_a_git_repository_or_a_folder_is_not_updated_from_crates_io() {
    let fixture = fixture(|home, _| {
        common::executable(&home.join(".cargo/bin/bacon"), "bacon 3.20.1");
        write(
            &home.join(".cargo/.crates2.json"),
            r#"{"installs": {"bacon 3.20.1 (git+https://github.com/Canop/bacon#0123abc)": {"bins": ["bacon"]}}}"#,
        );
    });
    let (catalog, machine) = (Catalog::builtin(), &fixture.machine);
    // Nothing is asked: a network without pages gives no problem.
    let web = Pages(&[HOMEBREW_RELEASE]);
    let report = latest::check(scan(catalog, machine), catalog, machine, &web);
    assert_eq!(report.problems, Vec::<String>::new());
    assert_eq!(
        checked(&report, "bacon"),
        [(SourceKind::Cargo, Some("3.20.1"), None, false)]
    );
    let bacon = instance(&report, "bacon", SourceKind::Cargo);
    let planned =
        |action: Action| plan(catalog, machine, &report, &request(action, "bacon", bacon));
    assert_eq!(planned(Action::Update), Err(Refusal::Held));
    assert_eq!(
        lines(&planned(Action::Uninstall).unwrap()),
        ["cargo uninstall bacon"]
    );
}

/// uv, as far as these tests care: the tool itself and `uv tool`.
const UV: &str = r#"tool="$HOME/.local/share/uv/tools/pre-commit"
case "$1 $2" in
  "tool install") version=4.5.0 ;;
  "tool upgrade") version=4.7.0 ;;
  "tool uninstall")
    echo "uv $*" >> "$HOME/calls"
    rm -rf "$tool" "$HOME/.local/bin/pre-commit"
    echo "Uninstalled 1 executable: pre-commit"
    exit ;;
  *)
    echo "uv 0.13.13 (abc 2026-12-01)"
    exit ;;
esac
echo "uv $*" >> "$HOME/calls"
packages="$tool/lib/python3.13/site-packages"
rm -rf "$packages"
mkdir -p "$tool/bin" "$packages/pre_commit-$version.dist-info"
printf '[tool]\nrequirements = [{ name = "pre-commit" }]\nentrypoints = [{ name = "pre-commit", install-path = "x", from = "pre-commit" }]\n' > "$tool/uv-receipt.toml"
printf '#!/bin/sh\necho "pre-commit %s"\n' "$version" > "$tool/bin/pre-commit"
chmod +x "$tool/bin/pre-commit"
ln -sf "$tool/bin/pre-commit" "$HOME/.local/bin/pre-commit"
echo "Installed 1 executable: pre-commit""#;

#[test]
fn uv_installs_upgrades_and_uninstalls_a_tool() {
    let fixture = fixture(|home, _| script(&home.join(".local/bin/uv"), UV));
    let (catalog, machine) = (Catalog::builtin(), &fixture.machine);
    const WEB: Pages = Pages(&[
        HOMEBREW_RELEASE,
        (
            "https://pypi.org/pypi/pre-commit/json",
            r#"{"info": {"name": "pre_commit", "version": "4.7.0"}, "releases": {}}"#,
        ),
        (
            "https://github.com/astral-sh/uv/releases/latest",
            "https://github.com/astral-sh/uv/releases/tag/0.13.13",
        ),
    ]);
    use SourceKind::Uv;

    let told = carry_out(machine, Action::Install, "pre-commit", Uv);
    assert_eq!(told.statuses.last(), Some(&Status::Succeeded), "{told:?}");
    assert_eq!(
        told.lines,
        [
            "$ uv tool install --managed-python pre-commit",
            "Installed 1 executable: pre-commit"
        ]
    );
    let report = latest::check(scan(catalog, machine), catalog, machine, &WEB);
    assert_eq!(report.problems, Vec::<String>::new());
    assert_eq!(
        checked(&report, "pre-commit"),
        [(Uv, Some("4.5.0"), Some("4.7.0"), true)]
    );

    let told = carry_out(machine, Action::Update, "pre-commit", Uv);
    assert_eq!(
        told.lines[0],
        "$ uv tool upgrade --managed-python --python 3 pre-commit"
    );
    let report = latest::check(scan(catalog, machine), catalog, machine, &WEB);
    assert_eq!(
        checked(&report, "pre-commit"),
        [(Uv, Some("4.7.0"), Some("4.7.0"), false)]
    );

    // `uv tool install pre-commit==4.7.0` keeps the tool at that version: `uv tool upgrade` does
    // not move it, so no update is offered.
    let receipt = fixture
        .home
        .join(".local/share/uv/tools/pre-commit/uv-receipt.toml");
    write(
        &receipt,
        "[tool]\nrequirements = [{ name = \"pre-commit\", specifier = \"==4.5.0\" }]\nentrypoints = [{ name = \"pre-commit\", install-path = \"x\", from = \"pre-commit\" }]\n",
    );
    let report = latest::check(scan(catalog, machine), catalog, machine, &WEB);
    assert_eq!(
        checked(&report, "pre-commit"),
        [(Uv, Some("4.7.0"), None, false)]
    );
    let held = request(
        Action::Update,
        "pre-commit",
        instance(&report, "pre-commit", Uv),
    );
    assert_eq!(plan(catalog, machine, &report, &held), Err(Refusal::Held));

    let told = carry_out(machine, Action::Uninstall, "pre-commit", Uv);
    assert_eq!(told.statuses.last(), Some(&Status::Succeeded), "{told:?}");
    assert_eq!(instance(&scan(catalog, machine), "pre-commit", Uv), None);
    assert_eq!(
        fixture.calls(&fixture.home),
        [
            "uv tool install --managed-python pre-commit",
            "uv tool upgrade --managed-python --python 3 pre-commit",
            "uv tool uninstall pre-commit"
        ]
    );
}

/// A package manager that runs off PATH finds the runtime beside it. Homebrew's `npm` starts with
/// `#!/usr/bin/env node`. On the macOS runner the system's PATH had no `node`, and installing
/// gemini-cli through `/opt/homebrew/bin/npm` ended with "env: node: No such file or directory".
#[test]
fn a_package_manager_off_path_finds_the_runtime_beside_it() {
    use std::os::unix::fs::PermissionsExt;
    let mut fixture = fixture(|_, brew| {
        let keg = brew.join("Cellar/node/25.2.1");
        write(
            &keg.join("INSTALL_RECEIPT.json"),
            r#"{"installed_on_request": true}"#,
        );
        link(&keg, &brew.join("opt/node"));
        script(
            &keg.join("bin/node"),
            "echo \"node $*\" >> \"$HOME/calls\"\necho v25.2.1",
        );
        link(&keg.join("bin/node"), &brew.join("bin/node"));
        let npm = keg.join("lib/node_modules/npm/bin/npm-cli.js");
        write(&npm, "#!/usr/bin/env node\n");
        std::fs::set_permissions(&npm, std::fs::Permissions::from_mode(0o755)).unwrap();
        link(&npm, &brew.join("bin/npm"));
    });
    // The system's directories alone, as a window started from the Dock has them.
    let system = fixture.brew.parent().unwrap().join("system");
    fixture.machine.path = vec![system];

    let told = carry_out(
        &fixture.machine,
        Action::Install,
        "gemini-cli",
        SourceKind::Npm,
    );
    let npm = fixture.brew.join("bin/npm").display().to_string();
    assert_eq!(
        told.lines.first(),
        Some(&format!("$ {npm} install -g @google/gemini-cli")),
        "{told:?}"
    );
    assert_eq!(told.statuses.last(), Some(&Status::Succeeded), "{told:?}");
    let calls = fixture.calls(&fixture.home);
    let install = format!("node {npm} install -g @google/gemini-cli");
    assert!(calls.contains(&install), "{calls:?}");
}

/// uv on a Mac whose own Python is 3.9: without `--managed-python` uv builds a tool's environment
/// on that Python, where pre-commit 4.3.0 is the newest version, and `uv tool upgrade` keeps the
/// environment's Python. With `--managed-python` uv takes a Python it manages, 3.13 here, and
/// `--python 3` on an upgrade moves an environment onto it.
const UV_PYTHONS: &str = r#"tool="$HOME/.local/share/uv/tools/pre-commit"
case "$1 $2" in
  "tool install"|"tool upgrade") echo "uv $*" >> "$HOME/calls" ;;
  "tool uninstall")
    echo "uv $*" >> "$HOME/calls"
    rm -rf "$tool" "$HOME/.local/bin/pre-commit"
    exit ;;
  *) echo "uv 0.13.15 (abc 2026-12-12)"; exit ;;
esac
managed=
case " $* " in *" --managed-python "*) managed=yes ;; esac
python=$(ls "$tool/lib" 2>/dev/null)
case "$1 $2" in
  "tool install")
    [ -n "$python" ] && { echo "\`pre-commit\` is already installed"; exit; }
    if [ -n "$managed" ]; then python=python3.13; else python=python3.9; fi ;;
  "tool upgrade")
    case " $* " in *" --python 3 "*) [ -n "$managed" ] && python=python3.13 ;; esac ;;
esac
if [ "$python" = python3.9 ]; then version=4.3.0; else version=4.7.0; fi
old=$(ls "$tool/lib/$python/site-packages" 2>/dev/null)
if [ "$old" = "pre_commit-$version.dist-info" ]; then echo "Nothing to upgrade"; exit; fi
rm -rf "$tool/lib"
mkdir -p "$tool/bin" "$tool/lib/$python/site-packages/pre_commit-$version.dist-info"
printf '[tool]\nrequirements = [{ name = "pre-commit" }]\nentrypoints = [{ name = "pre-commit", install-path = "x", from = "pre-commit" }]\n' > "$tool/uv-receipt.toml"
printf '#!/bin/sh\necho "pre-commit %s"\n' "$version" > "$tool/bin/pre-commit"
chmod +x "$tool/bin/pre-commit"
ln -sf "$tool/bin/pre-commit" "$HOME/.local/bin/pre-commit"
echo "Installed 1 executable: pre-commit""#;

/// A uv tool installs and updates to the version the update check offers, also on a Mac whose
/// own Python is too old for it. On the macOS runner pre-commit installed through uv as 4.3.0, the
/// newest version for macOS's Python 3.9: the check offered 4.7.0, and `uv tool upgrade` had
/// nothing to upgrade, so the update the app offered did nothing.
#[test]
fn a_uv_tool_reaches_the_version_the_check_offers_on_an_old_python() {
    let fixture = fixture(|home, _| script(&home.join(".local/bin/uv"), UV_PYTHONS));
    let (catalog, machine) = (Catalog::builtin(), &fixture.machine);
    const WEB: Pages = Pages(&[
        HOMEBREW_RELEASE,
        (
            "https://pypi.org/pypi/pre-commit/json",
            r#"{"info": {"name": "pre_commit", "version": "4.7.0"}, "releases": {}}"#,
        ),
        (
            "https://github.com/astral-sh/uv/releases/latest",
            "https://github.com/astral-sh/uv/releases/tag/0.13.15",
        ),
    ]);
    use SourceKind::Uv;

    let told = carry_out(machine, Action::Install, "pre-commit", Uv);
    assert_eq!(told.statuses.last(), Some(&Status::Succeeded), "{told:?}");
    let report = latest::check(scan(catalog, machine), catalog, machine, &WEB);
    assert_eq!(
        checked(&report, "pre-commit"),
        [(Uv, Some("4.7.0"), Some("4.7.0"), false)],
        "the install"
    );

    // An install from before, on the Mac's own Python 3.9.
    let told = carry_out(machine, Action::Uninstall, "pre-commit", Uv);
    assert_eq!(told.statuses.last(), Some(&Status::Succeeded), "{told:?}");
    let uv = fixture.home.join(".local/bin/uv");
    let status = std::process::Command::new(&uv)
        .args(["tool", "install", "pre-commit"])
        .env("HOME", &fixture.home)
        .status()
        .unwrap();
    assert!(status.success());
    let report = latest::check(scan(catalog, machine), catalog, machine, &WEB);
    assert_eq!(
        checked(&report, "pre-commit"),
        [(Uv, Some("4.3.0"), Some("4.7.0"), true)]
    );
    let told = carry_out(machine, Action::Update, "pre-commit", Uv);
    assert_eq!(told.statuses.last(), Some(&Status::Succeeded), "{told:?}");
    let report = latest::check(scan(catalog, machine), catalog, machine, &WEB);
    assert_eq!(
        checked(&report, "pre-commit"),
        [(Uv, Some("4.7.0"), Some("4.7.0"), false)],
        "the update: {:?}",
        told.lines
    );
}

/// uv from Homebrew alone. The catalog installs uv with its official script.
fn uv_from_homebrew(_: &Path, brew: &Path) {
    formula(brew, "uv", "0.9.8_1", &["uv", "uvx"], true);
}

const UV_SCRIPT: &str = "sh -c 'curl -LsSf https://astral.sh/uv/install.sh | sh'";

#[test]
fn switching_installs_the_catalogs_way_then_uninstalls_the_old_installation() {
    let fixture = fixture(uv_from_homebrew);
    let (catalog, machine) = (Catalog::builtin(), &fixture.machine);
    let report = fixture.scan();
    let old = instance(&report, "uv", SourceKind::Homebrew);
    let switch = plan(
        catalog,
        machine,
        &report,
        &request(Action::Migrate, "uv", old),
    )
    .unwrap();

    // The plan says everything before anything runs: the install, the old installation and how
    // it goes, and the two checks between and after.
    assert_eq!(switch.source, SourceKind::Script);
    assert_eq!(
        lines(&switch),
        [
            UV_SCRIPT,
            "check the new installation",
            "brew uninstall uv",
            "check the new installation"
        ]
    );
    assert_eq!(
        switch.replaces,
        Some(Replaced {
            source: SourceKind::Homebrew,
            path: Some(fixture.brew.join("bin/uv")),
            removed: true
        })
    );

    let tasks = Arc::new(Tasks::default());
    let id = tasks.start(switch, machine.clone());
    let told = follow(&tasks).remove(&id).unwrap();
    assert_eq!(told.statuses.last(), Some(&Status::Succeeded), "{told:?}");
    let (home, brew) = (fixture.home.display(), fixture.brew.display());
    assert_eq!(
        told.lines,
        [
            format!("$ {UV_SCRIPT}"),
            format!("installing uv to {home}/.local/bin"),
            format!("uv 0.13.13 is installed at {home}/.local/bin/uv"),
            "$ brew uninstall uv".to_string(),
            format!("Uninstalling {brew}/Cellar/uv/0.9.8_1... (14 files, 40MB)"),
            format!("uv 0.13.13 is installed at {home}/.local/bin/uv"),
            "PATH resolves `uv` to it.".to_string(),
        ]
    );

    let report = fixture.scan();
    assert_eq!(ids(&report), ["homebrew", "uv"]);
    let uv = &found(&report, "uv").instances;
    assert_eq!(uv.len(), 1, "{uv:?}");
    assert_eq!(
        (uv[0].source, uv[0].standing, uv[0].active),
        (SourceKind::Script, Standing::Recommended, true)
    );
    assert_eq!(fixture.calls(&fixture.brew), ["uninstall uv"]);
}

#[test]
fn a_method_the_catalog_took_back_installs_and_updates_nothing() {
    // The built-in catalog, with uv's install script for macOS and Linux taken back.
    let taken_back = r#"source = "script"
withdrawn = { en = "The install script moved.", zh = "安装脚本换了地址。" }
"#;
    let files: Vec<(&str, String)> = FILES
        .iter()
        .map(|(name, text)| match *name {
            "uv.toml" => (*name, text.replacen("source = \"script\"\n", taken_back, 1)),
            _ => (*name, text.to_string()),
        })
        .collect();
    let (catalog, problems) = Catalog::parse(files.iter().map(|(name, text)| (*name, &**text)));
    assert_eq!(problems, []);
    let refused = Some(Refusal::Withdrawn {
        why: Text {
            en: "The install script moved.".to_string(),
            zh: "安装脚本换了地址。".to_string(),
        },
    });

    // No install on a machine without uv.
    let bare = fixture(|_, _| {});
    let report = scan(&catalog, &bare.machine);
    let install = request(Action::Install, "uv", None);
    assert_eq!(
        plan(&catalog, &bare.machine, &report, &install).err(),
        refused
    );
    let planned = plan(Catalog::builtin(), &bare.machine, &bare.scan(), &install);
    assert!(planned.is_ok(), "{planned:?}");

    // uv from the script and from Homebrew.
    let both = fixture(developer);
    let machine = &both.machine;
    let report = scan(&catalog, machine);
    let own = instance(&report, "uv", SourceKind::Script);
    let other = instance(&report, "uv", SourceKind::Homebrew);
    let ask = |action, instance| plan(&catalog, machine, &report, &request(action, "uv", instance));

    // The installation the script made is not updated by the script, and can still go.
    assert_eq!(ask(Action::Update, own).err(), refused);
    let bin = both.home.join(".local/bin");
    assert_eq!(
        lines(&ask(Action::Uninstall, own).unwrap()),
        ["uv", "uvx"].map(|name| bin.join(name).display().to_string())
    );
    // The one from Homebrew is Homebrew's to update.
    assert_eq!(
        lines(&ask(Action::Update, other).unwrap()),
        ["brew upgrade uv"]
    );
    // The built-in catalog offers the update the other one refuses.
    let update = request(Action::Update, "uv", own);
    let planned = plan(Catalog::builtin(), machine, &both.scan(), &update);
    assert_eq!(
        lines(&planned.unwrap()),
        [format!("{} self update", bin.join("uv").display())]
    );

    // A switch would run the script: none where uv is from Homebrew only.
    let brewed = fixture(uv_from_homebrew);
    let machine = &brewed.machine;
    let report = scan(&catalog, machine);
    let switch = request(
        Action::Migrate,
        "uv",
        instance(&report, "uv", SourceKind::Homebrew),
    );
    assert_eq!(plan(&catalog, machine, &report, &switch).err(), refused);
    let planned = plan(Catalog::builtin(), machine, &brewed.scan(), &switch);
    assert!(planned.is_ok(), "{planned:?}");
}

#[test]
fn a_switch_that_does_not_install_keeps_the_old_installation() {
    let system = |fixture: &Fixture| fixture.home.parent().unwrap().join("system/sh");
    let switch = |fixture: &Fixture| {
        let (catalog, machine) = (Catalog::builtin(), &fixture.machine);
        let report = fixture.scan();
        let old = instance(&report, "uv", SourceKind::Homebrew);
        let plan = plan(
            catalog,
            machine,
            &report,
            &request(Action::Migrate, "uv", old),
        )
        .unwrap();
        let tasks = Arc::new(Tasks::default());
        let id = tasks.start(plan, machine.clone());
        follow(&tasks).remove(&id).unwrap()
    };
    let still_from_homebrew = |fixture: &Fixture| {
        let report = fixture.scan();
        let uv = &found(&report, "uv").instances;
        assert_eq!(uv.len(), 1, "{uv:?}");
        assert_eq!(uv[0].source, SourceKind::Homebrew);
        // Homebrew was not asked to uninstall anything.
        assert_eq!(fixture.calls(&fixture.brew), Vec::<String>::new());
    };

    // The install script fails.
    let fixture = fixture(uv_from_homebrew);
    script(
        &system(&fixture),
        "echo 'curl: (6) Could not resolve host: astral.sh' >&2\nexit 6",
    );
    let told = switch(&fixture);
    assert_eq!(told.statuses.last(), Some(&Status::Failed), "{told:?}");
    assert_eq!(
        told.message.as_deref(),
        Some(format!("`{UV_SCRIPT}` ended with exit status: 6").as_str())
    );
    still_from_homebrew(&fixture);

    // The install script ends well and leaves nothing behind.
    let fixture = self::fixture(uv_from_homebrew);
    script(&system(&fixture), "echo 'nothing to do'");
    let told = switch(&fixture);
    assert_eq!(told.statuses.last(), Some(&Status::Failed), "{told:?}");
    assert_eq!(
        told.message.as_deref(),
        Some(
            "the install commands ended, and uv is not where the catalog's install method puts \
             it. The old installation was left as it is."
        )
    );
    still_from_homebrew(&fixture);

    // The install script puts a uv in place that does not run.
    let fixture = self::fixture(uv_from_homebrew);
    script(
        &system(&fixture),
        "mkdir -p \"$HOME/.local/bin\"\nprintf '#!/bin/sh\\nexit 1\\n' > \"$HOME/.local/bin/uv\"\nchmod +x \"$HOME/.local/bin/uv\"",
    );
    let told = switch(&fixture);
    assert_eq!(told.statuses.last(), Some(&Status::Failed), "{told:?}");
    let uv = fixture.home.join(".local/bin/uv");
    assert_eq!(
        told.message,
        Some(format!(
            "`{} --version` did not print a version. The old installation was left as it is.",
            uv.display()
        ))
    );
    assert_eq!(fixture.calls(&fixture.brew), Vec::<String>::new());
}

#[test]
fn a_switch_names_the_installation_it_cannot_remove() {
    // A uv that nothing Toolup knows installed, in a directory that comes first on PATH.
    let fixture = fixture(|home, _| {
        common::executable(&home.join("tools/uv"), "uv 0.5.0");
    });
    let mut machine = fixture.machine.clone();
    machine.path.insert(0, fixture.home.join("tools"));
    let catalog = Catalog::builtin();
    let report = scan(catalog, &machine);
    let old = instance(&report, "uv", SourceKind::Unknown);
    let switch = plan(
        catalog,
        &machine,
        &report,
        &request(Action::Migrate, "uv", old),
    )
    .unwrap();
    assert_eq!(lines(&switch), [UV_SCRIPT, "check the new installation"]);
    let stays = fixture.home.join("tools/uv");
    assert_eq!(
        switch.replaces,
        Some(Replaced {
            source: SourceKind::Unknown,
            path: Some(stays.clone()),
            removed: false
        })
    );

    let tasks = Arc::new(Tasks::default());
    let id = tasks.start(switch, machine.clone());
    let told = follow(&tasks).remove(&id).unwrap();
    assert_eq!(told.statuses.last(), Some(&Status::Succeeded), "{told:?}");
    let (home, stays) = (fixture.home.display(), stays.display());
    assert_eq!(
        told.lines[2..],
        [
            format!("uv 0.13.13 is installed at {home}/.local/bin/uv"),
            format!("PATH still resolves `uv` to {stays}, which comes first."),
            format!(
                "{stays} stays: Toolup does not know how it was installed. Remove it yourself."
            ),
        ]
    );
}

#[test]
fn a_switch_is_offered_for_one_installation_toolup_can_replace() {
    let catalog = Catalog::builtin();
    let switch = |machine: &Machine, tool: &str, source: SourceKind| {
        let report = scan(catalog, machine);
        let old = instance(&report, tool, source);
        assert!(old.is_some(), "{tool} from {source:?}: {:?}", report.tools);
        plan(
            catalog,
            machine,
            &report,
            &request(Action::Migrate, tool, old),
        )
    };

    // uv is there the catalog's way already: the other installation only needs an uninstall.
    let fixture = fixture(developer);
    assert_eq!(
        switch(&fixture.machine, "uv", SourceKind::Homebrew),
        Err(Refusal::AlreadyInstalled)
    );
    // ripgrep from Homebrew is the catalog's way.
    assert_eq!(
        switch(&fixture.machine, "ripgrep", SourceKind::Homebrew),
        Err(Refusal::AlreadyInstalled)
    );
    let report = fixture.scan();
    assert_eq!(
        plan(
            catalog,
            &fixture.machine,
            &report,
            &request(Action::Migrate, "uv", None)
        ),
        Err(Refusal::NoInstance)
    );

    // A version manager keeps this pnpm. Toolup does not uninstall through a version manager.
    let fixture = self::fixture(|home, _| {
        common::executable(
            &home.join(".volta/tools/image/pnpm/10.27.0/bin/pnpm"),
            "10.27.0",
        );
        common::link(
            &home.join(".volta/tools/image/pnpm/10.27.0/bin/pnpm"),
            &home.join(".volta/bin/pnpm"),
        );
    });
    let mut machine = fixture.machine.clone();
    machine.path.insert(0, fixture.home.join(".volta/bin"));
    assert_eq!(
        switch(&machine, "pnpm", SourceKind::Manager),
        Err(Refusal::ReadOnly)
    );

    // Claude Code from npm, with ~/.local as npm's prefix: its command is in ~/.local/bin, where
    // the official installer puts the new one. `npm uninstall` would delete the new command.
    let fixture = self::fixture(|home, _| {
        let package = home.join(".local/lib/node_modules/@anthropic-ai/claude-code");
        write(
            &package.join("package.json"),
            r#"{"name": "@anthropic-ai/claude-code", "version": "2.1.300"}"#,
        );
        common::executable(&package.join("cli.js"), "2.1.300 (Claude Code)");
        common::link(&package.join("cli.js"), &home.join(".local/bin/claude"));
    });
    assert_eq!(
        switch(&fixture.machine, "claude-code", SourceKind::Npm),
        Err(Refusal::SamePlace)
    );
}

#[test]
fn a_switch_waits_for_the_tasks_of_both_its_sources() {
    let fixture = fixture(|home, _| {
        let order = home.join("order");
        let says = |text: &str| format!("echo '{text}' >> '{}'", order.display());
        script(
            &home.join(".local/bin/tool-a"),
            &format!("{}\nsleep 0.5\n{}", says("start a"), says("end a")),
        );
        script(&home.join(".local/bin/tool-b"), &says("b"));
        script(&home.join(".local/bin/tool-c"), &says("c"));
    });
    let task = |tool: &str, source: SourceKind, replaces: Option<SourceKind>| Plan {
        source,
        steps: vec![Step::Run {
            program: tool.to_string(),
            args: vec![],
            env: Vec::new(),
            first_in_path: None,
        }],
        replaces: replaces.map(|source| Replaced {
            source,
            path: None,
            removed: true,
        }),
        ..brew(Action::Migrate, "", tool)
    };
    use SourceKind::{Homebrew, Script};
    let tasks = Arc::new(Tasks::default());
    // A task of Homebrew, then a switch from Homebrew to the script, then a task of the script.
    for plan in [
        task("tool-a", Homebrew, None),
        task("tool-b", Script, Some(Homebrew)),
        task("tool-c", Script, None),
    ] {
        tasks.start(plan, fixture.machine.clone());
    }
    let told = follow(&tasks);
    assert!(
        told.values()
            .all(|task| task.statuses.last() == Some(&Status::Succeeded)),
        "{told:?}"
    );
    let order = std::fs::read_to_string(fixture.home.join("order")).unwrap();
    assert_eq!(
        order.lines().collect::<Vec<_>>(),
        ["start a", "end a", "b", "c"]
    );
}

#[test]
fn a_task_that_ended_is_in_the_history_the_next_run_reads() {
    let fixture = fixture(|_, _| {});
    let (catalog, machine) = (Catalog::builtin(), &fixture.machine);
    let history = History::of(machine);
    assert_eq!(
        history.dir(),
        fixture.home.join(".local/share/toolup/history")
    );
    let report = fixture.scan();
    let install = plan(
        catalog,
        machine,
        &report,
        &request(Action::Install, "fd", None),
    )
    .unwrap();

    let tasks = Arc::new(Tasks::keeping(history.clone()));
    let installed = tasks.start(install.clone(), machine.clone());
    let broken = tasks.start(brew(Action::Install, "install", "broken"), machine.clone());
    let told = follow(&tasks);

    // Another run of the app reads the directory.
    let records = History::of(machine).list();
    assert_eq!(records.len(), 2, "{records:?}");
    let (file, record) = &records[0];
    assert_eq!(told[&installed].file.as_ref(), Some(file));
    assert_eq!(record.plan, install);
    assert_eq!(record.steps, ["brew install fd"]);
    assert_eq!((record.status, &record.message), (Status::Succeeded, &None));
    assert_eq!(record.output, told[&installed].lines);
    assert_eq!(record.output[0], "$ brew install fd");
    assert!(
        1_700_000_000 < record.added && record.added <= record.ended,
        "{record:?}"
    );

    let (file, record) = &records[1];
    assert_eq!(told[&broken].file.as_ref(), Some(file));
    assert_eq!(record.status, Status::Failed);
    assert_eq!(
        record.message.as_deref(),
        Some("`brew install broken` ended with exit status: 1")
    );
    assert_eq!(record.output, told[&broken].lines);
    assert_eq!(record.output.len(), 3, "{:?}", record.output);

    // Tasks that keep no history name no record.
    let tasks = Arc::new(Tasks::default());
    let id = tasks.start(brew(Action::Install, "install", "broken"), machine.clone());
    assert_eq!(follow(&tasks)[&id].file, None);
    assert_eq!(history.list().len(), 2);
}

#[test]
fn a_task_ends_the_same_when_its_record_cannot_be_written() {
    let fixture = fixture(|_, _| {});
    let history = History::of(&fixture.machine);
    // A file where the directory of the history would be.
    write(history.dir(), "in the way");
    let tasks = Arc::new(Tasks::keeping(history));
    let id = tasks.start(
        brew(Action::Install, "install", "broken"),
        fixture.machine.clone(),
    );
    let told = follow(&tasks).remove(&id).unwrap();
    assert_eq!(told.statuses.last(), Some(&Status::Failed));
    assert_eq!(told.file, None);
    let last = told.lines.last().unwrap();
    assert!(
        last.starts_with("Toolup could not write this task to its history: "),
        "{:?}",
        told.lines
    );
}

#[test]
fn a_task_can_be_asked_for_once_more_while_its_installation_is_there() {
    let fixture = fixture(developer);
    let (catalog, machine) = (Catalog::builtin(), &fixture.machine);
    let report = fixture.scan();
    // What `again` gives is the request the plan came from.
    let asked_again = |asked: Request| {
        let planned = plan(catalog, machine, &report, &asked).unwrap();
        // The plan goes through the history and comes back.
        let kept: Plan = serde_json::from_str(&serde_json::to_string(&planned).unwrap()).unwrap();
        // An install names the method it used, so asking again uses it too.
        let used = Request {
            recipe: planned.recipe,
            ..asked.clone()
        };
        assert_eq!(again(&kept, &report), Some(used), "{asked:?}");
        planned
    };
    use SourceKind::{Homebrew, Script};
    asked_again(request(Action::Install, "fd", None));
    asked_again(request(
        Action::Update,
        "ripgrep",
        instance(&report, "ripgrep", Homebrew),
    ));
    // uv has two installations. The request names the one the plan worked on.
    let brewed = instance(&report, "uv", Homebrew);
    assert_ne!(brewed, instance(&report, "uv", Script));
    let uninstall = asked_again(request(Action::Uninstall, "uv", brewed));
    asked_again(request(
        Action::Update,
        "uv",
        instance(&report, "uv", Script),
    ));

    // Homebrew's uv is gone: there is nothing to uninstall once more.
    for path in ["bin/uv", "bin/uvx", "opt/uv"] {
        std::fs::remove_file(fixture.brew.join(path)).unwrap();
    }
    std::fs::remove_dir_all(fixture.brew.join("Cellar/uv")).unwrap();
    let report = fixture.scan();
    assert_eq!(again(&uninstall, &report), None);
    // A plan of a tool that is not installed any more.
    let gone = Plan {
        tool: "fd".to_string(),
        ..uninstall
    };
    assert_eq!(again(&gone, &report), None);
}

const OUTDATED: &str = r#"{"formulae": [
    {"name": "ripgrep", "installed_versions": ["15.1.0"], "current_version": "RIPGREP", "pinned": false}
], "casks": []}"#;

const RELEASES: Pages = Pages(&[
    HOMEBREW_RELEASE,
    (
        "https://github.com/astral-sh/uv/releases/latest",
        "https://github.com/astral-sh/uv/releases/tag/0.13.13",
    ),
    (
        "https://static.rust-lang.org/rustup/release-stable.toml",
        "schema-version = '1'\nversion = '1.29.3'\n",
    ),
    BACON_INDEX,
]);

/// The rule in force for the tool's installation from `source`.
fn rule(report: &Report, tool: &str, source: SourceKind) -> Option<Rule> {
    let found = report.tools.iter().find(|found| found.id == tool).unwrap();
    let of_source = |instance: &&toolup_core::scan::Instance| instance.source == source;
    found.instances.iter().find(of_source).unwrap().rule.clone()
}

#[test]
fn a_pinned_installation_and_a_skipped_version_are_no_updates() {
    let fixture = fixture(developer);
    let (catalog, machine) = (Catalog::builtin(), &fixture.machine);
    let check = |ripgrep: &str| {
        write(
            &fixture.brew.join("outdated.json"),
            &OUTDATED.replace("RIPGREP", ripgrep),
        );
        latest::check(fixture.scan(), catalog, machine, &RELEASES)
    };
    use SourceKind::{Cargo, Homebrew, Manager, Script};
    let update = |report: &Report, tool: &str, source: SourceKind| {
        let asked = request(Action::Update, tool, instance(report, tool, source));
        plan(catalog, machine, report, &asked).map(|plan| lines(&plan))
    };
    let pin = |version: &str| Rule::Pin {
        version: version.to_string(),
    };
    let skip = |version: &str| Rule::Skip {
        version: version.to_string(),
    };

    let mut report = check("16.0.0");
    assert_eq!(report.problems, Vec::<String>::new());
    assert_eq!(rule(&report, "ripgrep", Homebrew), None);

    // Skip the version Homebrew offers for ripgrep. The version is still newer: Toolup holds
    // the update back.
    let ripgrep = instance(&report, "ripgrep", Homebrew).unwrap();
    rules::set(&mut report, machine, "ripgrep", ripgrep, Choice::Skip).unwrap();
    assert_eq!(rule(&report, "ripgrep", Homebrew), Some(skip("16.0.0")));
    assert_eq!(
        checked(&report, "ripgrep"),
        [(Homebrew, Some("15.1.0"), Some("16.0.0"), true)]
    );
    assert_eq!(update(&report, "ripgrep", Homebrew), Err(Refusal::ByRule));
    let uninstall = request(Action::Uninstall, "ripgrep", Some(ripgrep));
    assert!(plan(catalog, machine, &report, &uninstall).is_ok());

    // Pin bacon at the version it has, and the uv of the script. Homebrew's uv has no rule.
    rules::set(&mut report, machine, "bacon", 0, Choice::Pin).unwrap();
    let uv = instance(&report, "uv", Script).unwrap();
    rules::set(&mut report, machine, "uv", uv, Choice::Pin).unwrap();
    assert_eq!(rule(&report, "bacon", Cargo), Some(pin("3.20.1")));
    assert_eq!(rule(&report, "uv", Script), Some(pin("0.9.9")));
    assert_eq!(rule(&report, "uv", Homebrew), None);
    assert_eq!(update(&report, "bacon", Cargo), Err(Refusal::ByRule));

    // The rules are a file in Toolup's data directory.
    let file = rules::file(machine);
    assert_eq!(
        file,
        fixture.home.join(".local/share/toolup/update-rules.json")
    );
    let kept: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(
        kept["rules"][0],
        serde_json::json!({
            "tool": "ripgrep",
            "source": "homebrew",
            "package": "ripgrep",
            "path": fixture.brew.join("bin/rg"),
            "rule": {"kind": "skip", "version": "16.0.0"},
        })
    );
    assert_eq!(kept["rules"].as_array().unwrap().len(), 3);

    // The next scan knows a pin at once. A skip needs the update check: the scan does not know
    // which version is the newest.
    let scanned = fixture.scan();
    assert_eq!(rule(&scanned, "bacon", Cargo), Some(pin("3.20.1")));
    assert_eq!(rule(&scanned, "ripgrep", Homebrew), None);
    let report = check("16.0.0");
    assert_eq!(rule(&report, "ripgrep", Homebrew), Some(skip("16.0.0")));
    assert_eq!(rule(&report, "bacon", Cargo), Some(pin("3.20.1")));
    // The report goes to the interface and comes back with its rules.
    let back: Report = serde_json::from_str(&serde_json::to_string(&report).unwrap()).unwrap();
    assert_eq!(rule(&back, "uv", Script), Some(pin("0.9.9")));

    // Homebrew offers a version after the skipped one: the update is back.
    let mut report = check("16.0.1");
    assert_eq!(rule(&report, "ripgrep", Homebrew), None);
    assert_eq!(
        update(&report, "ripgrep", Homebrew),
        Ok(vec!["brew upgrade ripgrep".to_string()])
    );
    // A new rule takes the place of the old one.
    rules::set(&mut report, machine, "ripgrep", ripgrep, Choice::Pin).unwrap();
    assert_eq!(rule(&report, "ripgrep", Homebrew), Some(pin("15.1.0")));

    // The pin of bacon ends when the user says so.
    rules::set(&mut report, machine, "bacon", 0, Choice::Clear).unwrap();
    assert_eq!(rule(&report, "bacon", Cargo), None);
    assert!(update(&report, "bacon", Cargo).is_ok());
    // A pin is about one version. Something else updated uv: the pin is not in force.
    script(
        &fixture.home.join(".local/bin/uv"),
        "echo 'uv 0.10.0 (abc 2026-11-25)'",
    );
    let report = check("16.0.1");
    assert_eq!(rule(&report, "uv", Script), None);
    assert_eq!(
        checked(&report, "uv")[0],
        (Script, Some("0.10.0"), Some("0.13.13"), true)
    );

    // What cannot have a rule.
    let mut report = report;
    let jq = instance(&report, "jq", Homebrew).unwrap();
    assert_eq!(
        rules::set(&mut report, machine, "jq", jq, Choice::Skip),
        Err("there is no newer version of jq to skip".to_string())
    );
    let node = instance(&report, "node", Manager).unwrap();
    let refused = rules::set(&mut report, machine, "node", node, Choice::Pin);
    assert!(
        refused.as_ref().is_err_and(
            |why| why.starts_with("Toolup does not update this installation of Node.js")
        ),
        "{refused:?}"
    );
    assert_eq!(
        rules::set(&mut report, machine, "ripgrep", 7, Choice::Pin),
        Err("the report has no such installation".to_string())
    );
}

#[test]
fn rules_that_do_not_read_are_reported_and_left_as_they_are() {
    let fixture = fixture(developer);
    let (catalog, machine) = (Catalog::builtin(), &fixture.machine);
    write(
        &fixture.brew.join("outdated.json"),
        &OUTDATED.replace("RIPGREP", "16.0.0"),
    );
    let file = rules::file(machine);
    write(&file, "{\"rules\": [{\"tool\": ");
    let mut report = latest::check(fixture.scan(), catalog, machine, &RELEASES);
    assert_eq!(report.problems.len(), 1, "{:?}", report.problems);
    let problem = &report.problems[0];
    assert!(
        problem.starts_with(&format!("{}: ", file.display()))
            && problem.ends_with(". The versions you pinned or skipped are not applied."),
        "{problem}"
    );
    assert_eq!(rule(&report, "ripgrep", SourceKind::Homebrew), None);

    // Toolup does not write over a file it cannot read.
    let ripgrep = instance(&report, "ripgrep", SourceKind::Homebrew).unwrap();
    let refused = rules::set(&mut report, machine, "ripgrep", ripgrep, Choice::Skip);
    assert!(
        refused
            .as_ref()
            .is_err_and(|why| why.starts_with(&format!("{}: ", file.display()))),
        "{refused:?}"
    );
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "{\"rules\": [{\"tool\": "
    );
}

/// Vite+ as far as these tests care: `vp env install` downloads, and `vp env list` and
/// `vp env current` say what it has. `lts` in its directory holds the newest LTS, and
/// `<manager>-default` marks an exact default of a package manager. Without an npm of its own,
/// its `npm` runs the npm of its Node.js.
const VP: &str = r#"dir="${0%/bin/*}"
echo "${0##*/} $*" >> "$dir/calls"
lts=$(cat "$dir/lts" 2>/dev/null || echo 26.15.0)
version() { case "$1" in npm) echo 12.2.3 ;; pnpm) echo 12.29.0 ;; yarn) echo 4.19.0 ;; bun) echo 1.4.5 ;; esac; }
case "$*" in
  "env on "*)
    echo "Run \`vp env off\` to prefer system tools instead." ;;
  "env install lts")
    echo "$lts" > "$dir/node-installed"
    echo "Installed Node.js v$lts" ;;
  "env install npm"|"env install pnpm"|"env install yarn"|"env install bun")
    touch "$dir/$3-installed"
    echo "Installed $3 v$(version "$3")" ;;
  "env default npm@latest")
    echo "Default npm version set to latest" ;;
  "env list --json")
    node='[]'
    [ -e "$dir/node-installed" ] && node="[{\"version\": \"$(cat "$dir/node-installed")\", \"current\": true, \"default\": false}]"
    managers=""
    for pm in npm pnpm yarn bun; do
      default=false
      [ -e "$dir/$pm-default" ] && default=true
      list='[]'
      [ -e "$dir/$pm-installed" ] && list="[{\"version\": \"$(version $pm)\", \"current\": false, \"default\": $default}]"
      managers="$managers${managers:+, }\"$pm\": $list"
    done
    echo "{\"node\": $node, \"package_managers\": {$managers}}" ;;
  "env current --json")
    installed=false
    [ "$(cat "$dir/node-installed" 2>/dev/null)" = "$lts" ] && installed=true
    echo "{\"node\": {\"version\": \"$lts\", \"source\": \"lts\", \"installed\": $installed, \"mode\": \"managed\"}}" ;;
  "env current npm --json"|"env current pnpm --json"|"env current yarn --json"|"env current bun --json")
    pm=$3 installed=false source="registry fallback" v=$(version "$3")
    [ -e "$dir/$pm-installed" ] && installed=true
    [ -e "$dir/$pm-default" ] && source=default
    [ "$pm" = npm ] && [ "$installed" = false ] && v=unknown source="Node.js bundled npm"
    echo "{\"package_manager\": {\"name\": \"$pm\", \"version\": \"$v\", \"source\": \"$source\", \"installed\": $installed, \"mode\": \"managed\"}}" ;;
  "ls -g --json --depth=0")
    echo "ran in $PWD" >> "$dir/calls"
    echo '{"dependencies": {"npm": {"version": "11.21.3"}}}' ;;
  *) echo "vp v1.10.0" ;;
esac"#;

/// Vite+ from its install script, with its shims, and nothing downloaded yet.
fn vite_plus(home: &Path) {
    let data = home.join(".local/share/vite-plus");
    script(&data.join("bin/vp"), VP);
    for shim in ["node", "npm", "npx", "pnpm", "yarn", "bun", "bunx"] {
        link(&data.join("bin/vp"), &data.join("bin").join(shim));
    }
}

#[test]
fn node_and_pnpm_install_through_vite_plus_or_another_method() {
    let catalog = Catalog::builtin();
    let methods = |fixture: &Fixture, report: &Report, id: &str| -> Vec<usize> {
        let tool = catalog.tool(id).unwrap();
        let offered = toolup_core::tasks::methods(tool, &fixture.machine, report);
        offered
            .iter()
            .filter_map(|recipe| tool.index_of(recipe))
            .collect()
    };
    let install = |id: &str, recipe: Option<usize>| Request {
        recipe,
        ..request(Action::Install, id, None)
    };
    use SourceKind::{Homebrew, VitePlus};

    // Without Vite+, Node.js and pnpm have two methods each, Vite+ first.
    let fixture = fixture(|_, brew| formula(brew, "jq", "1.8.2", &["jq"], true));
    let report = fixture.scan();
    assert_eq!(methods(&fixture, &report, "node"), [0, 1]);
    assert_eq!(methods(&fixture, &report, "pnpm"), [0, 1]);
    let brewed = plan(
        catalog,
        &fixture.machine,
        &report,
        &install("node", Some(1)),
    )
    .unwrap();
    assert_eq!(
        (brewed.source, brewed.recipe, lines(&brewed)),
        (Homebrew, Some(1), vec!["brew install node".to_string()])
    );
    assert_eq!(
        plan(
            catalog,
            &fixture.machine,
            &report,
            &install("node", Some(7))
        ),
        Err(Refusal::NotOffered)
    );

    // With Vite+, its method is the only one, and a Homebrew node is from another source. A shim
    // with nothing downloaded is no installation.
    let fixture = self::fixture(|home, brew| {
        vite_plus(home);
        formula(brew, "node", "25.2.1", &["node"], true);
    });
    let data = fixture.home.join(".local/share/vite-plus");
    let mut machine = fixture.machine.clone();
    machine.path.insert(0, data.join("bin"));
    let fixture = Fixture { machine, ..fixture };
    let report = fixture.scan();
    assert_eq!(methods(&fixture, &report, "node"), [0]);
    // Its `npm` would download Node.js before it lists global packages: the scan does not ask it.
    let calls = fixture.calls(&data);
    assert!(
        calls.iter().all(|call| !call.starts_with("npm")),
        "{calls:?}"
    );
    let node = &found(&report, "node").instances;
    assert_eq!(
        node.iter()
            .map(|i| (i.source, i.standing))
            .collect::<Vec<_>>(),
        [(Homebrew, Standing::OtherSource)]
    );
    let pnpm = plan(catalog, &fixture.machine, &report, &install("pnpm", None)).unwrap();
    assert_eq!(
        (pnpm.source, lines(&pnpm)),
        (
            VitePlus,
            vec![
                "vp env on pnpm".to_string(),
                "vp env install pnpm".to_string()
            ]
        )
    );
    assert_eq!(
        plan(
            catalog,
            &fixture.machine,
            &report,
            &install("node", Some(1))
        ),
        Err(Refusal::NotOffered)
    );

    // The switch installs through Vite+, checks, and only then uninstalls Homebrew's node.
    let homebrew = instance(&report, "node", Homebrew);
    let switch = plan(
        catalog,
        &fixture.machine,
        &report,
        &request(Action::Migrate, "node", homebrew),
    )
    .unwrap();
    assert_eq!(
        lines(&switch),
        [
            "vp env on node",
            "vp env install lts",
            "check the new installation",
            "brew uninstall node",
            "check the new installation"
        ]
    );
    let tasks = Arc::new(Tasks::default());
    let id = tasks.start(switch, fixture.machine.clone());
    let told = follow(&tasks).remove(&id).unwrap();
    assert_eq!(told.statuses.last(), Some(&Status::Succeeded), "{told:?}");
    let shim = data.join("bin/node");
    assert!(
        told.lines.contains(&format!(
            "Node.js 26.15.0 is installed at {}",
            shim.display()
        )),
        "{told:?}"
    );
    assert!(
        told.lines
            .contains(&"PATH resolves `node` to it.".to_string()),
        "{told:?}"
    );
    assert_eq!(fixture.calls(&fixture.brew), ["uninstall node"]);
    // Besides the plan's commands, the scans asked `vp` what it keeps, and once Node.js was there,
    // asked its `npm` from the home directory for global packages.
    let listed = format!("ran in {}", fixture.home.display());
    let asked = [
        "vp env list --json",
        "vp env current --json",
        "vp env current npm --json",
        "vp env current pnpm --json",
        "vp env current yarn --json",
        "vp env current bun --json",
        "vp --version",
        "npm ls -g --json --long --depth=0",
        listed.as_str(),
    ];
    let calls = fixture.calls(&data);
    let changed: Vec<&str> = calls
        .iter()
        .map(String::as_str)
        .filter(|call| !asked.contains(call))
        .collect();
    assert_eq!(
        changed,
        ["vp env on node", "vp env install lts"],
        "{calls:?}"
    );

    // Vite+ keeps it now: an update downloads the newest LTS, and nothing uninstalls it.
    let report = fixture.scan();
    let node = &found(&report, "node").instances;
    assert_eq!(
        node.iter()
            .map(|i| (i.source, i.version.as_deref(), i.standing))
            .collect::<Vec<_>>(),
        [(VitePlus, Some("26.15.0"), Standing::Recommended)]
    );
    let kept = instance(&report, "node", VitePlus);
    let update = plan(
        catalog,
        &fixture.machine,
        &report,
        &request(Action::Update, "node", kept),
    )
    .unwrap();
    assert_eq!(
        lines(&update),
        [format!("{} env install lts", data.join("bin/vp").display())]
    );
    assert_eq!(
        plan(
            catalog,
            &fixture.machine,
            &report,
            &request(Action::Uninstall, "node", kept)
        ),
        Err(Refusal::KeptByVitePlus)
    );

    // A newer LTS: `vp env current` names it before it is downloaded, and the shims would
    // download it at their next run. Installing it downloads it now.
    std::fs::write(data.join("lts"), "26.16.0").unwrap();
    let report = fixture.scan();
    assert!(report.tools.iter().all(|tool| tool.id != "node"));
    let pending: Vec<_> = report
        .pending
        .iter()
        .map(|p| (p.tool.as_str(), p.version.as_str()))
        .collect();
    // The shims of the package managers would download theirs too.
    assert_eq!(
        pending,
        [
            ("bun", "1.4.5"),
            ("node", "26.16.0"),
            ("pnpm", "12.29.0"),
            ("yarn", "4.19.0")
        ]
    );
    let again = plan(catalog, &fixture.machine, &report, &install("node", None)).unwrap();
    assert_eq!(lines(&again), ["vp env on node", "vp env install lts"]);
    let id = tasks.start(again, fixture.machine.clone());
    let told = follow(&tasks).remove(&id).unwrap();
    assert_eq!(told.statuses.last(), Some(&Status::Succeeded), "{told:?}");
    let report = fixture.scan();
    let node = &found(&report, "node").instances[0];
    assert_eq!(
        (node.source, node.version.as_deref()),
        (VitePlus, Some("26.16.0"))
    );

    // pnpm through Vite+ follows npm's newest pnpm, unless the user set an exact default.
    let pnpm = plan(
        catalog,
        &fixture.machine,
        &fixture.scan(),
        &install("pnpm", None),
    )
    .unwrap();
    let id = tasks.start(pnpm, fixture.machine.clone());
    let told = follow(&tasks).remove(&id).unwrap();
    assert_eq!(told.statuses.last(), Some(&Status::Succeeded), "{told:?}");
    let web = Pages(&[(
        "https://registry.npmjs.org/pnpm/latest",
        r#"{"name": "pnpm", "version": "12.30.1"}"#,
    )]);
    let checked = latest::check(fixture.scan(), catalog, &fixture.machine, &web);
    let pnpm = &found(&checked, "pnpm").instances[0];
    assert_eq!(
        (pnpm.source, pnpm.version.as_deref(), pnpm.latest.as_deref()),
        (VitePlus, Some("12.29.0"), Some("12.30.1"))
    );
    std::fs::write(data.join("pnpm-default"), "").unwrap();
    let checked = latest::check(fixture.scan(), catalog, &fixture.machine, &web);
    let pnpm = &found(&checked, "pnpm").instances[0];
    assert_eq!((pnpm.held, pnpm.latest.as_deref()), (true, None));

    // Under `VP_ENV_FORBIDDEN=1`, `vp env` installs nothing: Homebrew is the method left.
    let mut machine = fixture.machine.clone();
    machine
        .env
        .insert("VP_ENV_FORBIDDEN".to_string(), "1".to_string());
    let forbidden = Fixture { machine, ..fixture };
    let report = forbidden.scan();
    assert_eq!(methods(&forbidden, &report, "node"), [1]);
}

#[test]
fn npm_yarn_and_bun_install_through_vite_plus() {
    let catalog = Catalog::builtin();
    let methods = |fixture: &Fixture, report: &Report, id: &str| -> Vec<usize> {
        let tool = catalog.tool(id).unwrap();
        let offered = toolup_core::tasks::methods(tool, &fixture.machine, report);
        offered
            .iter()
            .filter_map(|recipe| tool.index_of(recipe))
            .collect()
    };
    let install = |id: &str, recipe: Option<usize>| Request {
        recipe,
        ..request(Action::Install, id, None)
    };
    use SourceKind::{Script, VitePlus};

    // Without Vite+ and without Node.js. npm and Yarn need a Node.js to run, and Vite+ installs
    // them alone. Bun has its own script beside Vite+.
    let fixture = fixture(|_, brew| formula(brew, "jq", "1.8.2", &["jq"], true));
    let report = fixture.scan();
    assert_eq!(methods(&fixture, &report, "npm"), [0]);
    assert_eq!(methods(&fixture, &report, "yarn"), [0]);
    assert_eq!(methods(&fixture, &report, "bun"), [0, 1]);
    assert_eq!(
        plan(catalog, &fixture.machine, &report, &install("npm", None)),
        Err(Refusal::Requires {
            tools: vec!["node".to_string()]
        })
    );
    let script = plan(catalog, &fixture.machine, &report, &install("bun", Some(1))).unwrap();
    assert_eq!(
        (script.source, script.recipe, lines(&script)),
        (
            Script,
            Some(1),
            vec!["sh -c 'curl -fsSL https://bun.com/install | bash'".to_string()]
        )
    );
    // Through Vite+, the install puts Vite+ in place first and runs the `vp` it put there.
    let vp = fixture.home.join(".local/share/vite-plus/bin/vp");
    let through = plan(catalog, &fixture.machine, &report, &install("bun", None)).unwrap();
    let steps = lines(&through);
    assert_eq!(through.source, VitePlus);
    assert_eq!(
        steps[steps.len() - 2..],
        [
            format!("{} env on bun", vp.display()),
            format!("{} env install bun", vp.display())
        ]
    );

    // With Vite+ and a Node.js. npm's install sets npm's default: without one, Vite+'s `npm`
    // runs the npm that comes with its Node.js.
    let fixture = self::fixture(|home, brew| {
        vite_plus(home);
        formula(brew, "node", "25.2.1", &["node"], true);
        executable(&home.join(".bun/bin/bun"), "1.4.4");
    });
    let data = fixture.home.join(".local/share/vite-plus");
    let mut machine = fixture.machine.clone();
    machine.path.insert(0, data.join("bin"));
    let fixture = Fixture { machine, ..fixture };
    let report = fixture.scan();
    assert_eq!(methods(&fixture, &report, "bun"), [0]);
    let npm = plan(catalog, &fixture.machine, &report, &install("npm", None)).unwrap();
    assert_eq!(
        (npm.source, lines(&npm)),
        (
            VitePlus,
            vec![
                "vp env on npm".to_string(),
                "vp env install npm".to_string(),
                "vp env default npm@latest".to_string()
            ]
        )
    );
    let yarn = plan(catalog, &fixture.machine, &report, &install("yarn", None)).unwrap();
    assert_eq!(lines(&yarn), ["vp env on yarn", "vp env install yarn"]);
    // Bun from its script is from another source now: the switch installs through Vite+, checks,
    // and only then removes the script's directory.
    let script = instance(&report, "bun", Script);
    let switch = plan(
        catalog,
        &fixture.machine,
        &report,
        &request(Action::Migrate, "bun", script),
    )
    .unwrap();
    assert_eq!(
        lines(&switch)[..3],
        [
            "vp env on bun",
            "vp env install bun",
            "check the new installation"
        ]
    );

    let tasks = Arc::new(Tasks::default());
    for planned in [npm, yarn, switch] {
        let id = tasks.start(planned, fixture.machine.clone());
        let told = follow(&tasks).remove(&id).unwrap();
        assert_eq!(told.statuses.last(), Some(&Status::Succeeded), "{told:?}");
    }
    assert!(!fixture.home.join(".bun/bin").exists());

    // Vite+ keeps them now. An update downloads the newest release, and nothing uninstalls them.
    let report = fixture.scan();
    for (id, version) in [("npm", "12.2.3"), ("yarn", "4.19.0"), ("bun", "1.4.5")] {
        let all = &found(&report, id).instances;
        assert_eq!(
            all.iter()
                .map(|i| (i.source, i.version.as_deref(), i.standing))
                .collect::<Vec<_>>(),
            [(VitePlus, Some(version), Standing::Recommended)],
            "{id}"
        );
        let kept = instance(&report, id, VitePlus);
        let update = plan(
            catalog,
            &fixture.machine,
            &report,
            &request(Action::Update, id, kept),
        )
        .unwrap();
        assert_eq!(
            lines(&update),
            [format!(
                "{} env install {id}",
                data.join("bin/vp").display()
            )]
        );
        assert_eq!(
            plan(
                catalog,
                &fixture.machine,
                &report,
                &request(Action::Uninstall, id, kept)
            ),
            Err(Refusal::KeptByVitePlus)
        );
    }

    // They follow the npm registry's newest releases, unless the user set an exact default.
    let web = Pages(&[
        (
            "https://registry.npmjs.org/npm/latest",
            r#"{"name": "npm", "version": "12.3.0"}"#,
        ),
        (
            "https://registry.npmjs.org/@yarnpkg/cli-dist/latest",
            r#"{"name": "@yarnpkg/cli-dist", "version": "4.19.0"}"#,
        ),
        (
            "https://registry.npmjs.org/bun/latest",
            r#"{"name": "bun", "version": "1.4.6"}"#,
        ),
    ]);
    std::fs::write(data.join("bun-default"), "").unwrap();
    let checked = latest::check(fixture.scan(), catalog, &fixture.machine, &web);
    let newest = |id: &str| {
        let kept = &found(&checked, id).instances[0];
        (kept.held, kept.latest.clone(), kept.outdated)
    };
    assert_eq!(newest("npm"), (false, Some("12.3.0".to_string()), true));
    assert_eq!(newest("yarn"), (false, Some("4.19.0".to_string()), false));
    assert_eq!(newest("bun"), (true, None, false));
}
