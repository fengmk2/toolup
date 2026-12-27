//! The catalog: one file per tool, with the install methods chosen for each platform. Most tools
//! have one method per platform. Node.js, pnpm and Bun have two: through Vite+, or another.
//!
//! `catalog/README.md` documents the file format.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{self, Path};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

/// The newest data format this version of the app reads. A file with a higher number needs a
/// newer app. Format 2 lets a platform have several recipes: Toolup 0.4.0 reads format 1 only, and
/// keeps its own file of a tool whose file has several.
pub const FORMAT: u32 = 2;

// `FILES`: the tool files built into the app. `VERSION`: the version of the catalog they are, a
// number of `stamp`. `PACKAGE`: the npm package the catalog is published as. `PUBLISHED`: whether
// this build asks a registry for a newer one (`delivery`).
include!(concat!(env!("OUT_DIR"), "/catalog_files.rs"));

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Macos,
    Linux,
    Windows,
}

impl Platform {
    pub const ALL: [Platform; 3] = [Platform::Macos, Platform::Linux, Platform::Windows];

    /// The platform this program was built for.
    pub fn current() -> Platform {
        if cfg!(target_os = "macos") {
            Platform::Macos
        } else if cfg!(windows) {
            Platform::Windows
        } else {
            Platform::Linux
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Platform::Macos => "macos",
            Platform::Linux => "linux",
            Platform::Windows => "windows",
        }
    }
}

/// A text in the two languages of the app.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Text {
    pub en: String,
    pub zh: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Category {
    Runtimes,
    PackageManagers,
    Vcs,
    Ai,
    ModernUnix,
    Containers,
    Cloud,
    Databases,
    Build,
}

/// Where an installed tool came from. Recipes use the first nine. The scan also reports the
/// last three, which Toolup shows and does not manage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    /// The tool's official install script or installer.
    Script,
    /// An official binary that Toolup downloads, verifies and places itself.
    Direct,
    Homebrew,
    Winget,
    Scoop,
    Npm,
    Cargo,
    Uv,
    /// Vite+ keeps this Node.js or package manager (npm, pnpm, Yarn, Bun), through `vp env`.
    #[serde(rename = "vite-plus")]
    VitePlus,
    /// A version manager (fnm, mise, nvm, rustup, Volta, vp) keeps this executable, or it came
    /// with a Node.js (npm, Corepack's shims): `manager` names which.
    Manager,
    /// Part of the operating system, or installed by its package manager.
    System,
    Unknown,
}

impl SourceKind {
    /// Whether Toolup can update and uninstall through this source.
    pub fn is_managed(self) -> bool {
        !matches!(
            self,
            SourceKind::Manager | SourceKind::System | SourceKind::Unknown
        )
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Tool {
    pub id: String,
    pub name: String,
    pub description: Text,
    pub homepage: String,
    pub category: Category,
    /// The executables the tool puts on PATH. The first one identifies the tool.
    pub bins: Vec<String>,
    /// The arguments that make the first executable print its version.
    pub version_args: Vec<String>,
    /// The first executable, run without arguments, is a session the user works in: the terminal
    /// window the app opens runs it. Any other command waits at the prompt there.
    pub terminal: bool,
    /// Where the tool's maker publishes its latest stable version. A package manager knows the
    /// latest version of its own packages. This is for the tools installed by an official script.
    pub latest: Option<Latest>,
    pub recipes: Vec<Recipe>,
}

/// Where to read a tool's latest stable version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "from", rename_all = "lowercase")]
pub enum Latest {
    /// The latest release of a GitHub repository. `tag` spells its tag, with `{version}`.
    Github { repo: String, tag: String },
    /// The `latest` tag of a package on the npm registry.
    Npm { package: String },
    /// A page of the maker's. The version is the first one after the text `after`, or the first
    /// one on the page.
    Url { url: String, after: Option<String> },
}

impl Tool {
    /// The first install method for `platform`: the recommended one, before the machine is known.
    pub fn recipe(&self, platform: Platform) -> Option<&Recipe> {
        self.recipes_for(platform).next()
    }

    /// The install methods for `platform`, the recommended one first.
    pub fn recipes_for(&self, platform: Platform) -> impl Iterator<Item = &Recipe> {
        self.recipes
            .iter()
            .filter(move |recipe| recipe.platforms.contains(&platform))
    }

    /// The method for `platform` that installs from `source`: the one an installation from there
    /// updates and uninstalls by.
    pub fn recipe_from(&self, platform: Platform, source: SourceKind) -> Option<&Recipe> {
        self.recipes_for(platform)
            .find(|recipe| recipe.method.kind() == Some(source))
    }

    /// The methods Toolup offers for `platform` on a machine, the recommended one first.
    /// `installed` says whether the machine has a tool, by id. `vite_plus_forbidden`: the machine
    /// sets `VP_ENV_FORBIDDEN=1`, under which `vp env` installs nothing.
    ///
    /// A `takes_over` recipe whose required tools are all installed is the only method. Otherwise
    /// every method that installs is offered, and a withdrawn or unsupported one only when no
    /// other is left, so its page can say why.
    pub fn offered(
        &self,
        platform: Platform,
        installed: &dyn Fn(&str) -> bool,
        vite_plus_forbidden: bool,
    ) -> Vec<&Recipe> {
        let mut here: Vec<&Recipe> = self
            .recipes_for(platform)
            .filter(|recipe| !(vite_plus_forbidden && matches!(recipe.method, Method::VitePlus(_))))
            .collect();
        let installs =
            |recipe: &&Recipe| recipe.withdrawn.is_none() && recipe.method.kind().is_some();
        if let Some(first) = here.first()
            && first.takes_over
            && installs(first)
            && first.requires.iter().all(|id| installed(id))
        {
            return vec![*first];
        }
        if here.iter().any(installs) {
            here.retain(installs);
        }
        here
    }

    /// Where `recipe` stands in `recipes`, which is how a request names it.
    pub fn index_of(&self, recipe: &Recipe) -> Option<usize> {
        self.recipes
            .iter()
            .position(|candidate| std::ptr::eq(candidate, recipe))
    }
}

/// An install method of a tool on the platforms it names.
#[derive(Debug, Clone, Serialize)]
pub struct Recipe {
    pub platforms: Vec<Platform>,
    /// Why this method was chosen.
    pub reason: Text,
    /// The official documentation of this method.
    pub docs: String,
    /// Tools that must be installed first, by id.
    pub requires: Vec<String>,
    /// Why the catalog took this method back. Toolup installs nothing by a withdrawn recipe.
    pub withdrawn: Option<Text>,
    /// When the tools of `requires` are installed, this is the only method offered.
    pub takes_over: bool,
    pub method: Method,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "source", rename_all = "lowercase")]
pub enum Method {
    Script(Script),
    Direct(Direct),
    Homebrew(HomebrewPackage),
    Winget(Package),
    Scoop(ScoopPackage),
    Npm(Package),
    Cargo(CargoPackage),
    Uv(Package),
    /// Vite+ installs it, through `vp env`.
    #[serde(rename = "vite-plus")]
    VitePlus(VitePlus),
    /// No install method on these platforms without administrator rights. The tool's page links
    /// to the official documentation.
    Unsupported,
    /// The tool does not run on these platforms. The app leaves it out of the tools to install.
    Unavailable,
    /// The recipe uses a source or a field this version of the app does not know.
    NeedsNewerApp {
        detail: String,
    },
}

impl Method {
    /// The source an installation made by this recipe belongs to.
    pub fn kind(&self) -> Option<SourceKind> {
        Some(match self {
            Method::Script(_) => SourceKind::Script,
            Method::Direct(_) => SourceKind::Direct,
            Method::Homebrew(_) => SourceKind::Homebrew,
            Method::Winget(_) => SourceKind::Winget,
            Method::Scoop(_) => SourceKind::Scoop,
            Method::Npm(_) => SourceKind::Npm,
            Method::Cargo(_) => SourceKind::Cargo,
            Method::Uv(_) => SourceKind::Uv,
            Method::VitePlus(_) => SourceKind::VitePlus,
            Method::Unsupported | Method::Unavailable | Method::NeedsNewerApp { .. } => {
                return None;
            }
        })
    }

    /// The name the recipe's package manager knows the installed package by. Homebrew drops the
    /// tap from it.
    pub fn package(&self) -> Option<&str> {
        match self {
            Method::Homebrew(package) => package.package.rsplit('/').next(),
            Method::Winget(package) | Method::Npm(package) | Method::Uv(package) => {
                Some(&package.package)
            }
            Method::Scoop(package) => Some(&package.package),
            Method::Cargo(package) => Some(&package.package),
            _ => None,
        }
    }

    /// Whether the recipe installs a Homebrew cask.
    pub fn is_cask(&self) -> bool {
        matches!(self, Method::Homebrew(package) if package.cask)
    }
}

/// An official install script. Each command is an argument list, run without a shell unless the
/// list starts one.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Script {
    /// `None`: you install the tool by hand, and Toolup only updates it. Homebrew's installer
    /// asks for an administrator password, which a task cannot type.
    pub install: Option<Vec<Vec<String>>>,
    pub update: Vec<Vec<String>>,
    /// Commands that uninstall. They run before `remove`.
    #[serde(default)]
    pub uninstall: Vec<Vec<String>>,
    /// Files and directories that uninstalling deletes.
    #[serde(default)]
    pub remove: Vec<String>,
    /// The paths the `uninstall` commands delete. Toolup shows them before it uninstalls, and
    /// does not delete them itself.
    #[serde(default)]
    pub uninstall_deletes: Vec<String>,
    /// The directories the script puts executables in. An executable of this tool found there
    /// counts as installed by the script.
    pub bin_dirs: Vec<String>,
}

/// An official binary from a GitHub release. `{version}`, `{arch}` and `{asset}` are placeholders.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Direct {
    /// `owner/name` of the tool's official repository.
    pub repo: String,
    /// The release tag of a version, for example `v{version}`.
    pub tag: String,
    /// The release file for this platform.
    pub asset: String,
    /// What `{arch}` stands for on `x64` and on `arm64`.
    pub arch: BTreeMap<String, String>,
    /// Executable name to its path inside the archive. Empty when the asset is the executable.
    #[serde(default)]
    pub bins: BTreeMap<String, String>,
    /// The release file that lists SHA-256 checksums. Without one, the digest GitHub reports for
    /// the asset is used.
    #[serde(default)]
    pub checksum: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Package {
    pub package: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HomebrewPackage {
    /// The name in Homebrew's own taps, or `owner/tap/name`. Homebrew trusts a package of
    /// another tap when an install names it in full.
    pub package: String,
    /// The package is a cask: an app that links a command into Homebrew's `bin`.
    #[serde(default)]
    pub cask: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoopPackage {
    pub package: String,
    /// The bucket to add first. Without one, the package is in Scoop's main bucket.
    #[serde(default)]
    pub bucket: Option<String>,
}

/// What Vite+ installs: Node.js, or one of the package managers it keeps.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VitePlus {
    pub component: Component,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Component {
    Node,
    Npm,
    Pnpm,
    Yarn,
    Bun,
}

impl Component {
    pub const ALL: [Component; 5] = [
        Component::Node,
        Component::Npm,
        Component::Pnpm,
        Component::Yarn,
        Component::Bun,
    ];

    /// The name `vp env on` and `vp env off` take, and `vp env list` lists a package manager by.
    pub fn as_str(self) -> &'static str {
        match self {
            Component::Node => "node",
            Component::Npm => "npm",
            Component::Pnpm => "pnpm",
            Component::Yarn => "yarn",
            Component::Bun => "bun",
        }
    }

    /// What `vp env install` takes to install the version Vite+ follows by default: the newest
    /// LTS of Node.js, the newest release of a package manager.
    pub fn install_arg(self) -> &'static str {
        match self {
            Component::Node => "lts",
            other => other.as_str(),
        }
    }

    /// The default an install sets, when Vite+'s own would not run what it downloaded: without
    /// a default, Vite+'s `npm` runs the npm that comes with its Node.js.
    pub fn default_arg(self) -> Option<&'static str> {
        match self {
            Component::Npm => Some("npm@latest"),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CargoPackage {
    pub package: String,
    /// Passes `--locked` to `cargo install`.
    #[serde(default)]
    pub locked: bool,
}

/// Something wrong in a catalog file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The file name, for example `ripgrep.toml`.
    pub file: String,
    pub message: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.file, self.message)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Catalog {
    tools: Vec<Tool>,
}

impl Catalog {
    /// The catalog built into the app.
    pub fn builtin() -> &'static Catalog {
        static BUILTIN: OnceLock<Catalog> = OnceLock::new();
        BUILTIN.get_or_init(|| Catalog::parse(FILES.iter().copied()).0)
    }

    /// Reads every `.toml` file of `dir`.
    pub fn load_dir(dir: &Path) -> std::io::Result<(Catalog, Vec<Problem>)> {
        let mut files = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            let path = entry?.path();
            if path
                .extension()
                .is_some_and(|extension| extension == "toml")
            {
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                files.push((name, std::fs::read_to_string(&path)?));
            }
        }
        files.sort();
        Ok(Catalog::parse(
            files
                .iter()
                .map(|(name, text)| (name.as_str(), text.as_str())),
        ))
    }

    /// Parses catalog files, given as (file name, contents). A file with problems still yields
    /// what could be read: the app keeps working with a catalog newer than itself.
    pub fn parse<'a>(
        files: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> (Catalog, Vec<Problem>) {
        let mut tools = Vec::new();
        let mut problems = Vec::new();
        for (file, text) in files {
            let mut messages = Vec::new();
            if let Some(tool) = parse_tool(file, text, &mut messages) {
                tools.push(tool);
            }
            problems.extend(messages.into_iter().map(|message| Problem {
                file: file.to_string(),
                message,
            }));
        }
        tools.sort_by(|a: &Tool, b: &Tool| a.id.cmp(&b.id));

        let ids: BTreeSet<&str> = tools.iter().map(|tool| tool.id.as_str()).collect();
        for tool in &tools {
            for recipe in &tool.recipes {
                for required in &recipe.requires {
                    if !ids.contains(required.as_str()) {
                        problems.push(Problem {
                            file: format!("{}.toml", tool.id),
                            message: format!("requires `{required}`, which is not in the catalog"),
                        });
                    }
                }
            }
        }
        (Catalog { tools }, problems)
    }

    pub fn tools(&self) -> &[Tool] {
        &self.tools
    }

    pub fn tool(&self, id: &str) -> Option<&Tool> {
        self.tools.iter().find(|tool| tool.id == id)
    }
}

#[derive(Deserialize)]
struct RawTool {
    id: String,
    name: String,
    description: Text,
    homepage: String,
    category: Category,
    bins: Vec<String>,
    #[serde(default)]
    version: Option<RawVersion>,
    #[serde(default)]
    terminal: bool,
    #[serde(default)]
    latest: Option<toml::Table>,
    #[serde(default)]
    recipe: Vec<toml::Table>,
}

#[derive(Deserialize)]
struct RawVersion {
    args: Vec<String>,
}

const TOOL_KEYS: &[&str] = &[
    "format",
    "id",
    "name",
    "description",
    "homepage",
    "category",
    "bins",
    "version",
    "terminal",
    "latest",
    "recipe",
];
const RECIPE_KEYS: &[&str] = &[
    "platforms",
    "source",
    "reason",
    "docs",
    "requires",
    "withdrawn",
    "takes_over",
];
const PLACEHOLDERS: &[&str] = &["version", "arch", "asset"];

fn parse_tool(file: &str, text: &str, problems: &mut Vec<String>) -> Option<Tool> {
    let table: toml::Table = match toml::from_str(text) {
        Ok(table) => table,
        Err(error) => {
            problems.push(format!("not valid TOML: {}", error.message()));
            return None;
        }
    };
    let format = match table.get("format").and_then(toml::Value::as_integer) {
        Some(format) if (1..=i64::from(FORMAT)).contains(&format) => format as u32,
        Some(format) if format > i64::from(FORMAT) => {
            problems.push(format!(
                "format {format} needs a newer app (this one reads formats 1 to {FORMAT})"
            ));
            return None;
        }
        _ => {
            problems.push(format!("`format` must be a number from 1 to {FORMAT}"));
            return None;
        }
    };
    for key in table.keys() {
        if !TOOL_KEYS.contains(&key.as_str()) {
            problems.push(format!("unknown field `{key}`"));
        }
    }
    let raw: RawTool = match toml::Value::Table(table).try_into() {
        Ok(raw) => raw,
        Err(error) => {
            problems.push(error.message().to_string());
            return None;
        }
    };

    let mut recipes = Vec::new();
    for (index, table) in raw.recipe.into_iter().enumerate() {
        match parse_recipe(table, problems) {
            Ok(recipe) => recipes.push(recipe),
            Err(message) => problems.push(format!("recipe {}: {message}", index + 1)),
        }
    }
    let latest = raw.latest.and_then(|table| match parse_latest(table) {
        Ok(latest) => Some(latest),
        Err(message) => {
            problems.push(format!("latest: {message}"));
            None
        }
    });
    let tool = Tool {
        id: raw.id,
        name: raw.name,
        description: raw.description,
        homepage: raw.homepage,
        category: raw.category,
        bins: raw.bins,
        version_args: raw
            .version
            .map_or_else(|| vec!["--version".to_string()], |version| version.args),
        terminal: raw.terminal,
        latest,
        recipes,
    };
    check_tool(file, format, &tool, problems);
    Some(tool)
}

/// Reads `[latest]`: one of `github` (with `tag`), `npm` and `url` (with an optional `after`).
fn parse_latest(table: toml::Table) -> Result<Latest, String> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Raw {
        github: Option<String>,
        tag: Option<String>,
        npm: Option<String>,
        url: Option<String>,
        after: Option<String>,
    }
    let raw: Raw = table
        .try_into()
        .map_err(|error: toml::de::Error| error.message().to_string())?;
    match raw {
        Raw {
            github: Some(repo),
            tag: Some(tag),
            npm: None,
            url: None,
            after: None,
        } => Ok(Latest::Github { repo, tag }),
        Raw {
            npm: Some(package),
            github: None,
            tag: None,
            url: None,
            after: None,
        } => Ok(Latest::Npm { package }),
        Raw {
            url: Some(url),
            after,
            github: None,
            tag: None,
            npm: None,
        } => Ok(Latest::Url { url, after }),
        _ => {
            Err("give `github` with `tag`, or `npm`, or `url` with an optional `after`".to_string())
        }
    }
}

fn parse_recipe(mut table: toml::Table, problems: &mut Vec<String>) -> Result<Recipe, String> {
    #[derive(Deserialize)]
    struct Common {
        platforms: Vec<Platform>,
        source: String,
        reason: Text,
        docs: String,
        #[serde(default)]
        requires: Vec<String>,
        withdrawn: Option<Text>,
        #[serde(default)]
        takes_over: bool,
    }
    let mut common = toml::Table::new();
    for key in RECIPE_KEYS {
        if let Some(value) = table.remove(*key) {
            common.insert(key.to_string(), value);
        }
    }
    let common: Common = toml::Value::Table(common)
        .try_into()
        .map_err(|error| error.message().to_string())?;

    // What is left belongs to the source.
    let fields: &[&str] = match common.source.as_str() {
        "script" => &[
            "install",
            "update",
            "uninstall",
            "uninstall_deletes",
            "remove",
            "bin_dirs",
        ],
        "direct" => &["repo", "tag", "asset", "arch", "bins", "checksum"],
        "homebrew" => &["package", "cask"],
        "winget" | "npm" | "uv" => &["package"],
        "scoop" => &["package", "bucket"],
        "cargo" => &["package", "locked"],
        "vite-plus" => &["component"],
        "unsupported" | "unavailable" => &[],
        other => {
            problems.push(format!(
                "unknown source `{other}`: the recipe needs a newer app"
            ));
            return Ok(Recipe {
                platforms: common.platforms,
                reason: common.reason,
                docs: common.docs,
                requires: common.requires,
                withdrawn: common.withdrawn,
                takes_over: common.takes_over,
                method: Method::NeedsNewerApp {
                    detail: format!("source `{other}`"),
                },
            });
        }
    };
    let unknown: Vec<&str> = table
        .keys()
        .map(String::as_str)
        .filter(|key| !fields.contains(key))
        .collect();
    let component = table.get("component").and_then(toml::Value::as_str);
    let known = |name: &str| Component::ALL.iter().any(|known| known.as_str() == name);
    let method = if let Some(key) = unknown.first() {
        problems.push(format!(
            "unknown field `{key}` in a `{}` recipe: the recipe needs a newer app",
            common.source
        ));
        Method::NeedsNewerApp {
            detail: format!("field `{key}`"),
        }
    } else if let Some(other) =
        component.filter(|name| common.source == "vite-plus" && !known(name))
    {
        problems.push(format!(
            "unknown component `{other}`: the recipe needs a newer app"
        ));
        Method::NeedsNewerApp {
            detail: format!("component `{other}`"),
        }
    } else {
        let rest = toml::Value::Table(table);
        let message = |error: toml::de::Error| error.message().to_string();
        match common.source.as_str() {
            "script" => Method::Script(rest.try_into().map_err(message)?),
            "direct" => Method::Direct(rest.try_into().map_err(message)?),
            "homebrew" => Method::Homebrew(rest.try_into().map_err(message)?),
            "winget" => Method::Winget(rest.try_into().map_err(message)?),
            "npm" => Method::Npm(rest.try_into().map_err(message)?),
            "uv" => Method::Uv(rest.try_into().map_err(message)?),
            "scoop" => Method::Scoop(rest.try_into().map_err(message)?),
            "cargo" => Method::Cargo(rest.try_into().map_err(message)?),
            "vite-plus" => Method::VitePlus(rest.try_into().map_err(message)?),
            "unavailable" => Method::Unavailable,
            _ => Method::Unsupported,
        }
    };
    Ok(Recipe {
        platforms: common.platforms,
        reason: common.reason,
        docs: common.docs,
        requires: common.requires,
        withdrawn: common.withdrawn,
        takes_over: common.takes_over,
        method,
    })
}

/// The rules a tool's data must meet beyond its shape. `format` is the one its file declares.
fn check_tool(file: &str, format: u32, tool: &Tool, problems: &mut Vec<String>) {
    let is_id = |text: &str| {
        !text.is_empty()
            && text
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    };
    if !is_id(&tool.id) {
        problems.push("`id` may hold lowercase letters, digits and `-`".to_string());
    }
    if file.strip_suffix(".toml") != Some(tool.id.as_str()) {
        problems.push(format!(
            "the file of tool `{}` must be named `{}.toml`",
            tool.id, tool.id
        ));
    }
    if tool.name.trim().is_empty() {
        problems.push("`name` is empty".to_string());
    }
    check_text("description", &tool.description, problems);
    check_url("homepage", &tool.homepage, problems);
    if tool.bins.is_empty() {
        problems.push("`bins` is empty".to_string());
    }
    for bin in &tool.bins {
        if bin.is_empty() || bin.contains(['/', '\\', ' ']) || bin.ends_with(".exe") {
            problems.push(format!(
                "`{bin}` in `bins` must be a bare executable name, without `.exe`"
            ));
        }
    }

    match &tool.latest {
        Some(Latest::Github { repo, tag }) => {
            if !is_repo(repo) {
                problems.push(format!(
                    "latest: `github` must be `owner/name`, not `{repo}`"
                ));
            }
            if placeholders(tag) != ["version"] {
                problems.push(
                    "latest: `tag` must hold `{version}` and no other placeholder".to_string(),
                );
            }
        }
        Some(Latest::Npm { package }) if package.trim().is_empty() => {
            problems.push("latest: `npm` is empty".to_string());
        }
        Some(Latest::Url { url, after }) => {
            let mut found = Vec::new();
            check_url("url", url, &mut found);
            problems.extend(
                found
                    .into_iter()
                    .map(|problem| format!("latest: {problem}")),
            );
            if after.as_deref() == Some("") {
                problems.push("latest: `after` is empty".to_string());
            }
        }
        Some(Latest::Npm { .. }) => {}
        None => {
            if tool
                .recipes
                .iter()
                .any(|recipe| matches!(recipe.method, Method::Script(_)))
            {
                problems.push(
                    "a tool with a `script` recipe needs `[latest]`: the update check reads the latest version there"
                        .to_string(),
                );
            }
        }
    }

    for platform in Platform::ALL {
        match tool.recipes_for(platform).count() {
            0 => problems.push(format!(
                "no recipe for {}: add one, or one with source `unsupported`",
                platform.as_str()
            )),
            1 => {}
            // Toolup 0.4.0 reads one recipe per platform and keeps its own file of a format it
            // does not know.
            count if format < 2 => problems.push(format!(
                "{count} recipes for {}: several recipes for a platform need `format = 2`",
                platform.as_str()
            )),
            _ => {}
        }
        // Only the first method can take over: it is the one offered alone.
        if tool
            .recipes_for(platform)
            .skip(1)
            .any(|recipe| recipe.takes_over)
        {
            problems.push(format!(
                "a `takes_over` recipe comes first among the recipes for {}",
                platform.as_str()
            ));
        }
    }
    for (index, recipe) in tool.recipes.iter().enumerate() {
        let mut found = Vec::new();
        check_recipe(tool, recipe, &mut found);
        problems.extend(
            found
                .into_iter()
                .map(|message| format!("recipe {}: {message}", index + 1)),
        );
    }
}

fn check_recipe(tool: &Tool, recipe: &Recipe, problems: &mut Vec<String>) {
    if recipe.platforms.is_empty() {
        problems.push("`platforms` is empty".to_string());
    }
    check_text("reason", &recipe.reason, problems);
    if let Some(withdrawn) = &recipe.withdrawn {
        check_text("withdrawn", withdrawn, problems);
    }
    check_url("docs", &recipe.docs, problems);
    if recipe.requires.contains(&tool.id) {
        problems.push("the tool requires itself".to_string());
    }
    if recipe.takes_over && recipe.requires.is_empty() {
        problems.push(
            "`takes_over` needs `requires`: the tools whose installation decides it".to_string(),
        );
    }
    if matches!(recipe.method, Method::VitePlus(_))
        && !recipe.requires.iter().any(|id| id == "vite-plus")
    {
        problems.push("a `vite-plus` recipe requires `vite-plus`".to_string());
    }
    match &recipe.method {
        Method::Script(script) => {
            // Toolup 0.1.0 reads a recipe without `install` as broken and skips it, but runs an
            // empty `install`: leave the field out instead.
            let install = script.install.as_deref();
            for (name, commands) in [("install", install), ("update", Some(&script.update[..]))] {
                if commands.is_some_and(<[_]>::is_empty) {
                    problems.push(format!("`{name}` is empty"));
                }
            }
            // A tool you install by hand is yours to uninstall.
            if install.is_some() && script.uninstall.is_empty() && script.remove.is_empty() {
                problems.push("nothing uninstalls the tool: give `uninstall` commands, `remove` paths, or both".to_string());
            }
            for commands in [
                install.unwrap_or_default(),
                &script.update,
                &script.uninstall,
            ] {
                if commands
                    .iter()
                    .any(|command| command.is_empty() || command[0].is_empty())
                {
                    problems.push("a command has no program".to_string());
                }
            }
            if script.bin_dirs.is_empty() {
                problems.push("`bin_dirs` is empty".to_string());
            }
            if script.uninstall.is_empty() && !script.uninstall_deletes.is_empty() {
                problems.push(
                    "`uninstall_deletes` says what the `uninstall` commands delete, and there are none"
                        .to_string(),
                );
            }
            for path in &script.remove {
                if !is_removable(path) {
                    problems.push(format!(
                        "`remove` takes a path two or more levels inside the home directory (`~/a/b`) or inside a per-user data directory (`%LOCALAPPDATA%\\a`), not `{path}`"
                    ));
                }
            }
        }
        Method::Direct(direct) => {
            if !is_repo(&direct.repo) {
                problems.push(format!(
                    "`repo` must be `owner/name`, not `{}`",
                    direct.repo
                ));
            }
            for arch in ["x64", "arm64"] {
                if !direct.arch.contains_key(arch) {
                    problems.push(format!("`arch` has no `{arch}`"));
                }
            }
            if !direct.tag.contains("{version}") {
                problems.push("`tag` has no `{version}`".to_string());
            }
            let mut templates = vec![
                ("tag", direct.tag.as_str()),
                ("asset", direct.asset.as_str()),
            ];
            templates.extend(
                direct
                    .checksum
                    .as_deref()
                    .map(|checksum| ("checksum", checksum)),
            );
            templates.extend(direct.bins.values().map(|path| ("bins", path.as_str())));
            for (field, template) in templates {
                if template.is_empty() {
                    problems.push(format!("`{field}` is empty"));
                }
                for name in placeholders(template) {
                    if !PLACEHOLDERS.contains(&name) || (name == "asset" && field != "checksum") {
                        problems.push(format!(
                            "`{{{name}}}` in `{field}` is not a placeholder that field takes"
                        ));
                    }
                }
            }
            for bin in direct.bins.keys() {
                if !tool.bins.contains(bin) {
                    problems.push(format!(
                        "`bins` names `{bin}`, which is not one of the tool's executables"
                    ));
                }
            }
            if direct.asset.contains(['/', '\\']) {
                problems.push("`asset` is the name of a release file, not a path".to_string());
            }
            // A release file is an archive with the executables inside, or one executable.
            match (
                crate::direct::is_archive(&direct.asset),
                direct.bins.is_empty(),
            ) {
                (true, true) => problems.push(
                    "`bins` is missing: `asset` is an archive, and the recipe says where the \
                     executables are inside it"
                        .to_string(),
                ),
                (false, false) => problems.push(
                    "`bins` is for an archive, and `asset` is the executable itself".to_string(),
                ),
                _ => {}
            }
            for path in direct.bins.values() {
                let inside = |part: path::Component| matches!(part, path::Component::Normal(_));
                if !Path::new(path).components().all(inside) {
                    problems.push(format!(
                        "`bins`: `{path}` must be a path inside the archive, with no `..`"
                    ));
                }
            }
        }
        Method::VitePlus(_)
        | Method::Unsupported
        | Method::Unavailable
        | Method::NeedsNewerApp { .. } => {}
        Method::Homebrew(HomebrewPackage { package, .. }) => {
            let parts: Vec<&str> = package.split('/').map(str::trim).collect();
            if !matches!(parts.len(), 1 | 3) || parts.contains(&"") {
                problems.push(format!(
                    "`package`: `{package}` is no name of a package or `owner/tap/name`"
                ));
            }
        }
        method => {
            if method
                .package()
                .is_none_or(|package| package.trim().is_empty())
            {
                problems.push("`package` is empty".to_string());
            }
        }
    }
}

/// Whether `repo` is `owner/name`.
fn is_repo(repo: &str) -> bool {
    let mut parts = repo.split('/');
    let named = |part: Option<&str>| part.is_some_and(|part| !part.is_empty());
    named(parts.next()) && named(parts.next()) && parts.next().is_none()
}

/// The directories a recipe's `remove` paths may start in, and how many levels below each a
/// path has to be. Tools share the directories right under the home directory (`~/.local`,
/// `~/.config`, `~/Library`), so a path there has to go one level further.
pub(crate) const REMOVABLE_ROOTS: &[(&str, usize)] = &[
    ("~", 2),
    ("%USERPROFILE%", 2),
    ("%LOCALAPPDATA%", 1),
    ("%APPDATA%", 1),
];

/// Whether uninstalling may delete `path`, as the catalog writes it: deep enough inside one of
/// the user's own directories, with no `..`.
fn is_removable(path: &str) -> bool {
    let mut parts = path.split(['/', '\\']);
    let root = parts.next().unwrap_or_default();
    let inside: Vec<&str> = parts.collect();
    let deep_enough = REMOVABLE_ROOTS
        .iter()
        .any(|(name, levels)| *name == root && inside.len() >= *levels);
    deep_enough
        && inside
            .iter()
            .all(|part| !part.is_empty() && *part != "." && *part != "..")
}

fn check_text(field: &str, text: &Text, problems: &mut Vec<String>) {
    if text.en.trim().is_empty() || text.zh.trim().is_empty() {
        problems.push(format!("`{field}` needs both `en` and `zh`"));
    }
}

fn check_url(field: &str, url: &str, problems: &mut Vec<String>) {
    if !url.starts_with("https://") {
        problems.push(format!("`{field}` must be an https:// address"));
    }
}

/// The names between braces in `template`.
fn placeholders(template: &str) -> Vec<&str> {
    let mut names = Vec::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        let Some(end) = rest[start..].find('}') else {
            break;
        };
        names.push(&rest[start + 1..start + end]);
        rest = &rest[start + end + 1..];
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    const RIPGREP: &str = r#"
format = 1
id = "ripgrep"
name = "ripgrep"
homepage = "https://github.com/BurntSushi/ripgrep"
category = "modern-unix"
bins = ["rg"]

[description]
en = "Search tool"
zh = "搜索工具"

[[recipe]]
platforms = ["macos", "windows"]
source = "unsupported"
docs = "https://example.com/docs"
reason = { en = "none", zh = "没有" }

[[recipe]]
platforms = ["linux"]
source = "direct"
repo = "BurntSushi/ripgrep"
tag = "{version}"
asset = "ripgrep-{version}-{arch}-unknown-linux-musl.tar.gz"
checksum = "{asset}.sha256"
arch = { x64 = "x86_64", arm64 = "aarch64" }
bins = { rg = "ripgrep-{version}-{arch}-unknown-linux-musl/rg" }
docs = "https://example.com/docs"
reason = { en = "static", zh = "静态" }
"#;

    fn parse_one(file: &str, text: &str) -> (Catalog, Vec<String>) {
        let (catalog, problems) = Catalog::parse([(file, text)]);
        (
            catalog,
            problems
                .into_iter()
                .map(|problem| problem.message)
                .collect(),
        )
    }

    #[test]
    fn reads_a_tool() {
        let (catalog, problems) = parse_one("ripgrep.toml", RIPGREP);
        assert_eq!(problems, Vec::<String>::new());
        let tool = catalog.tool("ripgrep").unwrap();
        assert_eq!(tool.version_args, ["--version"]);
        assert_eq!(
            tool.recipe(Platform::Linux).unwrap().method.kind(),
            Some(SourceKind::Direct)
        );
        assert_eq!(tool.recipe(Platform::Macos).unwrap().method.kind(), None);
    }

    #[test]
    fn several_recipes_for_a_platform_need_format_2() {
        let text = RIPGREP.replace(
            r#"platforms = ["macos", "windows"]"#,
            r#"platforms = ["macos", "linux"]"#,
        );
        let (_, problems) = parse_one("ripgrep.toml", &text);
        assert_eq!(
            problems,
            [
                "2 recipes for linux: several recipes for a platform need `format = 2`",
                "no recipe for windows: add one, or one with source `unsupported`"
            ]
        );
        let (_, problems) = parse_one("ripgrep.toml", &text.replace("format = 1", "format = 2"));
        assert_eq!(
            problems,
            ["no recipe for windows: add one, or one with source `unsupported`"]
        );
    }

    const NODE: &str = r#"
format = 2
id = "node"
name = "Node.js"
homepage = "https://nodejs.org/"
category = "runtimes"
bins = ["node", "npm", "npx"]

[description]
en = "JavaScript runtime"
zh = "JavaScript 运行时"

[[recipe]]
platforms = ["macos", "linux", "windows"]
source = "vite-plus"
component = "node"
requires = ["vite-plus"]
takes_over = true
docs = "https://viteplus.dev/guide/env"
reason = { en = "Vite+", zh = "Vite+" }

[[recipe]]
platforms = ["macos", "linux"]
source = "homebrew"
package = "node"
requires = ["homebrew"]
docs = "https://nodejs.org/en/download"
reason = { en = "Homebrew", zh = "Homebrew" }
"#;

    #[test]
    fn a_cask_may_come_from_a_tap() {
        let recipe = |package: &str| {
            let text = NODE.replace(
                "package = \"node\"",
                &format!("package = \"{package}\"\ncask = true"),
            );
            let (catalog, mut problems) = parse_one("node.toml", &text);
            problems.retain(|problem| !problem.starts_with("requires"));
            let tool = catalog.tool("node");
            let method = tool.and_then(|tool| {
                let recipe = tool.recipe_from(Platform::Macos, SourceKind::Homebrew)?;
                Some((
                    recipe.method.package()?.to_string(),
                    recipe.method.is_cask(),
                ))
            });
            (method, problems)
        };
        // Homebrew knows what it installed by the last part of the name.
        for package in ["codiff", "nkzw-tech/tap/codiff"] {
            assert_eq!(
                recipe(package),
                (Some(("codiff".to_string(), true)), Vec::new())
            );
        }
        for package in ["tap/codiff", "nkzw-tech//codiff", "nkzw-tech/tap/"] {
            let (_, problems) = recipe(package);
            assert_eq!(
                problems,
                [format!(
                    "recipe 2: `package`: `{package}` is no name of a package or `owner/tap/name`"
                )]
            );
        }
    }

    #[test]
    fn reads_the_methods_through_vite_plus_and_another() {
        let (catalog, problems) = parse_one("node.toml", NODE);
        // `vite-plus` and `homebrew` are not in this one-file catalog.
        assert_eq!(
            problems,
            [
                "requires `vite-plus`, which is not in the catalog",
                "requires `homebrew`, which is not in the catalog"
            ]
        );
        let tool = catalog.tool("node").unwrap();
        let first = tool.recipe(Platform::Macos).unwrap();
        assert!(first.takes_over);
        assert!(matches!(
            first.method,
            Method::VitePlus(VitePlus {
                component: Component::Node
            })
        ));
        assert_eq!(first.method.kind(), Some(SourceKind::VitePlus));
        assert_eq!(tool.recipes_for(Platform::Macos).count(), 2);
        assert_eq!(tool.recipes_for(Platform::Windows).count(), 1);
        assert_eq!(
            tool.recipe_from(Platform::Linux, SourceKind::Homebrew)
                .and_then(|recipe| tool.index_of(recipe)),
            Some(1)
        );
    }

    #[test]
    fn a_component_from_a_newer_catalog_needs_a_newer_app() {
        let text = NODE.replacen(r#"component = "node""#, r#"component = "deno""#, 1);
        let (catalog, problems) = parse_one("node.toml", &text);
        assert!(
            problems
                .contains(&"unknown component `deno`: the recipe needs a newer app".to_string())
        );
        let tool = catalog.tool("node").unwrap();
        assert!(matches!(
            tool.recipe(Platform::Macos).unwrap().method,
            Method::NeedsNewerApp { .. }
        ));
        // The method beside it still installs.
        assert_eq!(
            tool.recipe_from(Platform::Macos, SourceKind::Homebrew)
                .and_then(|recipe| tool.index_of(recipe)),
            Some(1)
        );
    }

    #[test]
    fn a_method_takes_over_once_the_tools_it_requires_are_installed() {
        let (catalog, _) = parse_one("node.toml", NODE);
        let tool = catalog.tool("node").unwrap();
        let sources = |platform, installed: &[&str], forbidden| -> Vec<Option<SourceKind>> {
            let installed = |id: &str| installed.contains(&id);
            let offered = tool.offered(platform, &installed, forbidden);
            offered.iter().map(|recipe| recipe.method.kind()).collect()
        };
        let (vite_plus, homebrew) = (Some(SourceKind::VitePlus), Some(SourceKind::Homebrew));
        assert_eq!(sources(Platform::Macos, &[], false), [vite_plus, homebrew]);
        assert_eq!(
            sources(Platform::Macos, &["homebrew"], false),
            [vite_plus, homebrew]
        );
        assert_eq!(sources(Platform::Macos, &["vite-plus"], false), [vite_plus]);
        assert_eq!(sources(Platform::Windows, &[], false), [vite_plus]);
        // `vp env` installs nothing under `VP_ENV_FORBIDDEN=1`.
        assert_eq!(sources(Platform::Macos, &["vite-plus"], true), [homebrew]);
        assert_eq!(sources(Platform::Windows, &["vite-plus"], true), []);

        // A method the catalog took back neither takes over nor stands beside another.
        let text = NODE.replacen(
            "takes_over = true",
            "takes_over = true\nwithdrawn = { en = \"moved\", zh = \"搬走了\" }",
            1,
        );
        let (catalog, _) = parse_one("node.toml", &text);
        let tool = catalog.tool("node").unwrap();
        let installed = |id: &str| id == "vite-plus";
        let offered = tool.offered(Platform::Macos, &installed, false);
        assert_eq!(offered.len(), 1);
        assert_eq!(offered[0].method.kind(), homebrew);
        // Left alone, it stays, so the page can say why.
        let offered = tool.offered(Platform::Windows, &installed, false);
        assert_eq!(offered.len(), 1);
        assert!(offered[0].withdrawn.is_some());
    }

    #[test]
    fn a_method_that_takes_over_comes_first_and_says_what_it_requires() {
        let swapped = NODE.replacen("takes_over = true\n", "", 1).replace(
            "requires = [\"homebrew\"]",
            "requires = [\"homebrew\"]\ntakes_over = true",
        );
        let (_, problems) = parse_one("node.toml", &swapped);
        assert!(problems.contains(
            &"a `takes_over` recipe comes first among the recipes for macos".to_string()
        ));
        assert!(problems.contains(
            &"a `takes_over` recipe comes first among the recipes for linux".to_string()
        ));

        let alone = NODE.replace("requires = [\"vite-plus\"]\n", "");
        let (_, problems) = parse_one("node.toml", &alone);
        assert!(
            problems.contains(
                &"recipe 1: `takes_over` needs `requires`: the tools whose installation decides it"
                    .to_string()
            )
        );
        assert!(
            problems.contains(&"recipe 1: a `vite-plus` recipe requires `vite-plus`".to_string())
        );
    }

    #[test]
    fn a_tool_that_does_not_run_on_a_platform_is_unavailable_there() {
        let text = RIPGREP.replace(r#"source = "unsupported""#, r#"source = "unavailable""#);
        let (catalog, problems) = parse_one("ripgrep.toml", &text);
        assert_eq!(problems, Vec::<String>::new());
        let tool = catalog.tool("ripgrep").unwrap();
        assert!(matches!(
            tool.recipe(Platform::Windows).unwrap().method,
            Method::Unavailable
        ));
        assert_eq!(tool.recipe(Platform::Windows).unwrap().method.kind(), None);

        // Homebrew runs on macOS and Linux, and inside WSL, never on Windows itself.
        let homebrew = Catalog::builtin().tool("homebrew").unwrap();
        assert!(matches!(
            homebrew.recipe(Platform::Windows).unwrap().method,
            Method::Unavailable
        ));
        let json = serde_json::to_value(homebrew.recipe(Platform::Windows).unwrap()).unwrap();
        assert_eq!(
            json["method"],
            serde_json::json!({ "source": "unavailable" })
        );
    }

    #[test]
    fn a_recipe_from_a_newer_catalog_is_kept_as_unusable() {
        let text = RIPGREP.replace(r#"source = "direct""#, r#"source = "teleport""#);
        let (catalog, problems) = parse_one("ripgrep.toml", &text);
        assert_eq!(
            problems,
            ["unknown source `teleport`: the recipe needs a newer app"]
        );
        let recipe = catalog
            .tool("ripgrep")
            .unwrap()
            .recipe(Platform::Linux)
            .unwrap();
        assert!(matches!(recipe.method, Method::NeedsNewerApp { .. }));

        let text = RIPGREP.replace(
            r#"checksum = "{asset}.sha256""#,
            r#"signature = "{asset}.sig""#,
        );
        let (catalog, problems) = parse_one("ripgrep.toml", &text);
        assert_eq!(
            problems,
            ["unknown field `signature` in a `direct` recipe: the recipe needs a newer app"]
        );
        let recipe = catalog
            .tool("ripgrep")
            .unwrap()
            .recipe(Platform::Linux)
            .unwrap();
        assert!(matches!(recipe.method, Method::NeedsNewerApp { .. }));
    }

    #[test]
    fn a_recipe_says_why_the_catalog_took_it_back() {
        let (catalog, problems) = parse_one("ripgrep.toml", RIPGREP);
        assert_eq!(problems, Vec::<String>::new());
        let recipe = catalog.tool("ripgrep").unwrap().recipe(Platform::Linux);
        assert_eq!(recipe.unwrap().withdrawn, None);

        let source = "source = \"direct\"\n";
        let why =
            "withdrawn = { en = \"The release files moved.\", zh = \"发布文件换了地址。\" }\n";
        let text = RIPGREP.replace(source, &format!("{source}{why}"));
        let (catalog, problems) = parse_one("ripgrep.toml", &text);
        assert_eq!(problems, Vec::<String>::new());
        let tool = catalog.tool("ripgrep").unwrap();
        let recipe = tool.recipe(Platform::Linux).unwrap();
        assert_eq!(
            recipe.withdrawn,
            Some(Text {
                en: "The release files moved.".to_string(),
                zh: "发布文件换了地址。".to_string()
            })
        );
        // The method is still there to read: an installation it made is still the catalog's.
        assert_eq!(recipe.method.kind(), Some(SourceKind::Direct));
        assert_eq!(tool.recipe(Platform::Macos).unwrap().withdrawn, None);

        let text = text.replace("发布文件换了地址。", "");
        let (_, problems) = parse_one("ripgrep.toml", &text);
        assert_eq!(problems, ["recipe 2: `withdrawn` needs both `en` and `zh`"]);
    }

    #[test]
    fn a_file_in_a_newer_format_is_skipped() {
        let (catalog, problems) =
            parse_one("ripgrep.toml", &RIPGREP.replace("format = 1", "format = 3"));
        assert!(catalog.tools().is_empty());
        assert_eq!(
            problems,
            ["format 3 needs a newer app (this one reads formats 1 to 2)"]
        );
    }

    #[test]
    fn reports_what_is_wrong_in_the_data() {
        let text = RIPGREP
            .replace(r#"id = "ripgrep""#, r#"id = "RipGrep""#)
            .replace(r#"bins = ["rg"]"#, r#"bins = ["rg.exe"]"#)
            .replace(r#"tag = "{version}""#, r#"tag = "latest-{channel}""#)
            .replace(r#"arm64 = "aarch64""#, r#"arm = "aarch64""#)
            .replace(
                r#"docs = "https://example.com/docs"
reason = { en = "static", zh = "静态" }"#,
                r#"docs = "http://example.com/docs"
reason = { en = "static", zh = "" }"#,
            );
        let (_, problems) = parse_one("ripgrep.toml", &text);
        assert_eq!(
            problems,
            [
                "`id` may hold lowercase letters, digits and `-`",
                "the file of tool `RipGrep` must be named `RipGrep.toml`",
                "`rg.exe` in `bins` must be a bare executable name, without `.exe`",
                "recipe 2: `reason` needs both `en` and `zh`",
                "recipe 2: `docs` must be an https:// address",
                "recipe 2: `arch` has no `arm64`",
                "recipe 2: `tag` has no `{version}`",
                "recipe 2: `{channel}` in `tag` is not a placeholder that field takes",
                "recipe 2: `bins` names `rg`, which is not one of the tool's executables",
            ]
        );
    }

    #[test]
    fn a_direct_recipe_says_where_the_executables_are_in_an_archive() {
        let bins = r#"bins = { rg = "ripgrep-{version}-{arch}-unknown-linux-musl/rg" }"#;
        let problems_with = |from: &str, to: &str| {
            assert!(RIPGREP.contains(from), "{from}");
            parse_one("ripgrep.toml", &RIPGREP.replace(from, to)).1
        };
        assert_eq!(
            problems_with(bins, ""),
            [
                "recipe 2: `bins` is missing: `asset` is an archive, and the recipe says where \
                 the executables are inside it"
            ]
        );
        assert_eq!(
            problems_with(bins, r#"bins = { rg = "../rg" }"#),
            ["recipe 2: `bins`: `../rg` must be a path inside the archive, with no `..`"]
        );
        // jq publishes the executable itself.
        let asset = r#"asset = "ripgrep-{version}-{arch}-unknown-linux-musl.tar.gz""#;
        assert_eq!(
            problems_with(asset, r#"asset = "rg-linux-{arch}""#),
            ["recipe 2: `bins` is for an archive, and `asset` is the executable itself"]
        );
        let bare = RIPGREP
            .replace(asset, r#"asset = "rg-linux-{arch}""#)
            .replace(bins, "");
        assert_eq!(parse_one("ripgrep.toml", &bare).1, [] as [&str; 0]);
        assert_eq!(
            problems_with(asset, r#"asset = "linux/rg.tar.gz""#),
            ["recipe 2: `asset` is the name of a release file, not a path"]
        );
    }

    const UV: &str = r#"
format = 1
id = "uv"
name = "uv"
homepage = "https://docs.astral.sh/uv/"
category = "package-managers"
bins = ["uv", "uvx"]

[description]
en = "Python package manager"
zh = "Python 包管理器"

[latest]
github = "astral-sh/uv"
tag = "{version}"

[[recipe]]
platforms = ["macos", "linux", "windows"]
source = "script"
docs = "https://example.com/docs"
reason = { en = "official", zh = "官方" }
install = [["sh", "-c", "curl -LsSf https://astral.sh/uv/install.sh | sh"]]
update = [["uv", "self", "update"]]
remove = ["~/.local/bin/uv", "~/.local/bin/uvx"]
bin_dirs = ["~/.local/bin"]
"#;

    const LATEST: &str = "[latest]\ngithub = \"astral-sh/uv\"\ntag = \"{version}\"\n";

    #[test]
    fn reads_where_the_latest_version_is_published() {
        let latest = |table: &str| {
            let (catalog, problems) = parse_one("uv.toml", &UV.replace(LATEST, table));
            (catalog.tool("uv").unwrap().latest.clone(), problems)
        };
        let github = Latest::Github {
            repo: "astral-sh/uv".to_string(),
            tag: "{version}".to_string(),
        };
        assert_eq!(latest(LATEST), (Some(github), vec![]));
        let npm = Latest::Npm {
            package: "pnpm".to_string(),
        };
        assert_eq!(latest("[latest]\nnpm = \"pnpm\"\n"), (Some(npm), vec![]));
        let url = Latest::Url {
            url: "https://example.com/stable.toml".to_string(),
            after: Some("version = '".to_string()),
        };
        assert_eq!(
            latest(
                "[latest]\nurl = \"https://example.com/stable.toml\"\nafter = \"version = '\"\n"
            ),
            (Some(url), vec![])
        );

        let one_kind =
            "latest: give `github` with `tag`, or `npm`, or `url` with an optional `after`";
        let needed = "a tool with a `script` recipe needs `[latest]`: the update check reads the latest version there";
        for table in [
            "[latest]\ngithub = \"astral-sh/uv\"\n",
            "[latest]\nnpm = \"uv\"\ntag = \"{version}\"\n",
            "[latest]\n",
        ] {
            assert_eq!(
                latest(table),
                (None, vec![one_kind.to_string(), needed.to_string()])
            );
        }
        assert_eq!(latest("").1, [needed]);
        assert_eq!(
            latest("[latest]\ngithub = \"uv\"\ntag = \"v{arch}\"\n").1,
            [
                "latest: `github` must be `owner/name`, not `uv`",
                "latest: `tag` must hold `{version}` and no other placeholder"
            ]
        );
        assert_eq!(
            latest("[latest]\nurl = \"http://example.com/stable\"\nafter = \"\"\n").1,
            [
                "latest: `url` must be an https:// address",
                "latest: `after` is empty"
            ]
        );
        // A field this app does not know. The tool stays, without an update check.
        let (found, problems) = latest("[latest]\ncrate = \"uv\"\n");
        assert_eq!(found, None);
        assert!(
            problems[0].starts_with("latest: unknown field `crate`"),
            "{problems:?}"
        );
    }

    #[test]
    fn uninstalling_deletes_only_inside_the_users_directories() {
        let problems = |paths: &str| {
            let remove = format!("remove = [{paths}]");
            parse_one(
                "uv.toml",
                &UV.replace(
                    r#"remove = ["~/.local/bin/uv", "~/.local/bin/uvx"]"#,
                    &remove,
                ),
            )
            .1
        };
        assert_eq!(
            problems(
                r#""~/Library/pnpm", '%LOCALAPPDATA%\pnpm', '%USERPROFILE%\.local\bin\uv.exe'"#
            ),
            Vec::<String>::new()
        );
        let refused: Vec<String> = ["~", "~/.local", "/usr/local/bin/uv", "~/.local/../..", "%LOCALAPPDATA%", "~/.local//uv"]
            .iter()
            .map(|path| {
                format!(
                    "recipe 1: `remove` takes a path two or more levels inside the home directory (`~/a/b`) or inside a per-user data directory (`%LOCALAPPDATA%\\a`), not `{path}`"
                )
            })
            .collect();
        assert_eq!(
            problems(
                r#""~", "~/.local", "/usr/local/bin/uv", "~/.local/../..", "%LOCALAPPDATA%", "~/.local//uv""#
            ),
            refused
        );

        // What a command of the tool's own deletes is for the user to read: Toolup deletes none
        // of it, so any path goes. It needs a command to describe.
        let listed = UV.replace(
            "bin_dirs =",
            "uninstall_deletes = [\"~/.cargo\"]\nbin_dirs =",
        );
        assert_eq!(
            parse_one("uv.toml", &listed).1,
            [
                "recipe 1: `uninstall_deletes` says what the `uninstall` commands delete, and there are none"
            ]
        );
        let listed = listed.replace(
            "bin_dirs =",
            "uninstall = [[\"uv\", \"self\", \"uninstall\"]]\nbin_dirs =",
        );
        assert_eq!(parse_one("uv.toml", &listed).1, Vec::<String>::new());
    }

    #[test]
    fn a_script_that_toolup_only_updates_has_no_install_and_no_uninstall() {
        // Homebrew's installer and uninstaller ask for an administrator password, which a task
        // cannot type: the recipe updates the tool and leaves both to the user.
        let install =
            "install = [[\"sh\", \"-c\", \"curl -LsSf https://astral.sh/uv/install.sh | sh\"]]\n";
        let remove = "remove = [\"~/.local/bin/uv\", \"~/.local/bin/uvx\"]\n";
        let text = UV.replace(install, "").replace(remove, "");
        let (catalog, problems) = parse_one("uv.toml", &text);
        assert_eq!(problems, Vec::<String>::new());
        let recipe = catalog
            .tool("uv")
            .and_then(|tool| tool.recipe(Platform::Macos));
        let Some(Method::Script(script)) = recipe.map(|recipe| &recipe.method) else {
            panic!("{recipe:?}");
        };
        assert!(script.install.is_none() && script.uninstall.is_empty());

        // A script that installs the tool also says how it goes away.
        let (_, problems) = parse_one("uv.toml", &UV.replace(remove, ""));
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("nothing uninstalls the tool")),
            "{problems:?}"
        );
    }

    #[test]
    fn requires_must_name_tools_of_the_catalog() {
        let text = RIPGREP.replace(
            r#"source = "unsupported""#,
            "source = \"unsupported\"\nrequires = [\"node\"]",
        );
        let (_, problems) = parse_one("ripgrep.toml", &text);
        assert_eq!(problems, ["requires `node`, which is not in the catalog"]);
    }

    #[test]
    fn the_builtin_catalog_has_no_problems() {
        let (catalog, problems) = Catalog::parse(FILES.iter().copied());
        let problems: Vec<String> = problems.iter().map(Problem::to_string).collect();
        assert_eq!(problems, Vec::<String>::new());
        assert!(catalog.tools().len() >= 14);
        for tool in catalog.tools() {
            for platform in Platform::ALL {
                assert!(
                    tool.recipe(platform).is_some(),
                    "{} on {}",
                    tool.id,
                    platform.as_str()
                );
            }
        }
    }
}
