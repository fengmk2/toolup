//! Scans this machine with the built-in catalog and prints what it found. Nothing here changes
//! the machine.
//!
//!   cargo run -p toolup-core --example scan [-- --check] [-- --json]
//!
//! `--check` also asks each source for its latest versions (`brew outdated`, and the pages the
//! catalog names for the tools an official script installed). It then prints the plan of every
//! update, without running one.

use toolup_core::latest;
use toolup_core::scan::Standing;
use toolup_core::tasks::{self, Action, Request, Step};
use toolup_core::{Catalog, Machine, scan, winget};

fn main() {
    let (catalog, machine) = (Catalog::builtin(), Machine::current());
    let args: Vec<String> = std::env::args().collect();
    let check = args.iter().any(|arg| arg == "--check");
    let mut report = scan(catalog, &machine);
    if check {
        let started = std::time::Instant::now();
        report = latest::check(report, catalog, &machine, &*latest::web(&machine));
        eprintln!("the update check took {} ms", started.elapsed().as_millis());
    }
    if args.iter().any(|arg| arg == "--json") {
        println!("{}", serde_json::to_string_pretty(&report).unwrap());
        return;
    }

    println!(
        "{:<14} {:<12} {:<12} {:<10} {:<14} PATH",
        "TOOL", "VERSION", "LATEST", "SOURCE", "STANDING"
    );
    for tool in &report.tools {
        for (index, instance) in tool.instances.iter().enumerate() {
            let source = serde_json::to_value(instance.source).unwrap();
            let source = match &instance.manager {
                Some(manager) => manager.clone(),
                None => source.as_str().unwrap_or_default().to_string(),
            };
            let standing = match instance.standing {
                Standing::Recommended => "recommended",
                Standing::OtherSource if tool.recipe_source.is_some() => "other source",
                Standing::OtherSource => "managed",
                Standing::ReadOnly => "read-only",
            };
            let latest = match (&instance.latest, instance.outdated) {
                (Some(latest), true) => format!("{latest} *"),
                (Some(_), false) => "=".to_string(),
                (None, _) => String::new(),
            };
            let path = instance
                .path
                .as_ref()
                .map(|path| path.display().to_string());
            println!(
                "{:<14} {:<12} {:<12} {:<10} {:<14} {}{}",
                if index == 0 { tool.name.as_str() } else { "" },
                instance.version.as_deref().unwrap_or("?"),
                latest,
                source,
                standing,
                path.as_deref().unwrap_or("(executable not found)"),
                match (instance.active, instance.on_path) {
                    (true, _) => "",
                    (false, true) => "  (shadowed)",
                    (false, false) => "  (not on PATH)",
                },
            );
        }
    }
    println!(
        "\n{} other packages from package managers, scan took {} ms",
        report.others.len(),
        report.elapsed_ms
    );
    for source in &report.unanswered {
        let source = serde_json::to_value(source).unwrap();
        let source = source.as_str().unwrap_or_default();
        println!("{source} did not say what it installed");
    }
    // What WinGet reports of the catalog's packages, and where it says their installers put them.
    match winget::installed(&machine) {
        Ok(installed) => {
            for package in winget::packages(catalog, &installed) {
                let location = package.location.map(|path| path.display().to_string());
                println!(
                    "WinGet: {} {} at {}",
                    package.name,
                    package.version.as_deref().unwrap_or("?"),
                    location.as_deref().unwrap_or("(no directory)")
                );
            }
        }
        Err(problem) => println!("WinGet: {problem}"),
    }
    if !check {
        return;
    }
    for problem in &report.problems {
        println!("could not check: {problem}");
    }

    println!("\nUpdates, and what each one would run:");
    for tool in &report.tools {
        for (index, instance) in tool.instances.iter().enumerate() {
            if !instance.outdated {
                continue;
            }
            let request = Request {
                action: Action::Update,
                tool: tool.id.clone(),
                instance: Some(index),
                path: None,
                recipe: None,
            };
            let steps = match tasks::plan(catalog, &machine, &report, &request) {
                Ok(plan) => plan
                    .steps
                    .iter()
                    .map(Step::line)
                    .collect::<Vec<_>>()
                    .join(" && "),
                Err(refusal) => format!("{refusal:?}"),
            };
            println!(
                "  {:<14} {} -> {}: {steps}",
                tool.name,
                instance.version.as_deref().unwrap_or("?"),
                instance.latest.as_deref().unwrap_or("?"),
            );
        }
    }
}
