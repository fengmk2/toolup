//! Scans this machine with the built-in catalog and prints what it found.
//!
//!   cargo run -p toolup-core --example scan [-- --json]

use toolup_core::scan::Standing;
use toolup_core::{Catalog, Machine, scan};

fn main() {
    let report = scan(Catalog::builtin(), &Machine::current());
    if std::env::args().any(|arg| arg == "--json") {
        println!("{}", serde_json::to_string_pretty(&report).unwrap());
        return;
    }

    println!(
        "{:<14} {:<12} {:<10} {:<16} PATH",
        "TOOL", "VERSION", "SOURCE", "STANDING"
    );
    for tool in &report.tools {
        for instance in &tool.instances {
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
            println!(
                "{:<14} {:<12} {:<10} {:<16} {}{}",
                if instance.active {
                    tool.name.as_str()
                } else {
                    ""
                },
                instance.version.as_deref().unwrap_or("?"),
                source,
                standing,
                instance
                    .path
                    .as_ref()
                    .map_or("(not on PATH)".to_string(), |path| path
                        .display()
                        .to_string()),
                if instance.active || instance.path.is_none() {
                    ""
                } else {
                    "  (shadowed)"
                },
            );
        }
    }
    println!(
        "\n{} other packages from package managers, scan took {} ms",
        report.others.len(),
        report.elapsed_ms
    );
    for other in &report.others {
        let source = serde_json::to_value(other.source).unwrap();
        println!(
            "  {:<9} {} {}",
            source.as_str().unwrap_or_default(),
            other.name,
            other.version.as_deref().unwrap_or("")
        );
    }
}
