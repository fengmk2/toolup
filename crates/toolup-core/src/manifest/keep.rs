//! Where the user's list comes from: an `https://` link or a file on this machine, as the settings
//! have it.
//!
//! A link follows the catalog's schedule: Toolup asks at start and once a day, unless the user
//! turned that off, and whenever they press the button. The last list that reads stays in the data
//! directory, and Toolup works with it while the link gives none. A file is read each time, and
//! nothing of it is kept.
//!
//! A list that does not read is no empty list. Without a kept copy there is no list then, and
//! nothing on the machine counts as missing from it.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::{Manifest, SIZE_LIMIT, Unreadable};
use crate::delivery::Ask;
use crate::latest::Web;
use crate::machine::Machine;
use crate::settings::Settings;
use crate::store;

const KEPT: &str = "list.toml";
const STATE: &str = "state.json";
const DAY: u64 = 24 * 60 * 60;

/// Where the kept copy of a list and the record about it are.
pub fn dir(machine: &Machine) -> PathBuf {
    machine.data_dir().join("list")
}

/// What Toolup remembers about the link in the settings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct State {
    /// The link the rest is about. The record of another link says nothing.
    source: String,
    /// When Toolup asked the link last.
    checked: Option<u64>,
    /// Why the last answer was no list.
    problem: Option<Unreadable>,
    /// When the kept copy arrived.
    fetched: Option<u64>,
    /// When Toolup first saw each entry of the kept copy, by its id.
    seen: BTreeMap<String, u64>,
    /// When the first copy arrived. An entry seen later came into the list since.
    began: u64,
}

/// Why an address in the settings, or a path to write to, is of no use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "detail", rename_all = "kebab-case")]
pub enum Refused {
    /// `http://` or another scheme. Anyone on the way could change the list.
    NotHttps,
    /// No path from the root or from `~`: Toolup has no directory to start another one from.
    NotAPath,
    /// A file is there.
    Exists,
    /// The system did not write the file.
    NotWritten(String),
}

enum Address {
    Link(String),
    File(PathBuf),
}

/// What the user typed as the address of their list, in the form the settings keep. Empty: no
/// list.
pub fn address(typed: &str, machine: &Machine) -> Result<String, Refused> {
    let typed = typed.trim();
    if !typed.is_empty() {
        resolve(typed, machine)?;
    }
    Ok(typed.to_string())
}

fn resolve(address: &str, machine: &Machine) -> Result<Address, Refused> {
    if let Some((scheme, rest)) = address.split_once("://") {
        let https = scheme.eq_ignore_ascii_case("https") && !rest.is_empty();
        let plain = !address.contains(|c: char| c.is_whitespace() || c.is_control());
        return match https && plain {
            true => Ok(Address::Link(raw(&format!("https://{rest}")))),
            false => Err(Refused::NotHttps),
        };
    }
    path(address, machine).map(Address::File)
}

fn path(typed: &str, machine: &Machine) -> Result<PathBuf, Refused> {
    let typed = typed.trim();
    let in_home = typed
        .strip_prefix("~/")
        .or_else(|| typed.strip_prefix("~\\"));
    let path = match in_home {
        Some(rest) => machine.home.join(rest),
        None => PathBuf::from(typed),
    };
    path.is_absolute().then_some(path).ok_or(Refused::NotAPath)
}

/// The address of the text behind GitHub's page of a file or of a gist. Another link stays.
fn raw(link: &str) -> String {
    let page = link.split(['?', '#']).next().unwrap_or(link);
    if let Some(rest) = page.strip_prefix("https://github.com/") {
        let mut parts = rest.splitn(4, '/');
        if let (Some(owner), Some(repo), Some("blob"), Some(file)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        {
            return format!("https://raw.githubusercontent.com/{owner}/{repo}/{file}");
        }
    }
    if let Some(rest) = page.strip_prefix("https://gist.github.com/") {
        let gist = rest.trim_end_matches('/');
        if !gist.is_empty() && !gist.split('/').any(|part| part == "raw") {
            return format!("https://gist.github.com/{gist}/raw");
        }
    }
    link.to_string()
}

/// `source` for the user to read: a link without a name, a password and what follows `?`, where
/// some sites put a secret.
pub fn shown(source: &str) -> String {
    let Some((scheme, rest)) = source.split_once("://") else {
        return source.to_string();
    };
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    let (host, path) = rest
        .split_once('/')
        .map_or((rest, None), |(host, path)| (host, Some(path)));
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    match path {
        Some(path) => format!("{scheme}://{host}/{path}"),
        None => format!("{scheme}://{host}"),
    }
}

/// What a look at the link found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// It was not the time to look, or there is no link.
    Skipped,
    Same,
    Updated,
    Failed(Unreadable),
}

/// Asks the link in the settings for the list, at the time `now`. A list that reads takes the
/// place of the kept one.
pub fn refresh(machine: &Machine, web: &dyn Web, ask: Ask, now: u64) -> Outcome {
    let settings = Settings::load(machine).list;
    let Ok(Address::Link(link)) = resolve(&settings.source, machine) else {
        return Outcome::Skipped;
    };
    let mut state = state(machine, &settings.source);
    let old = |at: u64| now.saturating_sub(at) >= DAY;
    let wanted = match ask {
        Ask::Manual => true,
        Ask::Start => settings.auto,
        Ask::Daily => settings.auto && state.checked.is_none_or(old),
    };
    if !wanted {
        return Outcome::Skipped;
    }
    state.checked = Some(now);
    let outcome = match fetch(web, &link).and_then(|text| Ok((Manifest::parse(&text)?, text))) {
        Ok((list, text)) => match keep(machine, &mut state, &list, &text, now) {
            Ok(outcome) => outcome,
            Err(error) => Outcome::Failed(Unreadable::NoAnswer(error)),
        },
        Err(problem) => Outcome::Failed(problem),
    };
    state.problem = match &outcome {
        Outcome::Failed(problem) => Some(problem.clone()),
        _ => None,
    };
    if let Ok(text) = serde_json::to_string_pretty(&state) {
        // The link may hold a secret. Without the record, the next look starts afresh.
        let _ = store::save_private(&dir(machine).join(STATE), &text);
    }
    outcome
}

fn keep(
    machine: &Machine,
    state: &mut State,
    list: &Manifest,
    text: &str,
    now: u64,
) -> Result<Outcome, String> {
    let file = dir(machine).join(KEPT);
    let before = state
        .fetched
        .and_then(|_| std::fs::read_to_string(&file).ok());
    let same = before.as_deref() == Some(text);
    if !same {
        store::save_private(&file, text).map_err(|error| format!("{}: {error}", file.display()))?;
    }
    if before.is_none() {
        state.began = now;
        state.seen.clear();
    }
    let seen = list.entries.iter().map(|entry| {
        let id = entry.id();
        let at = state.seen.get(&id).copied().unwrap_or(now);
        (id, at)
    });
    state.seen = seen.collect();
    state.fetched = Some(now);
    Ok(if same {
        Outcome::Same
    } else {
        Outcome::Updated
    })
}

fn fetch(web: &dyn Web, link: &str) -> Result<String, Unreadable> {
    read(web.open_https(link).map_err(Unreadable::NoAnswer)?)
}

fn read(from: impl Read) -> Result<String, Unreadable> {
    let mut bytes = Vec::new();
    from.take(SIZE_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| Unreadable::NoAnswer(error.to_string()))?;
    if bytes.len() > SIZE_LIMIT {
        // GitHub's page of a repository is larger than any list.
        let page = bytes.trim_ascii_start().starts_with(b"<");
        return Err(match page {
            true => Unreadable::WebPage,
            false => Unreadable::TooLarge,
        });
    }
    String::from_utf8(bytes).map_err(|_| Unreadable::NotToml("this is not text".to_string()))
}

/// The record about `source`, or an empty one when Toolup has none.
fn state(machine: &Machine, source: &str) -> State {
    let text = std::fs::read_to_string(dir(machine).join(STATE)).unwrap_or_default();
    let state: State = serde_json::from_str(&text).unwrap_or_default();
    match state.source == source {
        true => state,
        false => State {
            source: source.to_string(),
            ..State::default()
        },
    }
}

/// The list Toolup works with, and what the interface shows about it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Current {
    /// `None`: there is no list, or none that reads.
    pub list: Option<Manifest>,
    pub status: Status,
    /// When an entry came into the list, by its id, for the ones that came after the user gave
    /// the link.
    pub added: BTreeMap<String, u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Status {
    /// The address as the settings have it. Empty: the user has no list.
    pub source: String,
    /// The address without what may be secret in it.
    pub shown: String,
    /// The address is a link. Else it is a file.
    pub link: bool,
    /// Ask the link at start and once a day.
    pub auto: bool,
    pub name: Option<String>,
    /// There is a list to work with.
    pub in_force: bool,
    pub entries: usize,
    /// When Toolup asked the link last, and when the list it works with arrived.
    pub checked: Option<u64>,
    pub fetched: Option<u64>,
    /// Why the last answer of the link, or the file, was no list.
    pub problem: Option<Unreadable>,
}

/// The list in force. Asks no network.
pub fn current(machine: &Machine) -> Current {
    let settings = Settings::load(machine).list;
    let mut current = Current::default();
    current.status.auto = settings.auto;
    if settings.source.is_empty() {
        return current;
    }
    current.status.shown = shown(&settings.source);
    let list = match resolve(&settings.source, machine) {
        Ok(Address::File(path)) => std::fs::File::open(&path)
            .map_err(|error| Unreadable::NoAnswer(error.to_string()))
            .and_then(read)
            .and_then(|text| Manifest::parse(&text)),
        Ok(Address::Link(_)) => {
            let state = state(machine, &settings.source);
            current.status.link = true;
            current.status.checked = state.checked;
            current.status.problem = state.problem;
            let kept = state.fetched.and_then(|at| {
                let file = std::fs::File::open(dir(machine).join(KEPT)).ok()?;
                current.status.fetched = Some(at);
                Some(read(file).and_then(|text| Manifest::parse(&text)))
            });
            let later = state.seen.into_iter().filter(|(_, at)| *at > state.began);
            current.added = later.collect();
            match kept {
                Some(list) => list,
                None => {
                    current.status.source = settings.source;
                    return current;
                }
            }
        }
        // A settings file somebody edited.
        Err(refused) => Err(Unreadable::NoAnswer(match refused {
            Refused::NotHttps => "the address is no https:// link".to_string(),
            _ => "the address is no path from the root or from `~`".to_string(),
        })),
    };
    current.status.source = settings.source;
    match list {
        Ok(list) => {
            current.status.in_force = true;
            current.status.name.clone_from(&list.name);
            current.status.entries = list.entries.len();
            current.list = Some(list);
        }
        Err(problem) => current.status.problem = Some(problem),
    }
    current
}

/// Writes `text` into a new file at the path the user typed, and gives the path. A file that is
/// there stays as it is.
pub fn write_new(typed: &str, text: &str, machine: &Machine) -> Result<PathBuf, Refused> {
    use std::io::Write;
    let path = path(typed, machine)?;
    let failed = |error: std::io::Error| match error.kind() {
        std::io::ErrorKind::AlreadyExists => Refused::Exists,
        _ => Refused::NotWritten(error.to_string()),
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|error| Refused::NotWritten(error.to_string()))?;
    }
    let mut file = std::fs::File::create_new(&path).map_err(failed)?;
    file.write_all(text.as_bytes()).map_err(failed)?;
    Ok(path)
}
