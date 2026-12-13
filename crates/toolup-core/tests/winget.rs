//! WinGet's tasks on a real Windows machine: jq installs through the catalog's recipe, the scan
//! finds it, the update check asks WinGet about it, and it updates and uninstalls. The test
//! changes the machine, so it runs only when asked: `cargo test --test winget -- --ignored`, as
//! the Windows job of CI does.
#![cfg(windows)]

use std::sync::atomic::AtomicBool;

use toolup_core::latest::{self, Web};
use toolup_core::scan::{Instance, Standing};
use toolup_core::tasks::{Action, Request, Status, plan, run};
use toolup_core::{Catalog, Machine, Report, SourceKind, scan};

/// No network: the update check asks WinGet, and nothing else this test looks at.
struct Offline;

impl Web for Offline {
    fn landing(&self, url: &str) -> Result<String, String> {
        Err(format!("offline: {url}"))
    }
    fn text(&self, url: &str) -> Result<String, String> {
        Err(format!("offline: {url}"))
    }
}

/// jq's installation from WinGet, and where it is in the report.
fn from_winget(report: &Report) -> Option<(usize, &Instance)> {
    let jq = report.tools.iter().find(|tool| tool.id == "jq")?;
    let from_winget = |(_, instance): &(usize, &Instance)| instance.source == SourceKind::Winget;
    jq.instances.iter().enumerate().find(from_winget)
}

/// Plans and runs one action on jq, and says what the task printed.
fn task(catalog: &Catalog, machine: &Machine, action: Action, instance: Option<usize>) -> String {
    let report = scan(catalog, machine);
    let request = Request {
        action,
        tool: "jq".to_string(),
        instance,
        path: None,
        recipe: None,
    };
    let plan = plan(catalog, machine, &report, &request).expect("a plan");
    assert_eq!(plan.source, SourceKind::Winget);
    let mut lines = Vec::new();
    let outcome = run(
        &plan,
        catalog,
        machine,
        &Offline,
        &AtomicBool::new(false),
        &mut |line| {
            println!("{line}");
            lines.push(line);
        },
    );
    let lines = lines.join("\n");
    assert_eq!(
        outcome.status,
        Status::Succeeded,
        "{:?}\n{lines}",
        outcome.message
    );
    lines
}

#[test]
#[ignore = "installs and uninstalls jq through WinGet"]
fn jq_installs_updates_and_uninstalls_through_winget() {
    let catalog = Catalog::builtin();
    let machine = Machine::current();
    assert!(
        from_winget(&scan(catalog, &machine)).is_none(),
        "jq is installed through WinGet already"
    );

    task(catalog, &machine, Action::Install, None);
    let report = scan(catalog, &machine);
    let (index, jq) = from_winget(&report).expect("the scan finds jq from WinGet");
    assert_eq!(jq.package.as_deref(), Some("jqlang.jq"));
    assert_eq!(jq.standing, Standing::Recommended);
    assert!(jq.version.is_some(), "{jq:?}");

    // WinGet installed the newest version it has, so it has nothing newer.
    let checked = latest::check(report, catalog, &machine, &Offline);
    let winget = |problem: &&String| problem.starts_with("WinGet");
    assert_eq!(checked.problems.iter().find(winget), None);
    let (_, jq) = from_winget(&checked).unwrap();
    assert!(!jq.outdated, "{jq:?}");

    let said = task(catalog, &machine, Action::Update, Some(index));
    assert!(said.contains("WinGet has no newer version"), "{said}");

    task(catalog, &machine, Action::Uninstall, Some(index));
    assert!(from_winget(&scan(catalog, &machine)).is_none());
}
