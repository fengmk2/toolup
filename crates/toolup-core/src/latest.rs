//! The update check: which installations have a newer version to move to.
//!
//! A package manager knows the newest version of its own packages, so Homebrew answers for the
//! formulae it installed. A package from npm, cargo or uv is compared with the registry that
//! package manager installs from: npm's registry, crates.io, PyPI. For a tool installed by its
//! official script, the catalog says where the maker publishes the latest version (`[latest]`).
//! For a binary Toolup installed itself, the recipe names the GitHub repository with the releases.
//! For the Node.js Vite+ keeps, `vp env current` names the newest LTS, and for its pnpm the npm
//! registry has the newest release.
//!
//! A registry whose mirror the user turned on is read at the mirror: an update installs from
//! there, and a mirror may be behind. Every request goes through the proxy the user set.
//! GitHub's API takes 60 requests an hour from an address without a token, so a request to it
//! carries the token in `GH_TOKEN` or `GITHUB_TOKEN`. No other host gets the token.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::PathBuf;
use std::time::Duration;

use crate::catalog::{Catalog, Component, Latest, Method, SourceKind};
use crate::machine::Machine;
use crate::scan::{Instance, Report};
use crate::settings::{NPM, Registries, Settings};
use crate::sources::{self, Layout};
use crate::{process, rules, scoop, version, vite_plus, winget};

/// How long Homebrew gets to answer. It may download its formula list first.
pub(crate) const BREW_LIMIT: Duration = Duration::from_secs(120);

/// How many `brew` commands the check runs at once. Each one loads Ruby and Homebrew's code.
pub(crate) const BREW_AT_ONCE: usize = 4;

/// How many registries and pages the check reads at once. A machine may have a hundred packages
/// the catalog does not list.
const PAGES_AT_ONCE: usize = 16;

/// What a part of the check that panicked reports.
const STOPPED: &str = "the check stopped unexpectedly";

/// What a part of the check that ran in its own thread found out.
fn joined<T>(handle: std::thread::ScopedJoinHandle<'_, Result<T, String>>) -> Result<T, String> {
    handle.join().unwrap_or_else(|_| Err(STOPPED.to_string()))
}

/// The most a page may hold. PyPI lists every file of every release of a package.
#[cfg(feature = "http")]
const PAGE_LIMIT: u64 = 64 * 1024 * 1024;

/// What the check reads from the network.
pub trait Web: Sync {
    /// The address a request for `url` ends at, after redirects.
    fn landing(&self, url: &str) -> Result<String, String>;
    /// The text at `url`.
    fn text(&self, url: &str) -> Result<String, String>;
    /// What `url` holds, as it arrives: a release file may be large.
    fn open(&self, url: &str) -> Result<Box<dyn Read + Send>, String> {
        Ok(Box::new(std::io::Cursor::new(self.text(url)?.into_bytes())))
    }
    /// `open` for an address that has to be HTTPS, and after a redirect too.
    fn open_https(&self, url: &str) -> Result<Box<dyn Read + Send>, String> {
        self.open(url)
    }
}

/// The network as `machine` reaches it: HTTPS through the proxy the user set in Toolup, else
/// through the one the machine's environment names. None when the build has no HTTPS client.
pub fn web(machine: &Machine) -> Box<dyn Web + Send> {
    #[cfg(feature = "http")]
    return Box::new(Https::of(machine));
    #[cfg(not(feature = "http"))]
    {
        let _ = machine;
        Box::new(Offline)
    }
}

/// No network: every request fails.
pub struct Offline;

impl Web for Offline {
    fn landing(&self, url: &str) -> Result<String, String> {
        self.text(url)
    }

    fn text(&self, url: &str) -> Result<String, String> {
        Err(format!(
            "this build of Toolup has no network access, so it did not read {url}"
        ))
    }
}

/// How long a release file gets to arrive once the server answered.
#[cfg(feature = "http")]
const DOWNLOAD_LIMIT: Duration = Duration::from_secs(30 * 60);

/// The network, over HTTPS.
#[cfg(feature = "http")]
pub struct Https {
    agent: ureq::Agent,
    /// The token for GitHub's API.
    token: Option<String>,
}

#[cfg(feature = "http")]
impl Default for Https {
    /// Through the proxy the environment of this program names, without a token.
    fn default() -> Https {
        Https::through(ureq::Proxy::try_from_env(), None)
    }
}

#[cfg(feature = "http")]
impl Https {
    fn through(proxy: Option<ureq::Proxy>, token: Option<String>) -> Https {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .user_agent(concat!("toolup/", env!("CARGO_PKG_VERSION")))
            .proxy(proxy)
            // A redirect may name another host, which must not get the token for GitHub's API.
            .redirect_auth_headers(ureq::config::RedirectAuthHeaders::Never)
            .build()
            .into();
        Https { agent, token }
    }

    /// Through the proxy the user set in Toolup. Without one, through the proxy the environment
    /// of `machine` names for HTTPS, as curl reads it. `NO_PROXY` lists the hosts to reach
    /// directly. A request to GitHub's API carries the token in `GH_TOKEN`, else in
    /// `GITHUB_TOKEN`: the GitHub CLI reads them in this order.
    pub fn of(machine: &Machine) -> Https {
        let settings = Settings::load(machine);
        let var = |names: &[&str]| names.iter().find_map(|name| machine.var(name));
        let named = var(&["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"]);
        let url = match settings.proxy.is_empty() {
            true => named,
            false => Some(settings.proxy.as_str()),
        };
        let proxy = url.and_then(|url| {
            // ureq reads the list of direct hosts only with a proxy it found itself.
            let parsed = ureq::Proxy::new(url).ok()?;
            let mut proxy = ureq::Proxy::builder(parsed.protocol())
                .host(parsed.host())
                .port(parsed.port())
                .resolve_target(parsed.resolve_target());
            if let Some(name) = parsed.username() {
                proxy = proxy.username(name);
            }
            if let Some(password) = parsed.password() {
                proxy = proxy.password(password);
            }
            let direct = var(&["NO_PROXY", "no_proxy"]).unwrap_or_default();
            for host in direct.split(',').map(str::trim) {
                if !host.is_empty() {
                    proxy = proxy.no_proxy(host);
                }
            }
            proxy.build().ok()
        });
        let token = var(&["GH_TOKEN", "GITHUB_TOKEN"]).map(str::to_string);
        Https::through(proxy, token)
    }

    /// The `Authorization` header for a request to `url`. Only GitHub's API, over HTTPS, gets
    /// the token.
    fn authorization(&self, url: &str) -> Option<String> {
        let token = self.token.as_deref()?;
        let uri: ureq::http::Uri = url.parse().ok()?;
        let api = uri.scheme() == Some(&ureq::http::uri::Scheme::HTTPS)
            && uri.host() == Some("api.github.com");
        api.then(|| format!("Bearer {token}"))
    }

    /// `request` for `url`, with the token when `url` is GitHub's API. The agent drops the header
    /// when it follows a redirect.
    fn signed<B>(&self, request: ureq::RequestBuilder<B>, url: &str) -> ureq::RequestBuilder<B> {
        match self.authorization(url) {
            Some(value) => request.header(ureq::http::header::AUTHORIZATION, value),
            None => request,
        }
    }
}

#[cfg(feature = "http")]
impl Web for Https {
    fn landing(&self, url: &str) -> Result<String, String> {
        use ureq::ResponseExt;
        let response = self
            .signed(self.agent.head(url), url)
            .call()
            .map_err(|error| error.to_string())?;
        Ok(response.get_uri().to_string())
    }

    fn text(&self, url: &str) -> Result<String, String> {
        let mut response = self
            .signed(self.agent.get(url), url)
            .call()
            .map_err(|error| error.to_string())?;
        response
            .body_mut()
            .with_config()
            .limit(PAGE_LIMIT)
            .read_to_string()
            .map_err(|error| error.to_string())
    }

    fn open(&self, url: &str) -> Result<Box<dyn Read + Send>, String> {
        // The agent's limit is for a page. A release file takes as long as the connection needs.
        let request = self.signed(self.agent.get(url), url).config();
        let request = request
            .timeout_global(None)
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_recv_response(Some(Duration::from_secs(60)))
            .timeout_recv_body(Some(DOWNLOAD_LIMIT))
            .build();
        let response = request.call().map_err(|error| error.to_string())?;
        Ok(Box::new(response.into_body().into_reader()))
    }

    fn open_https(&self, url: &str) -> Result<Box<dyn Read + Send>, String> {
        let request = self.signed(self.agent.get(url), url).config();
        let request = request.https_only(true).build();
        let response = request.call().map_err(|error| error.to_string())?;
        Ok(Box::new(response.into_body().into_reader()))
    }
}

/// The latest stable version the tool's maker publishes.
pub fn upstream(latest: &Latest, web: &dyn Web) -> Result<String, String> {
    match latest {
        Latest::Github { repo, tag } => {
            // The page of the latest release redirects to the page of its tag. This is a plain
            // web request: it does not use the GitHub API or its rate limit.
            let landed = web.landing(&format!("https://github.com/{repo}/releases/latest"))?;
            let name = landed.split_once("/releases/tag/").map(|(_, name)| name);
            let (before, after) = tag.split_once("{version}").unwrap_or((tag, ""));
            name.and_then(|name| name.strip_prefix(before)?.strip_suffix(after))
                .filter(|version| !version.is_empty())
                .map(str::to_string)
                .ok_or_else(|| format!("{repo} has no latest release tagged like `{tag}` (the request ended at {landed})"))
        }
        // The maker publishes on npm's own registry, whatever mirror npm installs from.
        Latest::Npm { package } => npm_latest(package, OFFICIAL.npm, web),
        Latest::Url { url, after } => {
            let text = web.text(url)?;
            let rest = match after {
                Some(after) => text.split_once(after.as_str()).map(|(_, rest)| rest),
                None => Some(text.as_str()),
            };
            rest.and_then(version::extract)
                .ok_or_else(|| format!("{url} shows no version"))
        }
    }
}

/// The official registries.
const OFFICIAL: Registries = Registries {
    npm: NPM,
    crates: "https://index.crates.io",
    pypi: "https://pypi.org",
};

/// The version the `latest` tag of an npm package points at, in the registry at `registry`.
fn npm_latest(package: &str, registry: &str, web: &dyn Web) -> Result<String, String> {
    named(package, "-._~@/")?;
    let text = web.text(&format!("{registry}/{package}/latest"))?;
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    json["version"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| format!("{registry} gave no version for {package}"))
}

/// The newest release of a crate that is not yanked and not a pre-release, from the index cargo
/// itself reads, at `index`. The index has one line of JSON per release.
fn crate_latest(name: &str, index: &str, web: &dyn Web) -> Result<String, String> {
    named(name, "-_")?;
    let name = name.to_ascii_lowercase();
    let dir = match name.len() {
        1 | 2 => name.len().to_string(),
        3 => format!("3/{}", &name[..1]),
        _ => format!("{}/{}", &name[..2], &name[2..4]),
    };
    let text = web.text(&format!("{index}/{dir}/{name}"))?;
    text.lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|release| release["yanked"].as_bool() != Some(true))
        .filter_map(|release| release["vers"].as_str().map(str::to_string))
        .filter(|version| !version.contains('-'))
        .reduce(|newest, version| match version::newer(&version, &newest) {
            true => version,
            false => newest,
        })
        .ok_or_else(|| format!("{index} lists no release of {name}"))
}

/// The version PyPI, or its mirror at `registry`, shows for a package: its newest release that
/// is not a pre-release.
fn pypi_latest(name: &str, registry: &str, web: &dyn Web) -> Result<String, String> {
    named(name, "-._")?;
    let text = web.text(&format!("{registry}/pypi/{name}/json"))?;
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    json["info"]["version"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| format!("{registry} gave no version for {name}"))
}

/// A package name goes into an address as it is, so it may hold only letters, digits and the
/// marks the registry allows in a name.
fn named(name: &str, marks: &str) -> Result<(), String> {
    let plain = |c: char| c.is_ascii_alphanumeric() || marks.contains(c);
    match !name.is_empty() && name.chars().all(plain) && !name.contains("..") {
        true => Ok(()),
        false => Err(format!("`{name}` is not a name the registry knows")),
    }
}

/// What the check asks about: a tool's own releases for an installation from its official
/// script, or a package in the registry of the package manager that installed it. Installations
/// that share one get one request.
type Question = (SourceKind, String);

fn question(tool: &str, instance: &Instance) -> Option<Question> {
    match instance.source {
        SourceKind::Script | SourceKind::Direct => Some((instance.source, tool.to_string())),
        // An exact default the user set in Vite+ holds the version.
        SourceKind::VitePlus if !instance.held => Some((instance.source, tool.to_string())),
        // A held installation does not follow the registry.
        SourceKind::Npm | SourceKind::Cargo | SourceKind::Uv if !instance.held => {
            Some((instance.source, instance.package.clone()?))
        }
        _ => None,
    }
}

/// `None` when there is nowhere to ask. `report` has the installation a question about Vite+
/// comes from, whose `vp` answers.
fn answer(
    question: &Question,
    catalog: &Catalog,
    machine: &Machine,
    report: &Report,
    registries: &Registries,
    web: &dyn Web,
) -> Option<Result<String, String>> {
    let (source, name) = question;
    let platform = machine.platform;
    match source {
        SourceKind::VitePlus => {
            let tool = catalog.tool(name)?;
            let recipe = tool.recipe_from(platform, SourceKind::VitePlus);
            let Some(Method::VitePlus(vite)) = recipe.map(|recipe| &recipe.method) else {
                return None;
            };
            Some(match vite.component {
                Component::Node => {
                    let found = report.tools.iter().find(|found| found.id == *name)?;
                    let kept = found
                        .instances
                        .iter()
                        .find(|instance| instance.source == SourceKind::VitePlus)?;
                    let vp = vite_plus::beside(machine, kept.path.as_deref()?)
                        .ok_or("Vite+'s `vp` is not beside its `node`");
                    vp.map_err(str::to_string)
                        .and_then(|vp| vite_plus::current(&vp, machine))
                        .map(|current| current.version)
                }
                // Vite+ downloads the npm registry's `latest` of a package manager.
                Component::Npm | Component::Pnpm | Component::Yarn | Component::Bun => {
                    upstream(tool.latest.as_ref()?, web)
                }
            })
        }
        SourceKind::Script => {
            let latest = catalog.tool(name)?.latest.as_ref()?;
            Some(upstream(latest, web))
        }
        SourceKind::Direct => {
            // The recipe that installed it says which releases it follows.
            let tool = catalog.tool(name)?;
            let recipe = tool.recipe(platform).map(|recipe| &recipe.method);
            let latest = match recipe {
                Some(Method::Direct(direct)) => Latest::Github {
                    repo: direct.repo.clone(),
                    tag: direct.tag.clone(),
                },
                _ => tool.latest.clone()?,
            };
            Some(upstream(&latest, web))
        }
        SourceKind::Npm => Some(npm_latest(name, registries.npm, web)),
        SourceKind::Cargo => Some(crate_latest(name, registries.crates, web)),
        SourceKind::Uv => Some(pypi_latest(name, registries.pypi, web)),
        _ => None,
    }
}

/// Fills `latest` and `outdated` for the installations Toolup can update: the ones from
/// Homebrew, WinGet, Scoop, npm, cargo and uv, the ones an official script installed, and the binaries
/// Toolup installed itself. What it could not find out goes to `problems`, such as a formula
/// from a tap Homebrew does not trust, and for a package the catalog does not list to that
/// package. The user's rules about updates are applied again, so
/// `outdated` with a rule means: newer, and held back.
pub fn check(mut report: Report, catalog: &Catalog, machine: &Machine, web: &dyn Web) -> Report {
    let (mut has_homebrew, mut has_winget) = (false, false);
    let mut questions: Vec<Question> = Vec::new();
    // What Homebrew's list of formulae may leave out, with the full names: the formulae from a
    // tap other than homebrew/core, and every cask.
    let mut unlisted: BTreeMap<Brewed, String> = BTreeMap::new();
    let layout = Layout::of(machine);
    for (id, instance) in report.instances_mut() {
        has_homebrew |= instance.source == SourceKind::Homebrew;
        has_winget |= instance.source == SourceKind::Winget;
        if let Some(question) = question(id, instance)
            && !questions.contains(&question)
        {
            questions.push(question);
        }
        let Some(brewed) = Brewed::of(instance) else {
            continue;
        };
        if brewed.cask {
            let full_name = sources::cask_full_name(&layout, &brewed.name);
            unlisted.insert(brewed, full_name);
        } else if let Some(path) = &instance.real_path
            && let Some(tap) = sources::homebrew_tap(&layout, path)
            && !tap.eq_ignore_ascii_case("homebrew/core")
        {
            let full_name = format!("{tap}/{}", brewed.name);
            unlisted.insert(brewed, full_name);
        }
    }

    let settings = Settings::load(machine);
    let registries = settings.mirrors.registries();
    let (settings, registries, unlisted) = (&settings, &registries, &unlisted);
    let asking = &report;
    let (homebrew, winget, answers) = std::thread::scope(|scope| {
        let homebrew =
            has_homebrew.then(|| scope.spawn(|| homebrew_outdated(machine, settings, unlisted)));
        let winget = has_winget.then(|| scope.spawn(|| winget::outdated(machine)));
        let mut answers: BTreeMap<&Question, Result<String, String>> = BTreeMap::new();
        for batch in questions.chunks(PAGES_AT_ONCE) {
            let asked: Vec<_> = batch
                .iter()
                .map(|question| {
                    let ask = move || answer(question, catalog, machine, asking, registries, web);
                    (question, scope.spawn(ask))
                })
                .collect();
            for (question, handle) in asked {
                let stopped = |_| Some(Err(STOPPED.to_string()));
                if let Some(answer) = handle.join().unwrap_or_else(stopped) {
                    answers.insert(question, answer);
                }
            }
        }
        (homebrew.map(joined), winget.map(joined), answers)
    });

    let mut problems = Vec::new();
    if let Some(Err(problem)) = &homebrew {
        problems.push(format!("Homebrew: {problem}"));
    }
    if let Some(Err(problem)) = &winget {
        problems.push(format!("WinGet: {problem}"));
    }
    // What the answers say of one installation: the newest version and whether that is an update,
    // or the question that failed and why.
    type Told = Result<(Option<String>, bool), (Question, String)>;
    let tell = |id: &str, instance: &Instance| -> Told {
        let package = instance.package.as_deref();
        let current = instance.version.as_deref();
        let compared = |latest: String| {
            let newer = current.is_some_and(|current| version::newer(&latest, current));
            (Some(latest), newer)
        };
        Ok(match instance.source {
            SourceKind::Homebrew => match (&homebrew, Brewed::of(instance)) {
                (Some(Ok(outdated)), Some(brewed)) => match outdated.get(&brewed) {
                    // The app of a cask may be newer than the one Homebrew installed.
                    Some(Ok(newer)) if brewed.cask => compared(newer.clone()),
                    Some(Ok(newer)) => (Some(newer.clone()), true),
                    Some(Err(problem)) => {
                        let question = (SourceKind::Homebrew, brewed.name);
                        return Err((question, problem.clone()));
                    }
                    None => (instance.version.clone(), false),
                },
                _ => (None, false),
            },
            // Scoop's buckets are on disk, as of the last `scoop update`.
            SourceKind::Scoop => package
                .and_then(|name| scoop::latest(machine, name))
                .map_or((None, false), compared),
            SourceKind::Winget => match (&winget, package) {
                (Some(Ok(outdated)), Some(package)) => {
                    let mut newer = outdated.iter();
                    match newer.find(|(id, _)| id.eq_ignore_ascii_case(package)) {
                        Some((_, newer)) => (Some(newer.clone()), true),
                        None => (instance.version.clone(), false),
                    }
                }
                _ => (None, false),
            },
            _ => {
                let asked = question(id, instance);
                match asked.and_then(|asked| Some((answers.get(&asked)?, asked))) {
                    Some((Ok(latest), _)) => compared(latest.clone()),
                    Some((Err(problem), asked)) => return Err((asked, problem.clone())),
                    None => (None, false),
                }
            }
        })
    };
    for tool in &mut report.tools {
        // One line per question that failed, however many installations asked it.
        let mut failed: Vec<Question> = Vec::new();
        for instance in &mut tool.instances {
            (instance.latest, instance.outdated) =
                tell(&tool.id, instance).unwrap_or_else(|(question, problem)| {
                    if !failed.contains(&question) {
                        problems.push(format!("{}: {problem}", tool.name));
                        failed.push(question);
                    }
                    (None, false)
                });
        }
    }
    // A package the catalog does not list keeps its own problem: there may be many.
    for other in &mut report.others {
        other.problem = None;
        for instance in &mut other.instances {
            (instance.latest, instance.outdated) =
                tell(&other.id, instance).unwrap_or_else(|(_, problem)| {
                    other.problem = Some(problem);
                    (None, false)
                });
        }
    }
    report.checked = true;
    // A skipped version is known only now.
    problems.extend(rules::apply(&mut report, machine).err());
    report.problems = problems;
    report
}

/// A formula or a cask, by the name Homebrew keeps it under. The two may share a name.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Brewed {
    name: String,
    cask: bool,
}

impl Brewed {
    fn of(instance: &Instance) -> Option<Brewed> {
        let name = instance.package.clone()?;
        let cask = instance.cask;
        (instance.source == SourceKind::Homebrew).then_some(Brewed { name, cask })
    }
}

/// What Homebrew says about its formulae and casks: the ones it can upgrade, with the version it
/// would install, and why it could not check one. A formula left out has nothing newer, and a
/// pinned one is left out: the user told Homebrew to keep it. Homebrew may fetch its formula list
/// first, which it does through the user's proxy and from the mirror, as an upgrade would.
///
/// Homebrew loads a formula or a cask from a third-party tap only when the user trusts the tap,
/// and its list leaves out the others without a word. So the check asks by its full name about
/// each formula of `unlisted` that the list leaves out, and about each cask there, and Homebrew
/// answers or says why not.
fn homebrew_outdated(
    machine: &Machine,
    settings: &Settings,
    unlisted: &BTreeMap<Brewed, String>,
) -> Result<BTreeMap<Brewed, Result<String, String>>, String> {
    let brew = brew(machine).ok_or("the `brew` command was not found")?;
    let mut env = settings.proxy_env();
    env.extend(settings.mirrors.homebrew_env());
    let ask = |cask: bool, name: Option<&str>| {
        let kind = if cask { "--cask" } else { "--formula" };
        let args = ["outdated", kind, "--json=v2"].into_iter().chain(name);
        let args: Vec<String> = args.map(String::from).collect();
        process::run_with(&brew, &args, &env, BREW_LIMIT)
            .ok_or_else(|| "`brew outdated` did not answer".to_string())
    };
    let mut outdated: BTreeMap<Brewed, Result<String, String>> = listed(&ask(false, None)?, false)?
        .into_iter()
        .map(|(brewed, newer)| (brewed, Ok(newer)))
        .collect();

    let unlisted: Vec<(&Brewed, &String)> = unlisted
        .iter()
        .filter(|(brewed, _)| !outdated.contains_key(*brewed))
        .collect();
    let ask = &ask;
    for batch in unlisted.chunks(BREW_AT_ONCE) {
        let answers: Vec<Result<Option<String>, String>> = std::thread::scope(|scope| {
            // One name a call: Homebrew stops at the first one it refuses.
            let asked: Vec<_> = batch
                .iter()
                .map(|(brewed, full_name)| {
                    scope.spawn(move || {
                        let output = ask(brewed.cask, Some(full_name.as_str()))?;
                        match listed(&output, brewed.cask) {
                            Ok(mut listed) => Ok(listed.remove(*brewed)),
                            Err(problem) => Err(said(&output.stderr).unwrap_or(problem)),
                        }
                    })
                })
                .collect();
            asked.into_iter().map(joined).collect()
        });
        for ((brewed, _), answer) in batch.iter().zip(answers) {
            if let Some(answer) = answer.transpose() {
                outdated.insert((*brewed).clone(), answer);
            }
        }
    }
    Ok(outdated)
}

/// The formulae or the casks a `brew outdated --json=v2` answer lists, by the name of their
/// directory in the Cellar or the Caskroom, with the version Homebrew would install. A pinned one
/// is left out.
fn listed(output: &process::Output, cask: bool) -> Result<BTreeMap<Brewed, String>, String> {
    let json: serde_json::Value =
        serde_json::from_str(&output.stdout).map_err(|_| match output.stderr.trim() {
            "" => "`brew outdated` printed no JSON".to_string(),
            stderr => format!("`brew outdated` printed no JSON: {stderr}"),
        })?;
    let kind = if cask { "casks" } else { "formulae" };
    let packages = json[kind]
        .as_array()
        .ok_or_else(|| format!("`brew outdated` listed no {kind}"))?;
    Ok(packages
        .iter()
        .filter(|package| package["pinned"].as_bool() != Some(true))
        .filter_map(|package| {
            // A formula from a tap is named `owner/tap/name`. The Cellar has the last part.
            let name = package["name"].as_str()?.rsplit('/').next()?.to_string();
            let newer = package["current_version"].as_str()?;
            let newer = match cask {
                true => sources::cask_version(newer).to_string(),
                false => sources::keg_version(newer),
            };
            Some((Brewed { name, cask }, newer))
        })
        .collect())
}

/// What Homebrew printed on stderr, on one line and without its `Error: ` mark. `None` when it
/// printed nothing there.
fn said(stderr: &str) -> Option<String> {
    let lines: Vec<&str> = stderr
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let said = lines.join(" ");
    let said = said.strip_prefix("Error: ").unwrap_or(&said);
    (!said.is_empty()).then(|| said.to_string())
}

/// Homebrew's command: the one on PATH, else the one beside a Cellar.
pub(crate) fn brew(machine: &Machine) -> Option<PathBuf> {
    machine.find_all("brew").into_iter().next().or_else(|| {
        let layout = Layout::of(machine);
        layout
            .cellars
            .iter()
            .find_map(|cellar| machine.executable_in(&cellar.parent()?.join("bin"), "brew"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A network that answers from a table.
    pub struct Pages(pub &'static [(&'static str, &'static str)]);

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

    #[test]
    fn asks_the_registry_a_package_manager_installs_from() {
        const RELEASE: &str = r#"{"name":"x","vers":"1.2.0","yanked":false}"#;
        let web = Pages(&[
            ("https://index.crates.io/1/a", RELEASE),
            ("https://index.crates.io/2/fd", RELEASE),
            ("https://index.crates.io/3/b/bat", RELEASE),
            (
                "https://index.crates.io/ca/rg/cargo-nextest",
                "{\"vers\":\"0.9.9\"}\n{\"vers\":\"0.9.146\"}\n{\"vers\":\"0.9.10\"}\nnot a release\n",
            ),
            (
                "https://index.crates.io/go/ne/gone",
                r#"{"name":"gone","vers":"1.0.0","yanked":true}"#,
            ),
            (
                "https://pypi.org/pypi/pre-commit/json",
                r#"{"info": {"version": "4.7.0"}}"#,
            ),
            (
                "https://registry.npmjs.org/@google/gemini-cli/latest",
                r#"{"version": "0.73.0"}"#,
            ),
        ]);
        // The index files a crate by the length and the first letters of its name, in lower case.
        let crate_latest = |name: &str| crate_latest(name, OFFICIAL.crates, &web);
        for name in ["a", "fd", "bat"] {
            assert_eq!(crate_latest(name).unwrap(), "1.2.0");
        }
        // The newest release by its numbers, wherever its line is.
        assert_eq!(crate_latest("Cargo-Nextest").unwrap(), "0.9.146");
        assert_eq!(
            crate_latest("gone").unwrap_err(),
            "https://index.crates.io lists no release of gone"
        );
        assert_eq!(
            pypi_latest("pre-commit", OFFICIAL.pypi, &web).unwrap(),
            "4.7.0"
        );
        let npm_latest = |name: &str| npm_latest(name, OFFICIAL.npm, &web);
        assert_eq!(npm_latest("@google/gemini-cli").unwrap(), "0.73.0");

        // A name that could change the address is not sent.
        for name in ["", "../bacon", "bacon?x=1", "ba con"] {
            let problem = crate_latest(name).unwrap_err();
            assert!(
                problem.ends_with("is not a name the registry knows"),
                "{problem}"
            );
        }
        assert!(npm_latest("@google/../x").is_err());
    }

    #[test]
    fn the_official_registries_are_the_ones_without_a_mirror() {
        assert_eq!(crate::settings::Mirrors::default().registries(), OFFICIAL);
    }

    #[test]
    fn reads_the_latest_version_from_where_the_maker_publishes_it() {
        let web = Pages(&[
            (
                "https://github.com/astral-sh/uv/releases/latest",
                "https://github.com/astral-sh/uv/releases/tag/0.13.13",
            ),
            (
                "https://github.com/jqlang/jq/releases/latest",
                "https://github.com/jqlang/jq/releases/tag/jq-1.8.2",
            ),
            (
                "https://github.com/rust-lang/rustup/releases/latest",
                "https://github.com/rust-lang/rustup/releases",
            ),
            (
                "https://registry.npmjs.org/@anthropic-ai/claude-code/latest",
                r#"{"name": "x", "version": "2.1.337"}"#,
            ),
            (
                "https://static.rust-lang.org/rustup/release-stable.toml",
                "schema-version = '1'\nversion = '1.29.3'\n",
            ),
        ]);
        let github = |repo: &str, tag: &str| Latest::Github {
            repo: repo.to_string(),
            tag: tag.to_string(),
        };
        assert_eq!(
            upstream(&github("astral-sh/uv", "{version}"), &web).unwrap(),
            "0.13.13"
        );
        assert_eq!(
            upstream(&github("jqlang/jq", "jq-{version}"), &web).unwrap(),
            "1.8.2"
        );
        assert!(
            upstream(&github("jqlang/jq", "v{version}"), &web)
                .unwrap_err()
                .contains("tagged like `v{version}`")
        );
        assert!(upstream(&github("rust-lang/rustup", "{version}"), &web).is_err());

        let npm = Latest::Npm {
            package: "@anthropic-ai/claude-code".to_string(),
        };
        assert_eq!(upstream(&npm, &web).unwrap(), "2.1.337");

        let url = "https://static.rust-lang.org/rustup/release-stable.toml".to_string();
        let page = Latest::Url {
            url: url.clone(),
            after: Some("version = '".to_string()),
        };
        assert_eq!(upstream(&page, &web).unwrap(), "1.29.3");
        let page = Latest::Url {
            url,
            after: Some("stable = ".to_string()),
        };
        assert!(
            upstream(&page, &web)
                .unwrap_err()
                .contains("shows no version")
        );
    }

    /// GitHub's API takes 60 requests an hour from an address without a token, and a shared
    /// runner spends them: the digest of fd's release came back as HTTP 403 (2026-12-18).
    #[cfg(feature = "http")]
    #[test]
    fn signs_only_requests_to_githubs_api_with_the_token_the_environment_names() {
        use crate::catalog::Platform;
        use crate::machine::Arch;
        let machine = |env: &[(&str, &str)]| Machine {
            platform: Platform::Linux,
            arch: Arch::X64,
            home: std::env::temp_dir().join("toolup-no-home"),
            path: Vec::new(),
            pathext: Vec::new(),
            env: env
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect(),
        };
        const API: &str = "https://api.github.com/repos/sharkdp/fd/releases/tags/v10.5.2";

        let https = Https::of(&machine(&[("GITHUB_TOKEN", "job")]));
        assert_eq!(https.authorization(API).as_deref(), Some("Bearer job"));
        // A release file redirects to another host, and a page or a registry is no API of GitHub.
        for url in [
            "https://github.com/sharkdp/fd/releases/download/v10.5.2/fd.tar.gz",
            "https://github.com/sharkdp/fd/releases/latest",
            "https://registry.npmjs.org/npm/latest",
            "http://api.github.com/repos/sharkdp/fd/releases/tags/v10.5.2",
            "https://api.github.com.example.test/repos/sharkdp/fd/releases/tags/v10.5.2",
        ] {
            assert_eq!(https.authorization(url), None, "{url}");
        }

        // The GitHub CLI reads GH_TOKEN before GITHUB_TOKEN.
        let both = Https::of(&machine(&[("GH_TOKEN", "mine"), ("GITHUB_TOKEN", "job")]));
        assert_eq!(both.authorization(API).as_deref(), Some("Bearer mine"));
        let gh = Https::of(&machine(&[("GH_TOKEN", "mine")]));
        assert_eq!(gh.authorization(API).as_deref(), Some("Bearer mine"));

        assert_eq!(Https::of(&machine(&[])).authorization(API), None);
        let empty = Https::of(&machine(&[("GITHUB_TOKEN", "")]));
        assert_eq!(empty.authorization(API), None);
    }
}
