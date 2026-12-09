//! What the user decided about the updates of single installations. One stays at the version it
//! has (a pin), another leaves one version out (a skip). Toolup offers no update for an
//! installation while its rule is in force. The rules are one file in Toolup's data directory.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::machine::Machine;
use crate::scan::{Instance, Place, Report};
use crate::store;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Rule {
    /// Stay at this version. In force while the installation has it.
    Pin { version: String },
    /// Leave this version out. In force while it is the newest one the source offers.
    Skip { version: String },
}

impl Rule {
    fn in_force(&self, instance: &Instance) -> bool {
        match self {
            Rule::Pin { version } => instance.version.as_ref() == Some(version),
            Rule::Skip { version } => {
                instance.outdated && instance.latest.as_ref() == Some(version)
            }
        }
    }
}

/// What the user asks for one installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Choice {
    /// Stay at the version it has.
    Pin,
    /// Leave out the newest version its source offers.
    Skip,
    /// No rule.
    Clear,
}

/// What the user asks about the updates of one installation, as the interface sends it.
#[derive(Debug, Clone, Deserialize)]
pub struct Request {
    /// The tool's id.
    pub tool: String,
    /// The installation's place in the report.
    pub instance: usize,
    pub rule: Choice,
}

/// A rule and the installation it is about.
#[derive(Debug, Serialize, Deserialize)]
struct Entry {
    tool: String,
    #[serde(flatten)]
    place: Place,
    rule: Rule,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Rules {
    #[serde(default)]
    rules: Vec<Entry>,
}

/// Where the rules of the user of `machine` are.
pub fn file(machine: &Machine) -> PathBuf {
    machine.data_dir().join("update-rules.json")
}

fn read(machine: &Machine) -> Result<Rules, String> {
    let file = file(machine);
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Rules::default()),
        Err(error) => return Err(format!("{}: {error}", file.display())),
    };
    serde_json::from_str(&text).map_err(|error| format!("{}: {error}", file.display()))
}

/// Puts on every installation of `report` the rule in force for it, and takes off the others.
/// When the file of rules does not read, no installation has a rule, and the error says so.
pub fn apply(report: &mut Report, machine: &Machine) -> Result<(), String> {
    let read = read(machine);
    let rules = read.as_ref().map_or(&[][..], |read| &read.rules[..]);
    for tool in &mut report.tools {
        for instance in &mut tool.instances {
            let place = instance.place();
            let of_instance = |entry: &&Entry| entry.tool == tool.id && entry.place == place;
            let rule = rules.iter().find(of_instance).map(|entry| &entry.rule);
            instance.rule = rule.filter(|rule| rule.in_force(instance)).cloned();
        }
    }
    read.map(drop).map_err(|problem| {
        format!("{problem}. The versions you pinned or skipped are not applied.")
    })
}

/// Sets the rule of one installation, by the tool's id and the installation's place in the
/// report, then applies the rules to `report`. A rule takes the place of the one before it.
pub fn set(
    report: &mut Report,
    machine: &Machine,
    tool: &str,
    instance: usize,
    choice: Choice,
) -> Result<(), String> {
    let found = report.tools.iter().find(|found| found.id == tool);
    let (found, installation) = found
        .and_then(|found| Some((found, found.instances.get(instance)?)))
        .ok_or("the report has no such installation")?;
    let name = &found.name;
    let rule = match choice {
        Choice::Clear => None,
        _ if !installation.source.is_managed() || installation.held => {
            return Err(format!(
                "Toolup does not update this installation of {name}, so there is no update to hold back"
            ));
        }
        Choice::Pin => {
            let version = installation.version.clone();
            let version = version.ok_or(format!("{name} has no version to pin"))?;
            Some(Rule::Pin { version })
        }
        Choice::Skip => {
            let newer = installation
                .latest
                .clone()
                .filter(|_| installation.outdated);
            let version = newer.ok_or(format!("there is no newer version of {name} to skip"))?;
            Some(Rule::Skip { version })
        }
    };

    let place = installation.place();
    // A file that does not read stays as it is: writing would lose the rules in it.
    let mut rules = read(machine)?;
    rules
        .rules
        .retain(|entry| !(entry.tool == tool && entry.place == place));
    rules.rules.extend(rule.map(|rule| Entry {
        tool: tool.to_string(),
        place,
        rule,
    }));
    let file = file(machine);
    let text = serde_json::to_string_pretty(&rules).map_err(|error| error.to_string())?;
    store::save(&file, &text).map_err(|error| format!("{}: {error}", file.display()))?;
    apply(report, machine)
}
