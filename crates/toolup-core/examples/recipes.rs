//! Runs one of the catalog's recipes for real: installs the tool by that recipe, with the tools
//! the recipe requires, finds it in the scan, asks for its latest version, updates it and
//! uninstalls it, the way the app's tasks do. It changes the machine, so it is for CI's runners
//! (`.github/workflows/recipes.yml`). On macOS and Linux, give it a home directory of its own.
//!
//!   cargo run -p toolup-core --example recipes -- --targets <macos|linux|windows>
//!   cargo run -p toolup-core --example recipes -- <tool>@<source>
//!
//! `--targets` prints each recipe that installs on the platform, one `<tool>@<source>` a line.

use std::fmt::Write as _;
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

use toolup_core::catalog::Method;
use toolup_core::latest::{self, Web};
use toolup_core::scan::{Instance, Standing};
use toolup_core::tasks::{self, Action, Plan, Refusal, Request, Status};
use toolup_core::{Catalog, Machine, Platform, Report, SourceKind, scan};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let catalog = Catalog::builtin();
    match args.as_slice() {
        [flag, platform] if flag == "--targets" => {
            let Ok(platform) = parse::<Platform>(platform) else {
                eprintln!("no platform {platform}: macos, linux or windows");
                return ExitCode::FAILURE;
            };
            for target in targets(catalog, platform) {
                println!("{target}");
            }
            ExitCode::SUCCESS
        }
        [target] => {
            let Some((tool, source)) = target.split_once('@') else {
                eprintln!("{target}: give <tool>@<source>");
                return ExitCode::FAILURE;
            };
            let Ok(source) = parse::<SourceKind>(source) else {
                eprintln!("no source {source}");
                return ExitCode::FAILURE;
            };
            let machine = Machine::current();
            let web = latest::web(&machine);
            let mut runner = Runner {
                catalog,
                machine,
                web,
                summary: Vec::new(),
            };
            let (said, code) = match runner.recipe(tool, source) {
                Ok(Ended::Passed) => ("passed".to_string(), ExitCode::SUCCESS),
                // Nothing to run on this machine, which is no fault of the recipe.
                Ok(Ended::Skipped(why)) => (format!("skipped: {why}"), ExitCode::SUCCESS),
                Err(problem) => (format!("failed: {problem}"), ExitCode::FAILURE),
            };
            runner.write_summary(target, &said);
            println!("\n{target}: {said}");
            code
        }
        _ => {
            eprintln!("usage: recipes --targets <platform> | recipes <tool>@<source>");
            ExitCode::FAILURE
        }
    }
}

/// The recipes that install on `platform`. A tool you install by hand, as Homebrew, has none.
fn targets(catalog: &Catalog, platform: Platform) -> Vec<String> {
    let mut targets = Vec::new();
    for tool in catalog.tools() {
        for recipe in tool.recipes_for(platform) {
            let by_hand =
                matches!(&recipe.method, Method::Script(script) if script.install.is_none());
            match recipe.method.kind() {
                Some(source) if recipe.withdrawn.is_none() && !by_hand => {
                    targets.push(format!("{}@{}", tool.id, name(source)));
                }
                _ => {}
            }
        }
    }
    targets
}

/// Whether you install `id` by hand on `platform`: its script there only updates it.
fn by_hand(catalog: &Catalog, id: &str, platform: Platform) -> bool {
    let recipes = catalog.tool(id).map(|tool| tool.recipes_for(platform));
    recipes
        .into_iter()
        .flatten()
        .any(|recipe| matches!(&recipe.method, Method::Script(script) if script.install.is_none()))
}

fn parse<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, serde_json::Error> {
    serde_json::from_value(serde_json::Value::String(text.to_string()))
}

fn name<T: serde::Serialize>(value: T) -> String {
    let value = serde_json::to_value(value).unwrap();
    value.as_str().unwrap_or_default().to_string()
}

enum Ended {
    Passed,
    Skipped(String),
}

struct Runner {
    catalog: &'static Catalog,
    machine: Machine,
    web: Box<dyn Web + Send>,
    /// What each part found, for the job's summary.
    summary: Vec<(String, String)>,
}

impl Runner {
    fn recipe(&mut self, id: &str, source: SourceKind) -> Result<Ended, String> {
        let catalog = self.catalog;
        let tool = catalog
            .tool(id)
            .ok_or(format!("the catalog has no tool {id}"))?;
        let platform = self.machine.platform;
        let recipe = tool
            .recipe_from(platform, source)
            .ok_or(format!("{id} has no recipe from {} here", name(source)))?;
        let index = tool.index_of(recipe);

        heading("Before");
        let report = scan(catalog, &self.machine);
        print_instances(&report, id);
        // A runner may come with the tool installed this way: start from a machine without it.
        if let Some((at, instance)) = found(&report, id, source) {
            let place = instance.path.clone();
            self.note(
                "Before",
                &format!("installed already at {place:?}, uninstalled first"),
            );
            let request = ask(Action::Uninstall, id, Some(at), None);
            let plan = tasks::plan(catalog, &self.machine, &report, &request)
                .map_err(|refusal| format!("installed already, and {refusal:?}"))?;
            self.execute(&plan)?;
        }

        if let Some(why) = self.install(id, index, 0)? {
            return Ok(Ended::Skipped(why));
        }
        let report = scan(catalog, &self.machine);
        print_instances(&report, id);
        let (_, instance) = found(&report, id, source)
            .ok_or("the scan does not find what the install put there")?;
        let version = instance.version.clone().ok_or(format!(
            "the scan finds {:?} and no version: the command did not answer",
            instance.path
        ))?;
        self.note("Install", &format!("{version} at {}", shown(instance)));

        heading("The update check");
        let checked = latest::check(report, catalog, &self.machine, &*self.web);
        for problem in &checked.problems {
            println!("could not check: {problem}");
        }
        let prefixes = [
            Some(format!("{}:", tool.name)),
            (source == SourceKind::Homebrew).then(|| "Homebrew:".to_string()),
            (source == SourceKind::Winget).then(|| "WinGet:".to_string()),
        ];
        let ours = |problem: &&String| prefixes.iter().flatten().any(|at| problem.starts_with(at));
        if let Some(problem) = checked.problems.iter().find(ours) {
            return Err(format!("the update check: {problem}"));
        }
        let (at, instance) = found(&checked, id, source).ok_or("the check lost the install")?;
        let latest = match (&instance.latest, instance.outdated) {
            (Some(latest), true) => format!("{latest}, newer than {version}"),
            (Some(latest), false) => format!("{latest}, the version installed"),
            (None, _) => "no latest version from this source".to_string(),
        };
        println!("latest: {latest}");
        self.note("Update check", &latest);

        let request = ask(Action::Update, id, Some(at), None);
        let plan = tasks::plan(catalog, &self.machine, &checked, &request)
            .map_err(|refusal| format!("the update: {refusal:?}"))?;
        heading(&format!("Update through {}", name(plan.source)));
        self.execute(&plan)?;
        let report = scan(catalog, &self.machine);
        print_instances(&report, id);
        // An update the app offers has to take the installation to the version it offers.
        let report = latest::check(report, catalog, &self.machine, &*self.web);
        let (at, instance) =
            found(&report, id, source).ok_or("the update took the install away")?;
        let version = instance.version.as_deref().unwrap_or("no version");
        if let (true, Some(latest)) = (instance.outdated, &instance.latest) {
            return Err(format!(
                "the update leaves {version}, and the check still offers {latest}"
            ));
        }
        self.note("Update", version);

        let request = ask(Action::Uninstall, id, Some(at), None);
        let place = instance.place();
        match tasks::plan(catalog, &self.machine, &report, &request) {
            // Vite+ downloads what it keeps again when a shim runs: Toolup offers no uninstall.
            Err(Refusal::KeptByVitePlus) => {
                self.note("Uninstall", "not offered: Vite+ keeps it");
                Ok(Ended::Passed)
            }
            Err(refusal) => Err(format!("the uninstall: {refusal:?}")),
            Ok(plan) => {
                heading(&format!("Uninstall through {}", name(plan.source)));
                self.execute(&plan)?;
                let report = scan(catalog, &self.machine);
                print_instances(&report, id);
                let tool = report.tools.iter().find(|found| found.id == id);
                let instances = tool
                    .map(|tool| tool.instances.as_slice())
                    .unwrap_or_default();
                if instances.iter().any(|instance| instance.place() == place) {
                    return Err("the scan still finds what the uninstall removed".to_string());
                }
                if report.unanswered.contains(&source) {
                    return Err("the scan cannot tell whether the uninstall removed it".to_string());
                }
                self.note("Uninstall", "done");
                Ok(Ended::Passed)
            }
        }
    }

    /// Installs `id` by its recipe `recipe` (`None`: the recommended one), the tools it requires
    /// first, each by its recommended recipe. `Some`: a tool it requires is one you install by
    /// hand, and this machine does not have it.
    fn install(
        &mut self,
        id: &str,
        recipe: Option<usize>,
        depth: usize,
    ) -> Result<Option<String>, String> {
        let (catalog, platform) = (self.catalog, self.machine.platform);
        for _ in 0..4 {
            let report = scan(catalog, &self.machine);
            let request = ask(Action::Install, id, None, recipe);
            match tasks::plan(catalog, &self.machine, &report, &request) {
                Ok(plan) => {
                    heading(&format!("Install {id} through {}", name(plan.source)));
                    self.execute(&plan)?;
                    if depth > 0 {
                        self.note("Requires", &format!("{id}, through {}", name(plan.source)));
                    }
                    return Ok(None);
                }
                Err(Refusal::Requires { tools }) if depth < 3 => {
                    for required in tools {
                        if let Some(why) = self.install(&required, None, depth + 1)? {
                            return Ok(Some(why));
                        }
                    }
                }
                Err(Refusal::AlreadyInstalled) if depth > 0 => return Ok(None),
                Err(Refusal::NoRecipe) if depth > 0 && by_hand(catalog, id, platform) => {
                    let name = catalog.tool(id).map_or(id, |tool| tool.name.as_str());
                    return Ok(Some(format!(
                        "it needs {name}, which you install by hand, and this machine has none"
                    )));
                }
                Err(refusal) => return Err(format!("installing {id}: {refusal:?}")),
            }
        }
        Err(format!("{id} still requires tools after they installed"))
    }

    /// Runs `plan` as the app does, and prints every line of it.
    fn execute(&self, plan: &Plan) -> Result<(), String> {
        let outcome = tasks::run(
            plan,
            self.catalog,
            &self.machine,
            &*self.web,
            &AtomicBool::new(false),
            &mut |line| println!("{line}"),
        );
        match outcome.status {
            Status::Succeeded => Ok(()),
            status => Err(format!(
                "{} {} ended {}: {}",
                name(plan.action),
                plan.tool,
                name(status),
                outcome.message.unwrap_or_default()
            )),
        }
    }

    fn note(&mut self, part: &str, text: &str) {
        self.summary.push((part.to_string(), text.to_string()));
    }

    /// A table for the job's summary page, when the job has one.
    fn write_summary(&self, target: &str, said: &str) {
        let Some(file) = self.machine.var("GITHUB_STEP_SUMMARY") else {
            return;
        };
        let mut text = format!("### {target}: {said}\n\n");
        if !self.summary.is_empty() {
            text.push_str("| | |\n|---|---|\n");
        }
        for (part, said) in &self.summary {
            let said = said.replace('|', "\\|").replace('\n', " ");
            let _ = writeln!(text, "| {part} | {said} |");
        }
        let append = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(file);
        if let Ok(mut file) = append {
            let _ = std::io::Write::write_all(&mut file, text.as_bytes());
        }
    }
}

fn ask(action: Action, tool: &str, instance: Option<usize>, recipe: Option<usize>) -> Request {
    Request {
        action,
        tool: tool.to_string(),
        instance,
        // Yes to the bin directory on PATH, as a user answers the first time.
        path: Some(true),
        recipe,
    }
}

/// The installation of `id` from `source` that the catalog calls its own.
fn found<'a>(report: &'a Report, id: &str, source: SourceKind) -> Option<(usize, &'a Instance)> {
    let tool = report.tools.iter().find(|tool| tool.id == id)?;
    let ours = |(_, instance): &(usize, &Instance)| {
        instance.source == source && instance.standing == Standing::Recommended
    };
    tool.instances.iter().enumerate().find(ours)
}

fn print_instances(report: &Report, id: &str) {
    let tool = report.tools.iter().find(|tool| tool.id == id);
    let instances = tool
        .map(|tool| tool.instances.as_slice())
        .unwrap_or_default();
    if instances.is_empty() {
        println!("the scan finds no {id}");
    }
    for instance in instances {
        println!(
            "the scan finds {id} {} from {} ({:?}) at {}",
            instance.version.as_deref().unwrap_or("?"),
            instance
                .manager
                .clone()
                .unwrap_or_else(|| name(instance.source)),
            instance.standing,
            shown(instance),
        );
    }
    for source in &report.unanswered {
        println!("{} did not say what it installed", name(*source));
    }
}

fn shown(instance: &Instance) -> String {
    let path = instance
        .path
        .as_ref()
        .map(|path| path.display().to_string());
    let path = path.unwrap_or_else(|| "(no executable)".to_string());
    match (instance.active, instance.on_path) {
        (true, _) => path,
        (false, true) => format!("{path}, shadowed"),
        (false, false) => format!("{path}, not on PATH"),
    }
}

fn heading(text: &str) {
    println!("\n== {text}");
}
