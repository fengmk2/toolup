//! The Toolup core for the interface: the catalog and the look for a newer one, the scan, the
//! update check, the tasks, their history, the user's rules about updates, the user's list of
//! tools and the user's settings. Values cross as JSON. `src/core.ts` has their TypeScript types.

use std::sync::{Mutex, OnceLock, PoisonError, RwLock};
use std::time::Duration;

use nsh_core::prelude::*;
use serde_json::json;
use toolup_core::delivery::{self, Ask, Current, Outcome, Shipped};
use toolup_core::history::History;
use toolup_core::latest;
use toolup_core::machine;
use toolup_core::manifest::{self, Formulae, keep};
use toolup_core::open;
use toolup_core::rules;
use toolup_core::settings::{self, MIRRORS, PROXY_VARS};
use toolup_core::shell;
use toolup_core::tasks::{self, Plan, Refusal, Request, Step};
use toolup_core::{Catalog, Machine, Report, Settings, Tasks};

/// How many lines of an earlier task's output go to the interface: it draws the end of a long
/// output, and the history file has all of it.
const SHOWN_LINES: usize = 400;

/// How this program was installed, from where its executable lies.
fn installed_by() -> Option<toolup_core::SourceKind> {
    let exe = std::env::current_exe().ok()?;
    machine::installed_by(&exe.canonicalize().unwrap_or(exe))
}

#[native_module("toolup-native")]
fn native(registry: &mut Registry) {
    registry.module::<Toolup>();
}

/// The Toolup core.
#[module]
pub struct Toolup;

#[module]
impl Toolup {
    /// The tools of the catalog the app works with, each with its recipes, as JSON: `Tool[]`.
    pub fn catalog() -> String {
        serde_json::to_string(current().catalog.tools()).unwrap_or_default()
    }

    /// Asks for a newer catalog, off the interface's thread. `ask` says why: "start", "daily"
    /// (the app has been running for a while) or "manual". Resolves to `{ "updated": boolean,
    /// "preferences": Preferences }`. `updated`: the app works with another catalog now, and
    /// what `catalog` and `scan` gave before is out of date.
    pub async fn refresh(ask: String) -> Result<String, String> {
        let ask = reason(&ask)?;
        let looked = blocking(move || {
            let machine = Machine::current();
            let shipped = Shipped::builtin();
            let web = latest::web(&machine);
            let outcome = delivery::refresh(&machine, &shipped, &*web, ask, delivery::now());
            let mut updated = false;
            if outcome != Outcome::Skipped {
                // What the data directory has now: a newer catalog, or none any more once
                // npm's registry had another than the one a mirror gave.
                let next = delivery::load(&machine, &shipped);
                let mut shelf = shelf().write().unwrap_or_else(PoisonError::into_inner);
                updated = shelf.info != next.info;
                *shelf = next;
            }
            json!({ "updated": updated, "preferences": preferences(&machine) }).to_string()
        });
        looked
            .await
            .map_err(|error| format!("the look for a newer catalog stopped: {error}"))
    }

    /// Scans this machine for installed tools, off the interface's thread. Resolves to the
    /// report as JSON: `Report`.
    pub async fn scan() -> Result<String, String> {
        let catalog = current().catalog;
        let report = blocking(move || toolup_core::scan(&catalog, &Machine::current()));
        let report = report
            .await
            .map_err(|error| format!("the scan stopped: {error}"))?;
        serde_json::to_string(&report).map_err(|error| error.to_string())
    }

    /// Asks each source for its latest versions: Homebrew for its formulae, and the pages the
    /// catalog names for the tools an official script installed. Takes a report as JSON and
    /// resolves to it with `latest` and `outdated` filled in. Changes nothing on the machine.
    /// The requests go through the user's proxy, and to the mirrors the user turned on.
    pub async fn check(report: String) -> Result<String, String> {
        let report: Report = serde_json::from_str(&report).map_err(|error| error.to_string())?;
        let catalog = current().catalog;
        let checked = blocking(move || {
            let machine = Machine::current();
            let web = latest::web(&machine);
            latest::check(report, &catalog, &machine, &*web)
        });
        let checked = checked
            .await
            .map_err(|error| format!("the update check stopped: {error}"))?;
        serde_json::to_string(&checked).map_err(|error| error.to_string())
    }

    /// What a request would run, without running it. Takes the report the request refers to and
    /// the request (`Request`) as JSON. Returns `{ "plan": Plan, "lines": string[] }`, or
    /// `{ "refusal": Refusal }` when Toolup does not offer the action. The answer to an install
    /// also has `methods`: the install methods this machine is offered, by their places in the
    /// tool's `recipes`, the recommended one first.
    pub fn plan(report: String, request: String) -> String {
        let catalog = current().catalog;
        let methods = methods(&report, &request, &catalog);
        let mut answer = match planned(&report, &request, &catalog) {
            Ok(Ok(plan)) => {
                let lines: Vec<String> = plan.steps.iter().map(Step::line).collect();
                json!({ "plan": plan, "lines": lines })
            }
            Ok(Err(refusal)) => json!({ "refusal": refusal }),
            Err(error) => return json!({ "error": error }).to_string(),
        };
        if let Some(methods) = methods {
            answer["methods"] = json!(methods);
        }
        answer.to_string()
    }

    /// Starts the task of a request. The core plans it again from the same report, so what runs
    /// is what `plan` showed. Returns `{ "id": number }`, or `{ "refusal": Refusal }`.
    pub fn start(report: String, request: String) -> String {
        // The catalog the plan is made from is the one the task's checks read.
        let catalog = current().catalog;
        match planned(&report, &request, &catalog) {
            Ok(Ok(plan)) => {
                let machine = Machine::current();
                // The answer to the offer to put the bin directory on PATH is where the next
                // plan starts from. A task runs whether or not the answer could be kept.
                if let Some(offer) = &plan.path {
                    let _ = shell::remember(&machine, offer);
                }
                json!({ "id": Tasks::global().start_with(plan, machine, catalog) }).to_string()
            }
            Ok(Err(refusal)) => json!({ "refusal": refusal }).to_string(),
            Err(error) => json!({ "error": error }).to_string(),
        }
    }

    /// The task events after the first `cursor` ones: `{ "cursor": number, "events": Event[] }`.
    /// Waits up to two seconds for one when there is none yet.
    pub async fn events(cursor: u32) -> Result<String, String> {
        let read =
            blocking(move || Tasks::global().events(cursor as usize, Duration::from_secs(2)));
        let (cursor, events) = read
            .await
            .map_err(|error| format!("reading the tasks stopped: {error}"))?;
        Ok(json!({ "cursor": cursor, "events": events }).to_string())
    }

    /// Stops a task: one that waits never starts, a running one has its command ended.
    pub fn cancel(id: u32) {
        Tasks::global().cancel(id);
    }

    /// The tasks that ended, oldest first, as JSON: `Past[]`. Each has the end of its output,
    /// the count of the lines before it, and the file with all of it.
    pub async fn history() -> Result<String, String> {
        let read = blocking(|| History::of(&Machine::current()).list());
        let records = read
            .await
            .map_err(|error| format!("reading the history stopped: {error}"))?;
        let past: Vec<serde_json::Value> = records
            .into_iter()
            .map(|(file, mut record)| {
                let earlier = record.output.len().saturating_sub(SHOWN_LINES);
                record.output.drain(..earlier);
                json!({ "file": file, "earlier": earlier, "record": record })
            })
            .collect();
        Ok(serde_json::Value::from(past).to_string())
    }

    /// What asking once more for a task would run now. Takes the report and the task's plan as
    /// JSON. Returns `{ "request": Request, "plan": Plan, "lines": string[] }`, or
    /// `{ "refusal": Refusal }` when Toolup does not offer it on this report.
    pub fn again(report: String, plan: String) -> String {
        let asked = || -> Result<Result<(Request, Plan), Refusal>, String> {
            let report: Report =
                serde_json::from_str(&report).map_err(|error| format!("the report: {error}"))?;
            let plan: Plan =
                serde_json::from_str(&plan).map_err(|error| format!("the plan: {error}"))?;
            let Some(request) = tasks::again(&plan, &report) else {
                return Ok(Err(Refusal::NoInstance));
            };
            let machine = Machine::current();
            let planned = tasks::plan(&current().catalog, &machine, &report, &request);
            Ok(planned.map(|plan| (request, plan)))
        };
        match asked() {
            Ok(Ok((request, plan))) => {
                let lines: Vec<String> = plan.steps.iter().map(Step::line).collect();
                json!({ "request": request, "plan": plan, "lines": lines }).to_string()
            }
            Ok(Err(refusal)) => json!({ "refusal": refusal }).to_string(),
            Err(error) => json!({ "error": error }).to_string(),
        }
    }

    /// Sets the user's rule about the updates of one installation, and keeps it on this machine.
    /// Takes the report and `{ "tool": string, "instance": number, "rule": "pin" | "skip" |
    /// "clear" }` as JSON. Returns `{ "report": Report }` with the rules applied, or
    /// `{ "error": string }`.
    pub fn rule(report: String, request: String) -> String {
        let ruled = || -> Result<Report, String> {
            let mut report: Report =
                serde_json::from_str(&report).map_err(|error| format!("the report: {error}"))?;
            let request: rules::Request =
                serde_json::from_str(&request).map_err(|error| format!("the request: {error}"))?;
            let machine = Machine::current();
            rules::set(
                &mut report,
                &machine,
                &request.tool,
                request.instance,
                request.rule,
            )?;
            Ok(report)
        };
        match ruled() {
            Ok(report) => json!({ "report": report }).to_string(),
            Err(error) => json!({ "error": error }).to_string(),
        }
    }

    /// Opens an installation, off the interface's thread: its app, or its command in a new
    /// terminal window, as its `opens` in the report says. Takes the report and `{ "tool": string,
    /// "instance": number }` as JSON. Resolves once the system took the request.
    pub async fn open(report: String, request: String) -> Result<(), String> {
        let report: Report =
            serde_json::from_str(&report).map_err(|error| format!("the report: {error}"))?;
        let request: open::Request =
            serde_json::from_str(&request).map_err(|error| format!("the request: {error}"))?;
        let catalog = current().catalog;
        let opened = blocking(move || open::open(&catalog, &Machine::current(), &report, &request));
        opened
            .await
            .map_err(|error| format!("opening the tool stopped: {error}"))?
    }

    /// How this program was installed, as JSON: "homebrew", "scoop", "script" or `null`. The
    /// desktop app does not update itself under Scoop.
    pub fn installed_by() -> String {
        serde_json::to_string(&installed_by()).unwrap_or_default()
    }

    /// The user's settings and what the settings page shows beside them, as JSON: `Preferences`.
    pub fn settings() -> String {
        preferences(&Machine::current()).to_string()
    }

    /// Keeps the proxy and the mirrors of `{ "proxy": string, "mirrors": Mirrors }`, and with
    /// `"catalog": { "auto": boolean }` whether the app looks for a newer catalog by itself.
    /// Returns `Preferences` as they are now, or `{ "error": string }` when the proxy is no
    /// address or the file could not be written.
    pub fn configure(wanted: String) -> String {
        let machine = Machine::current();
        let set = || -> Result<(), String> {
            let asked: serde_json::Value =
                serde_json::from_str(&wanted).map_err(|error| format!("the settings: {error}"))?;
            let auto = asked
                .pointer("/catalog/auto")
                .and_then(|auto| auto.as_bool());
            let wanted: Settings =
                serde_json::from_value(asked).map_err(|error| format!("the settings: {error}"))?;
            // What this call does not carry stays as the file has it.
            let mut settings = Settings::load(&machine);
            settings.proxy = settings::proxy(&wanted.proxy)?;
            settings.mirrors = wanted.mirrors;
            settings.catalog.auto = auto.unwrap_or(settings.catalog.auto);
            let kept = settings.save(&machine);
            kept.map_err(|error| format!("the settings were not kept: {error}"))
        };
        match set() {
            Ok(()) => preferences(&machine).to_string(),
            Err(error) => json!({ "error": error }).to_string(),
        }
    }

    /// Keeps the language and the appearance the app shows: `language` is `system`, `en` or
    /// `zh`, `appearance` is `system`, `light` or `dark`. Returns `Preferences` as they are now,
    /// or `{ "error": string }`.
    pub fn display(language: String, appearance: String) -> String {
        let machine = Machine::current();
        let set = || -> Result<(), String> {
            let mut settings = Settings::load(&machine);
            settings.language = serde_json::from_value(json!(language))
                .map_err(|error| format!("the language: {error}"))?;
            settings.appearance = serde_json::from_value(json!(appearance))
                .map_err(|error| format!("the appearance: {error}"))?;
            let kept = settings.save(&machine);
            kept.map_err(|error| format!("the settings were not kept: {error}"))
        };
        match set() {
            Ok(()) => preferences(&machine).to_string(),
            Err(error) => json!({ "error": error }).to_string(),
        }
    }

    /// Asks the link of the user's list for it, off the interface's thread. `ask` as in
    /// `refresh`. What came of it is in what `listing` gives next. Without a link this does
    /// nothing.
    pub async fn refresh_list(ask: String) -> Result<(), String> {
        let ask = reason(&ask)?;
        let looked = blocking(move || {
            let machine = Machine::current();
            let web = latest::web(&machine);
            keep::refresh(&machine, &*web, ask, delivery::now());
        });
        looked
            .await
            .map_err(|error| format!("the look for the list stopped: {error}"))
    }

    /// The user's list beside what a scan found: `{ "status": ListStatus, "compared": Compared |
    /// null }`. Takes the report as JSON, or an empty text for the status alone. `compared` is
    /// `null` too when there is no list, or none that reads. May ask Homebrew what it calls a
    /// formula the list names. Asks no link.
    pub async fn listing(report: String) -> Result<String, String> {
        let report: Option<Report> = match report.is_empty() {
            true => None,
            false => Some(serde_json::from_str(&report).map_err(|error| error.to_string())?),
        };
        let catalog = current().catalog;
        let compared = blocking(move || {
            let machine = Machine::current();
            let current = keep::current(&machine);
            let compared = current.list.as_ref().zip(report).map(|(list, report)| {
                let mut formulae = formulae().lock().unwrap_or_else(PoisonError::into_inner);
                formulae.ask(list, &report, &machine);
                manifest::compare(list, &formulae, &current.added, &catalog, &machine, &report)
            });
            json!({ "status": current.status, "compared": compared }).to_string()
        });
        compared
            .await
            .map_err(|error| format!("reading the list stopped: {error}"))
    }

    /// Keeps where the user's list is (a link or a path, empty for no list) and whether the app
    /// asks a link by itself. Returns `Preferences`, `{ "refused": Refused }` when the address is
    /// of no use, or `{ "error": string }`.
    pub fn set_list(source: String, auto: bool) -> String {
        let machine = Machine::current();
        let source = match keep::address(&source, &machine) {
            Ok(source) => source,
            Err(refused) => return json!({ "refused": refused }).to_string(),
        };
        let mut settings = Settings::load(&machine);
        settings.list.source = source;
        settings.list.auto = auto;
        match settings.save(&machine) {
            Ok(()) => preferences(&machine).to_string(),
            Err(error) => {
                json!({ "error": format!("the settings were not kept: {error}") }).to_string()
            }
        }
    }

    /// A list of what the user put on this machine, as the text of a file. Takes the report as
    /// JSON.
    pub fn export_list(report: String) -> Result<String, String> {
        let report: Report = serde_json::from_str(&report).map_err(|error| error.to_string())?;
        Ok(manifest::export(&report))
    }

    /// Writes `text` into a new file at the path the user typed. Returns `{ "file": string }`, or
    /// `{ "refused": Refused }`. A file that is there stays as it is.
    pub fn save_list(path: String, text: String) -> String {
        match keep::write_new(&path, &text, &Machine::current()) {
            Ok(file) => json!({ "file": file }).to_string(),
            Err(refused) => json!({ "refused": refused }).to_string(),
        }
    }

    /// Adds the line that puts the bin directory on PATH to the configuration of the user's
    /// shell, or takes it out. Returns `Preferences`, or `{ "error": string }`.
    pub fn path(add: bool) -> String {
        let machine = Machine::current();
        match shell::set(&machine, add) {
            Ok(_) => preferences(&machine).to_string(),
            Err(error) => json!({ "error": error }).to_string(),
        }
    }
}

/// Why the app asks for a newer catalog or for the user's list.
fn reason(ask: &str) -> Result<Ask, String> {
    match ask {
        "start" => Ok(Ask::Start),
        "daily" => Ok(Ask::Daily),
        "manual" => Ok(Ask::Manual),
        other => Err(format!("`{other}` is no reason to ask")),
    }
}

/// What Homebrew said about the formulae the user's list names, for as long as the app runs.
fn formulae() -> &'static Mutex<Formulae> {
    static FORMULAE: OnceLock<Mutex<Formulae>> = OnceLock::new();
    FORMULAE.get_or_init(Mutex::default)
}

/// The catalog the app works with: the built-in one, or a newer one the data directory has.
fn shelf() -> &'static RwLock<Current> {
    static SHELF: OnceLock<RwLock<Current>> = OnceLock::new();
    SHELF.get_or_init(|| RwLock::new(delivery::load(&Machine::current(), &Shipped::builtin())))
}

fn current() -> Current {
    let shelf = shelf().read().unwrap_or_else(PoisonError::into_inner);
    shelf.clone()
}

/// The settings, the file they are in, the mirrors of the preset, the proxy this program
/// started with (without a login), where the bin directory stands with PATH, which catalog the
/// app works with, and how this program was installed (Homebrew, Scoop, or `null`). The proxy the user set crosses with its login: the settings page is
/// where the user typed it.
fn preferences(machine: &Machine) -> serde_json::Value {
    let inherited = PROXY_VARS.iter().find_map(|name| machine.var(name));
    json!({
        "settings": Settings::load(machine),
        "file": Settings::file(machine),
        "mirrors": MIRRORS,
        "inherited_proxy": inherited.map(settings::without_login),
        "path": shell::state(machine),
        "catalog": delivery::status(machine, &Shipped::builtin(), &current()),
        "installed_by": installed_by(),
    })
}

/// The install methods of the tool an install request names, as `plan` gives them. `None` for
/// another action.
fn methods(report: &str, request: &str, catalog: &Catalog) -> Option<Vec<usize>> {
    let report: Report = serde_json::from_str(report).ok()?;
    let request: Request = serde_json::from_str(request).ok()?;
    if request.action != tasks::Action::Install {
        return None;
    }
    let tool = catalog.tool(&request.tool)?;
    let offered = tasks::methods(tool, &Machine::current(), &report);
    Some(
        offered
            .into_iter()
            .filter_map(|recipe| tool.index_of(recipe))
            .collect(),
    )
}

fn planned(
    report: &str,
    request: &str,
    catalog: &Catalog,
) -> Result<Result<Plan, Refusal>, String> {
    let report: Report =
        serde_json::from_str(report).map_err(|error| format!("the report: {error}"))?;
    let request: Request =
        serde_json::from_str(request).map_err(|error| format!("the request: {error}"))?;
    Ok(tasks::plan(catalog, &Machine::current(), &report, &request))
}
