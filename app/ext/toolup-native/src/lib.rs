//! The Toolup core for the interface: the catalog, the scan, the update check, the tasks, their
//! history and the user's rules about updates. Values cross as JSON. `src/core.ts` has their
//! TypeScript types.

use std::time::Duration;

use nsh_core::prelude::*;
use serde_json::json;
use toolup_core::history::History;
use toolup_core::latest::{self, Https};
use toolup_core::rules;
use toolup_core::shell;
use toolup_core::tasks::{self, Plan, Refusal, Request, Step};
use toolup_core::{Catalog, Machine, Report, Tasks};

/// How many lines of an earlier task's output go to the interface: it draws the end of a long
/// output, and the history file has all of it.
const SHOWN_LINES: usize = 400;

#[native_module("toolup-native")]
fn native(registry: &mut Registry) {
    registry.module::<Toolup>();
}

/// The Toolup core.
#[module]
pub struct Toolup;

#[module]
impl Toolup {
    /// The tools of the built-in catalog with their recipes, as JSON: `Tool[]`.
    pub fn catalog() -> String {
        serde_json::to_string(Catalog::builtin().tools()).unwrap_or_default()
    }

    /// Scans this machine for installed tools, off the interface's thread. Resolves to the
    /// report as JSON: `Report`.
    pub async fn scan() -> Result<String, String> {
        let report = blocking(|| toolup_core::scan(Catalog::builtin(), &Machine::current()));
        let report = report
            .await
            .map_err(|error| format!("the scan stopped: {error}"))?;
        serde_json::to_string(&report).map_err(|error| error.to_string())
    }

    /// Asks each source for its latest versions: Homebrew for its formulae, and the pages the
    /// catalog names for the tools an official script installed. Takes a report as JSON and
    /// resolves to it with `latest` and `outdated` filled in. Changes nothing on the machine.
    pub async fn check(report: String) -> Result<String, String> {
        let report: Report = serde_json::from_str(&report).map_err(|error| error.to_string())?;
        let checked = blocking(move || {
            latest::check(
                report,
                Catalog::builtin(),
                &Machine::current(),
                &Https::default(),
            )
        });
        let checked = checked
            .await
            .map_err(|error| format!("the update check stopped: {error}"))?;
        serde_json::to_string(&checked).map_err(|error| error.to_string())
    }

    /// What a request would run, without running it. Takes the report the request refers to and
    /// the request (`Request`) as JSON. Returns `{ "plan": Plan, "lines": string[] }`, or
    /// `{ "refusal": Refusal }` when Toolup does not offer the action.
    pub fn plan(report: String, request: String) -> String {
        match planned(&report, &request) {
            Ok(Ok(plan)) => {
                let lines: Vec<String> = plan.steps.iter().map(Step::line).collect();
                json!({ "plan": plan, "lines": lines }).to_string()
            }
            Ok(Err(refusal)) => json!({ "refusal": refusal }).to_string(),
            Err(error) => json!({ "error": error }).to_string(),
        }
    }

    /// Starts the task of a request. The core plans it again from the same report, so what runs
    /// is what `plan` showed. Returns `{ "id": number }`, or `{ "refusal": Refusal }`.
    pub fn start(report: String, request: String) -> String {
        match planned(&report, &request) {
            Ok(Ok(plan)) => {
                let machine = Machine::current();
                // The answer to the offer to put the bin directory on PATH is where the next
                // plan starts from. A task runs whether or not the answer could be kept.
                if let Some(offer) = &plan.path {
                    let _ = shell::remember(&machine, offer);
                }
                json!({ "id": Tasks::global().start(plan, machine) }).to_string()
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
            let planned = tasks::plan(Catalog::builtin(), &machine, &report, &request);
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
}

fn planned(report: &str, request: &str) -> Result<Result<Plan, Refusal>, String> {
    let report: Report =
        serde_json::from_str(report).map_err(|error| format!("the report: {error}"))?;
    let request: Request =
        serde_json::from_str(request).map_err(|error| format!("the request: {error}"))?;
    Ok(tasks::plan(
        Catalog::builtin(),
        &Machine::current(),
        &report,
        &request,
    ))
}
