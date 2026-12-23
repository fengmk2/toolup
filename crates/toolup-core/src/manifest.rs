//! The user's list: the tools they want on their machines, by the catalog's ids, and packages the
//! catalog lacks, by source and name. This module reads a list, compares it with a scan report,
//! and writes a first one from a report. [`keep`] is about where the list comes from.
//!
//! A list names packages and holds no command. Each name goes to a package manager as an argument,
//! and package managers read more than names there: npm takes `someone/repo` for a repository on
//! GitHub. So a name has to look like one of its registry's, and an entry that does not is a fault
//! of the list. The other entries work.

pub mod keep;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::catalog::{Catalog, Method, Package, Platform, Recipe, SourceKind, Tool};
use crate::latest;
use crate::machine::Machine;
use crate::outside::{self, OtherPackage};
use crate::process;
use crate::scan::{Report, ToolReport};
use crate::settings::Settings;
use crate::sources;
use crate::tasks::{self, Refusal};

/// The format of a list this version of the app reads.
pub const FORMAT: i64 = 1;
/// The most a list may hold, in bytes and in entries.
pub const SIZE_LIMIT: usize = 256 * 1024;
pub const ENTRY_LIMIT: usize = 500;

/// The sources a list names packages of, each with its key in `[packages]` and the tool of the
/// catalog that has its command.
const SOURCES: [(&str, SourceKind, &str); 4] = [
    ("homebrew", SourceKind::Homebrew, "homebrew"),
    ("npm", SourceKind::Npm, "node"),
    ("cargo", SourceKind::Cargo, "rustup"),
    ("uv", SourceKind::Uv, "uv"),
];

/// Toolup from its own tap. It is no tool the user has to list to keep.
const TOOLUP: &str = "homebrew:toolup";

/// Something the user wants installed.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Entry {
    /// A tool of the catalog, by its id.
    Tool(String),
    /// A package, by the name its package manager uses.
    Package(SourceKind, String),
}

impl Entry {
    /// What a request calls the entry: the tool's id, or `homebrew:wget`.
    pub fn id(&self) -> String {
        match self {
            Entry::Tool(id) => id.clone(),
            Entry::Package(source, name) => OtherPackage::id(*source, name),
        }
    }
}

/// A list, as its file says it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Manifest {
    pub name: Option<String>,
    /// In the order of the file, each once.
    pub entries: Vec<Entry>,
    pub faults: Vec<Fault>,
}

/// Something in a list that this version of the app cannot use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Fault {
    /// The entry or the key, as the file has it.
    pub entry: String,
    pub why: Why,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Why {
    /// Not a name of its registry: an address, a path, an option, or a name with a version.
    BadName,
    /// `[packages]` has a source this version does not read.
    UnknownSource,
    /// The catalog has no tool with this id.
    UnknownTool,
    /// Homebrew's own formulae have none of this name.
    UnknownFormula,
    /// A key this version does not read.
    UnknownKey,
    /// Not text where a name belongs, or no list of them.
    NotAName,
}

/// Why a file is no list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "detail", rename_all = "kebab-case")]
pub enum Unreadable {
    /// The address or the file gave nothing. `detail` says why.
    NoAnswer(String),
    /// More than [`SIZE_LIMIT`] bytes.
    TooLarge,
    /// More than [`ENTRY_LIMIT`] entries.
    TooMany,
    /// A page for a browser.
    WebPage,
    /// Not TOML. `detail` is what the reader says.
    NotToml(String),
    /// No `format`, or one that is no number of a format.
    NoFormat,
    /// The list has a newer format.
    NeedsNewerApp,
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Manifest, Unreadable> {
        if text.len() > SIZE_LIMIT {
            return Err(Unreadable::TooLarge);
        }
        // An editor on Windows may start the file with a byte order mark.
        let text = text.trim_start_matches('\u{feff}');
        if text.trim_start().starts_with('<') {
            return Err(Unreadable::WebPage);
        }
        let table: toml::Table = toml::from_str(text)
            .map_err(|error: toml::de::Error| Unreadable::NotToml(error.message().to_string()))?;
        match table.get("format").and_then(toml::Value::as_integer) {
            Some(FORMAT) => {}
            Some(format) if format > FORMAT => return Err(Unreadable::NeedsNewerApp),
            _ => return Err(Unreadable::NoFormat),
        }

        let mut list = Manifest::default();
        // The table has its keys in the order of the alphabet. The tools come before the packages.
        let mut keys: Vec<_> = table.iter().collect();
        keys.sort_by_key(|(key, _)| *key != "tools");
        for (key, value) in keys {
            match (key.as_str(), value) {
                ("format", _) => {}
                ("name", toml::Value::String(name)) => {
                    let name = name.trim();
                    list.name = (!name.is_empty()).then(|| name.to_string());
                }
                ("tools", _) => list.take(key, value, |id| {
                    tool_id(id).then(|| Entry::Tool(id.to_string()))
                }),
                ("packages", toml::Value::Table(packages)) => {
                    for (key, names) in packages {
                        let source = SOURCES.iter().find(|(known, ..)| known == key);
                        let Some((_, source, _)) = source else {
                            list.fault(&format!("packages.{key}"), Why::UnknownSource);
                            continue;
                        };
                        list.take(&format!("packages.{key}"), names, |name| {
                            named(*source, name).then(|| Entry::Package(*source, name.to_string()))
                        });
                    }
                }
                ("name" | "packages", _) => list.fault(key, Why::NotAName),
                _ => list.fault(key, Why::UnknownKey),
            }
        }
        if list.entries.len() + list.faults.len() > ENTRY_LIMIT {
            return Err(Unreadable::TooMany);
        }
        Ok(list)
    }

    fn fault(&mut self, entry: &str, why: Why) {
        // The page shows it on one line.
        let entry = entry.chars().take(120).collect();
        self.faults.push(Fault { entry, why });
    }

    /// Reads the names under `key`. `entry` makes one out of a name, or refuses it.
    fn take(&mut self, key: &str, names: &toml::Value, entry: impl Fn(&str) -> Option<Entry>) {
        let Some(names) = names.as_array() else {
            return self.fault(key, Why::NotAName);
        };
        for name in names {
            let Some(name) = name.as_str() else {
                self.fault(&format!("{key}: {name}"), Why::NotAName);
                continue;
            };
            match entry(name) {
                Some(entry) if self.entries.contains(&entry) => {}
                Some(entry) => self.entries.push(entry),
                None => self.fault(name, Why::BadName),
            }
        }
    }

    /// Whether the list names what a request calls `id`.
    pub fn names(&self, id: &str) -> bool {
        self.entries.iter().any(|entry| entry.id() == id)
    }
}

fn tool_id(id: &str) -> bool {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    id.starts_with(|c: char| c.is_ascii_alphanumeric()) && id.chars().all(plain)
}

/// Whether `name` is a name in the registry of `source`, and nothing else its package manager
/// would read there: a path, an address, an option, a version.
fn named(source: SourceKind, name: &str) -> bool {
    let word = |word: &str, marks: &str| {
        word.starts_with(|c: char| c.is_ascii_alphanumeric())
            && word
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || marks.contains(c))
    };
    // A package manager takes a name that ends like a file for one.
    let file = |ends: &[&str]| {
        let name = name.to_ascii_lowercase();
        ends.iter().any(|end| name.ends_with(end))
    };
    match source {
        SourceKind::Homebrew => {
            word(name, "-_.+@")
                && !name.contains(|c: char| c.is_ascii_uppercase())
                && !file(&[".rb", ".json", ".gz"])
        }
        SourceKind::Npm => {
            let (scope, own) = match name.strip_prefix('@') {
                Some(scoped) => match scoped.split_once('/') {
                    Some((scope, own)) => (Some(scope), own),
                    None => return false,
                },
                None => (None, name),
            };
            scope.is_none_or(|scope| word(scope, "-._~"))
                && word(own, "-._~")
                && !file(&[".tgz", ".tar", ".gz"])
        }
        SourceKind::Cargo => word(name, "-_"),
        SourceKind::Uv => {
            let files = [
                ".whl", ".zip", ".gz", ".tgz", ".tar", ".bz2", ".xz", ".zst", ".txt", ".toml",
                ".py",
            ];
            word(name, "-_.") && !file(&files)
        }
        _ => false,
    }
}

/// What Homebrew calls the formulae a list names. A formula has aliases: `brew install golang`
/// installs `go`, and a scan finds `go`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Formulae {
    /// The formula's own name, by the name Homebrew was asked. `None`: Homebrew's own formulae
    /// have none of this name.
    known: BTreeMap<String, Option<String>>,
}

impl Formulae {
    /// Asks Homebrew for the formulae `list` names that `report` does not have, and that no
    /// earlier question was about. One call takes all the names. Homebrew refuses the call for
    /// one name it does not know, and then each name gets a call. A name Homebrew gives no answer
    /// about stays as the list has it, and the next look asks again.
    pub fn ask(&mut self, list: &Manifest, report: &Report, machine: &Machine) {
        let names = list.entries.iter().filter_map(|entry| match entry {
            Entry::Package(SourceKind::Homebrew, name) => Some(name.as_str()),
            _ => None,
        });
        let names: Vec<&str> = names
            .filter(|name| !self.known.contains_key(*name))
            .filter(|name| !installed(report, SourceKind::Homebrew, name))
            .collect();
        if names.is_empty() {
            return;
        }
        let Some(brew) = latest::brew(machine) else {
            return;
        };
        let settings = Settings::load(machine);
        let mut env = settings.proxy_env();
        env.extend(settings.mirrors.homebrew_env());
        let ask = |names: &[&str]| -> Option<Vec<(String, Option<String>)>> {
            let args = ["info", "--formula", "--json=v2"].iter().chain(names);
            let args: Vec<String> = args.map(|arg| arg.to_string()).collect();
            let output = process::run_with(&brew, &args, &env, latest::BREW_LIMIT)?;
            match serde_json::from_str::<serde_json::Value>(&output.stdout) {
                Ok(json) => Some(formula_names(&json, names)),
                Err(_) if names.len() == 1 && output.stderr.contains("No available formula") => {
                    Some(vec![(names[0].to_string(), None)])
                }
                Err(_) => None,
            }
        };
        match ask(&names) {
            Some(answers) => self.known.extend(answers),
            None if names.len() > 1 => {
                for batch in names.chunks(latest::BREW_AT_ONCE) {
                    let answers: Vec<_> = std::thread::scope(|scope| {
                        let asked: Vec<_> = batch
                            .iter()
                            .map(|name| scope.spawn(|| ask(std::slice::from_ref(name))))
                            .collect();
                        let answers = asked.into_iter().filter_map(|asked| asked.join().ok()?);
                        answers.flatten().collect()
                    });
                    self.known.extend(answers);
                }
            }
            None => {}
        }
    }
}

/// The formula each of `names` is, from the answer of `brew info --json=v2`. A formula of another
/// tap is none of Homebrew's own.
fn formula_names(json: &serde_json::Value, names: &[&str]) -> Vec<(String, Option<String>)> {
    let formulae = json["formulae"].as_array().cloned().unwrap_or_default();
    let is = |formula: &serde_json::Value, name: &str| {
        let among = |key: &str| {
            let others = formula[key].as_array();
            others.is_some_and(|others| others.iter().any(|other| other == name))
        };
        formula["name"] == name || among("aliases") || among("oldnames")
    };
    let answers = names.iter().filter_map(|name| {
        let formula = formulae.iter().find(|formula| is(formula, name))?;
        let own = formula["tap"] == "homebrew/core";
        let known = formula["name"].as_str().filter(|_| own);
        Some((name.to_string(), known.map(str::to_string)))
    });
    answers.collect()
}

/// Whether an installation in the report is the package `name` of `source`.
fn installed(report: &Report, source: SourceKind, name: &str) -> bool {
    found(report, source, name).is_some()
}

/// The id of what the report has the package `name` of `source` under: a tool of the catalog that
/// the package installed, or a package the catalog does not list.
fn found<'a>(report: &'a Report, source: SourceKind, name: &str) -> Option<&'a str> {
    let tools = report.tools.iter().map(|tool| (&tool.id, &tool.instances));
    let others = report.others.iter();
    let others = others.map(|other| (&other.id, &other.instances));
    let is = |package: &str| match source {
        SourceKind::Uv => sources::normalized(package) == sources::normalized(name),
        // crates.io takes no two names that differ in these marks alone.
        SourceKind::Cargo => package.replace('_', "-") == name.replace('_', "-"),
        _ => package == name,
    };
    let mut all = tools.chain(others);
    let (id, _) = all.find(|(_, instances)| {
        let mut instances = instances.iter();
        instances.any(|instance| {
            instance.source == source && instance.package.as_deref().is_some_and(is)
        })
    })?;
    Some(id)
}

/// What a list and a machine have in common, and what one has without the other.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Compared {
    /// One row for each entry this version of the app understands: the tools, then the packages.
    pub rows: Vec<Row>,
    pub faults: Vec<Fault>,
    /// What is installed, that the user asked for, and that the list does not name: ids of
    /// tools and of packages the catalog does not list, in the order of the report.
    pub extra: Vec<String>,
    /// Tools the list does not name and something on it needs. Those that are installed are no
    /// extra, and those that are missing come first in an install.
    pub needed: Vec<Needed>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Row {
    /// What a request and the report call it.
    pub id: String,
    pub name: String,
    /// The package's source. `None` for a tool of the catalog.
    pub source: Option<SourceKind>,
    /// The package's page at its registry, which says what it is. `None` for a tool of the
    /// catalog, which has a homepage.
    pub page: Option<String>,
    #[serde(flatten)]
    pub state: State,
    /// When the entry came into the list after the user gave its link, in seconds since 1970.
    pub added: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum State {
    Installed,
    /// Toolup can install it, once the tools of `after` are there. Empty: now.
    Missing {
        after: Vec<String>,
    },
    /// Toolup has no way to install it here, and the user may have one.
    ByHand {
        why: Refusal,
    },
    /// The package manager or the tool does not run on this platform.
    NotHere,
    /// Its package manager did not say what it installed.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Needed {
    pub id: String,
    pub name: String,
    pub installed: bool,
    /// Toolup can install it now, beside the entries that wait for nothing. Always `false` for
    /// an installed one.
    pub installs: bool,
    /// The names of what needs it.
    pub by: Vec<String>,
}

/// Compares `list` with `report`. `added`: when an entry came into the list, by its id, for the
/// entries that came after the user gave the link.
pub fn compare(
    list: &Manifest,
    formulae: &Formulae,
    added: &BTreeMap<String, u64>,
    catalog: &Catalog,
    machine: &Machine,
    report: &Report,
) -> Compared {
    let mut compared = Compared {
        faults: list.faults.clone(),
        ..Compared::default()
    };
    let compare = Comparison {
        catalog,
        machine,
        report,
    };
    let mut seen = BTreeSet::new();
    for entry in &list.entries {
        let row = match compare.row(entry, formulae) {
            Ok(row) => row,
            Err(why) => {
                let (Entry::Tool(name) | Entry::Package(_, name)) = entry;
                let entry = name.clone();
                compared.faults.push(Fault { entry, why });
                continue;
            }
        };
        // `ripgrep` and `cargo = ["ripgrep"]` are one tool.
        if seen.insert(row.id.clone()) {
            let added = added.get(&entry.id()).copied();
            compared.rows.push(Row { added, ..row });
        }
    }
    compared.needed = compare.needed(&compared.rows);
    compare.take_turns(&mut compared);
    let listed = |id: &str| {
        seen.contains(id) || compared.needed.iter().any(|needed| needed.id == id) || id == TOOLUP
    };
    let tools = report.tools.iter().filter(|tool| chosen(tool));
    let others = report.others.iter().filter(|other| !other.dependency);
    compared.extra = tools
        .map(|tool| &tool.id)
        .chain(others.map(|other| &other.id))
        .filter(|id| !listed(id))
        .cloned()
        .collect();
    compared
}

/// Whether somebody put the tool there: the operating system brings some, and a Node.js brings
/// its npm.
fn chosen(tool: &ToolReport) -> bool {
    tool.instances.iter().any(|instance| match instance.source {
        SourceKind::System => false,
        SourceKind::Manager => instance.manager.as_deref() != Some(crate::scan::NODE),
        _ => true,
    })
}

struct Comparison<'a> {
    catalog: &'a Catalog,
    machine: &'a Machine,
    report: &'a Report,
}

impl Comparison<'_> {
    fn row(&self, entry: &Entry, formulae: &Formulae) -> Result<Row, Why> {
        let row = |id: &str, name: &str, source, state| Row {
            id: id.to_string(),
            name: name.to_string(),
            source,
            page: None,
            state,
            added: None,
        };
        let tool = |tool: &Tool| row(&tool.id, &tool.name, None, self.tool(tool));
        let (source, name) = match entry {
            Entry::Tool(id) => {
                return self.catalog.tool(id).map(tool).ok_or(Why::UnknownTool);
            }
            Entry::Package(source, name) => (*source, name.as_str()),
        };
        let known = match source {
            SourceKind::Homebrew => formulae.known.get(name),
            _ => None,
        };
        let known = match known {
            Some(None) => return Err(Why::UnknownFormula),
            Some(Some(known)) => known.as_str(),
            None => name,
        };
        // A package that a recipe of the catalog installs is that tool.
        let recipe = |tool: &&Tool| {
            tool.recipes.iter().any(|recipe| {
                recipe.method.kind() == Some(source)
                    && recipe.method.package() == Some(known)
                    && !recipe.method.is_cask()
            })
        };
        if let Some(named) = self.catalog.tools().iter().find(recipe) {
            return Ok(tool(named));
        }
        if let Some(id) = found(self.report, source, known) {
            let name = self.report.installed(id).map_or(known, |(name, _)| name);
            let source = id.contains(':').then_some(source);
            return Ok(row(id, name, source, State::Installed));
        }
        // An install names the package as the list does: the list in force has to have it.
        let state = match self.report.unanswered.contains(&source) {
            true => State::Unknown,
            false => self.missing(&package(source, name)),
        };
        Ok(Row {
            page: outside::registry_page(source, known),
            ..row(&entry.id(), name, Some(source), state)
        })
    }

    fn tool(&self, tool: &Tool) -> State {
        let found = self.report.tools.iter().any(|found| found.id == tool.id);
        match found {
            true => State::Installed,
            false => self.missing(tool),
        }
    }

    /// What Toolup can do about a tool that is not installed.
    fn missing(&self, tool: &Tool) -> State {
        let runs = |recipe: &Recipe| !matches!(recipe.method, Method::Unavailable);
        if !tool.recipes_for(self.machine.platform).any(runs) {
            return State::NotHere;
        }
        match self.plan(tool) {
            Ok(()) => State::Missing { after: Vec::new() },
            Err(Refusal::Requires { tools }) => {
                // A tool of `after` that no one can install leaves this one to the user too.
                let stuck = tools.iter().any(|id| !self.can_come(id, 0));
                match stuck {
                    true => State::ByHand {
                        why: Refusal::Requires { tools },
                    },
                    false => State::Missing { after: tools },
                }
            }
            Err(why) => State::ByHand { why },
        }
    }

    fn plan(&self, tool: &Tool) -> Result<(), Refusal> {
        tasks::install(self.catalog, self.machine, self.report, tool).map(|_| ())
    }

    /// Whether Toolup can install the tool `id`, now or after the tools it requires. `depth`
    /// ends a catalog whose tools require each other.
    fn can_come(&self, id: &str, depth: usize) -> bool {
        let Some(tool) = self.catalog.tool(id).filter(|_| depth < 5) else {
            return false;
        };
        match self.plan(tool) {
            Ok(()) => true,
            Err(Refusal::Requires { tools }) => tools.iter().all(|id| self.can_come(id, depth + 1)),
            Err(_) => false,
        }
    }

    /// The tools that `rows` need and do not name, with the ones those need.
    fn needed(&self, rows: &[Row]) -> Vec<Needed> {
        let mut needed: Vec<Needed> = Vec::new();
        let mut open: Vec<(String, String)> = rows
            .iter()
            .filter(|row| matches!(row.state, State::Installed | State::Missing { .. }))
            .map(|row| (row.id.clone(), row.name.clone()))
            .collect();
        while let Some((id, name)) = open.pop() {
            let brought = self.brings(&id);
            for need in self.needs(&id) {
                if rows.iter().any(|row| row.id == need) || need == id || brought.contains(&need) {
                    continue;
                }
                if let Some(known) = needed.iter_mut().find(|known| known.id == need) {
                    if !known.by.contains(&name) {
                        known.by.push(name.clone());
                    }
                    continue;
                }
                let Some(tool) = self.catalog.tool(&need) else {
                    continue;
                };
                let installed = self.report.tools.iter().any(|found| found.id == need);
                needed.push(Needed {
                    id: need.clone(),
                    name: tool.name.clone(),
                    installed,
                    installs: !installed && self.plan(tool).is_ok(),
                    by: vec![name.clone()],
                });
                open.push((need, tool.name.clone()));
            }
        }
        for need in &mut needed {
            need.by.sort_by_key(|name| name.to_lowercase());
        }
        needed.sort_by(|a, b| a.id.cmp(&b.id));
        needed
    }

    /// The tools an install of `id` puts there itself, ahead of `id`: Vite+ ahead of Node.js.
    fn brings(&self, id: &str) -> BTreeSet<String> {
        let tool = self.catalog.tool(id);
        if self.report.installed(id).is_some() || tool.is_none_or(|tool| self.plan(tool).is_err()) {
            return BTreeSet::new();
        }
        let needs = self.needs(id).into_iter();
        needs
            .filter(|need| self.report.installed(need).is_none())
            .collect()
    }

    /// Makes entries wait that would install a tool another task of the same question installs:
    /// tasks of different sources run at the same time.
    fn take_turns(&self, compared: &mut Compared) {
        // What installs each tool: its own entry, or the first one that brings it.
        let mut by: BTreeMap<String, String> = BTreeMap::new();
        for row in &compared.rows {
            if matches!(row.state, State::Missing { .. }) {
                by.insert(row.id.clone(), row.id.clone());
            }
        }
        let mut wait = |id: &str| -> Vec<String> {
            let brings = self.brings(id);
            let taken: BTreeSet<String> =
                brings.iter().filter_map(|id| by.get(id).cloned()).collect();
            if taken.is_empty() {
                by.extend(brings.into_iter().map(|brought| (brought, id.to_string())));
            }
            taken.into_iter().collect()
        };
        for need in compared.needed.iter_mut().filter(|need| need.installs) {
            need.installs = wait(&need.id).is_empty();
        }
        for row in &mut compared.rows {
            if let State::Missing { after } = &mut row.state
                && after.is_empty()
            {
                *after = wait(&row.id);
            }
        }
    }

    /// The tools of the catalog that what `id` names needs: where it is installed, for the
    /// sources it came from, and else for the install method on offer.
    fn needs(&self, id: &str) -> BTreeSet<String> {
        let mut needs = BTreeSet::new();
        let tool = self.catalog.tool(id);
        if let Some((_, instances)) = self.report.installed(id) {
            for source in instances.iter().map(|instance| instance.source) {
                needs.extend(manager_of(source).map(str::to_string));
                let recipe = tool.and_then(|tool| tool.recipe_from(self.machine.platform, source));
                needs.extend(
                    recipe
                        .into_iter()
                        .flat_map(|recipe| recipe.requires.clone()),
                );
            }
        } else if let Some(tool) = tool {
            let method = tasks::methods(tool, self.machine, self.report);
            let method = method.first().into_iter();
            needs.extend(method.flat_map(|recipe| recipe.requires.clone()));
        } else if let Some((source, _)) = package_of(id) {
            needs.extend(manager_of(source).map(str::to_string));
        }
        needs
    }
}

/// The tool of the catalog that has the command of `source`.
fn manager_of(source: SourceKind) -> Option<&'static str> {
    let known = SOURCES.iter().find(|(_, known, _)| *known == source);
    known.map(|(_, _, tool)| *tool)
}

/// The source and the name in the id of a package a list can name.
fn package_of(id: &str) -> Option<(SourceKind, &str)> {
    let (key, name) = id.split_once(':')?;
    let (_, source, _) = SOURCES.iter().find(|(known, ..)| *known == key)?;
    named(*source, name).then_some((*source, name))
}

/// The package that a request calls `id`, as a tool with an install method. `None` when `list`
/// does not name it.
pub(crate) fn wanted(list: Option<&Manifest>, id: &str) -> Option<Tool> {
    let (source, name) = package_of(id)?;
    list?.names(id).then(|| package(source, name))
}

/// The package `name` of `source` as a tool of the catalog's shape, with one method that installs
/// it from there.
fn package(source: SourceKind, name: &str) -> Tool {
    let platforms = match source {
        SourceKind::Homebrew => vec![Platform::Macos, Platform::Linux],
        _ => Platform::ALL.to_vec(),
    };
    let own = Package {
        package: name.to_string(),
    };
    let method = match source {
        SourceKind::Homebrew => Method::Homebrew(crate::catalog::HomebrewPackage {
            package: name.to_string(),
            cask: false,
        }),
        SourceKind::Npm => Method::Npm(own),
        SourceKind::Cargo => Method::Cargo(crate::catalog::CargoPackage {
            package: name.to_string(),
            locked: true,
        }),
        SourceKind::Uv => Method::Uv(own),
        _ => Method::Unsupported,
    };
    let requires = manager_of(source).into_iter().map(str::to_string);
    let mut tool = OtherPackage::bare(OtherPackage::id(source, name), name.to_string());
    tool.recipes = vec![Recipe {
        platforms,
        reason: Default::default(),
        docs: String::new(),
        requires: requires.collect(),
        withdrawn: None,
        takes_over: false,
        method,
    }];
    tool
}

/// A list of what `report` says the user put on the machine. What a list has no words for, such
/// as a crate built from a folder, is named in comments, so the user sees what another machine
/// will lack.
pub fn export(report: &Report) -> String {
    let mut left_out: Vec<(String, &str)> = Vec::new();
    let mut packages: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let others = report.others.iter();
    for other in others.filter(|other| !other.dependency && other.id != TOOLUP) {
        let source = other.instances.first().map(|instance| instance.source);
        let key = SOURCES.iter().find(|(_, known, _)| Some(*known) == source);
        let held = other.instances.iter().any(|instance| instance.held);
        let why = match key {
            None => "a list has no key for this source",
            Some(_) if held => {
                "it follows no registry: a folder, a Git repository or a fixed version"
            }
            // The page of a formula is on Homebrew's site, which has its own formulae only.
            Some((_, SourceKind::Homebrew, _)) if other.page.is_none() => {
                "it comes from a tap, and a list takes Homebrew's own formulae"
            }
            Some((_, source, _)) if !named(*source, &other.name) => {
                "a list does not take this name"
            }
            Some((key, ..)) => {
                packages.entry(key).or_default().push(&other.name);
                continue;
            }
        };
        left_out.push((other.id.clone(), why));
    }

    let mut text = String::from(
        "# A list of tools for Toolup. The format: https://github.com/fengmk2/toolup/blob/main/docs/list.md\n",
    );
    text.push_str(&format!("format = {FORMAT}\n"));
    let tools = report.tools.iter().filter(|tool| chosen(tool));
    let tools: BTreeSet<&str> = tools.map(|tool| tool.id.as_str()).collect();
    text.push_str("\n# Tools of Toolup's catalog, by id.\n");
    text.push_str(&names("tools", tools));
    if !packages.is_empty() {
        text.push_str("\n# Packages the catalog does not have.\n[packages]\n");
    }
    for (key, ..) in SOURCES {
        if let Some(found) = packages.remove(key) {
            text.push_str(&names(key, found.into_iter().collect()));
        }
    }
    if !left_out.is_empty() {
        text.push_str("\n# Installed here, and not in this list:\n");
        for (id, why) in left_out {
            // A name is somebody else's text: it stays on its line.
            let id: String = id.chars().filter(|c| !c.is_control()).collect();
            text.push_str(&format!("#   {id}: {why}\n"));
        }
    }
    text
}

/// `key = ["a", "b"]`, a name a line once there are more than a few. The names hold no character
/// that TOML escapes.
fn names(key: &str, names: BTreeSet<&str>) -> String {
    let quoted = names.iter().map(|name| format!("\"{name}\""));
    let quoted: Vec<String> = quoted.collect();
    match quoted.len() {
        0..=4 => format!("{key} = [{}]\n", quoted.join(", ")),
        _ => format!("{key} = [\n    {},\n]\n", quoted.join(",\n    ")),
    }
}
