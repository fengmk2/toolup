//! What the user set in the app, kept in `settings.json` of Toolup's data directory: a proxy,
//! mirrors for the registries the package managers install from, the answer to the offer to put
//! the bin directory on PATH, and the language and appearance the app shows.
//!
//! The proxy goes to the commands a task runs, as the environment variables they read, and to
//! Toolup's own requests. A mirror goes to one command as arguments or as variables, and the plan
//! shows them. Toolup writes neither into the configuration of npm, Homebrew, cargo or uv.

use std::path::PathBuf;

use serde::{Deserialize, Deserializer, Serialize};

use crate::catalog::SourceKind;
use crate::machine::Machine;
use crate::store;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The user said no to the line that puts the bin directory on PATH.
    pub path_declined: bool,
    /// Toolup put the bin directory in the PATH of the user's account, on Windows, and may take
    /// it out again.
    pub path_account: bool,
    /// `http://host:port`. Empty: Toolup sets no proxy of its own, and the commands see the
    /// proxy variables this program started with.
    pub proxy: String,
    pub mirrors: Mirrors,
    pub catalog: CatalogUpdates,
    pub list: OwnList,
    pub language: Language,
    pub appearance: Appearance,
}

/// The language the app shows. `System`: the system's, the one the app has translations in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    System,
    En,
    Zh,
}

/// The appearance the app shows. `System`: the system's, and it follows a change there.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

// A value this version does not know, which a newer one may write, reads as the system's: the
// other settings in the file stay.
impl<'de> Deserialize<'de> for Language {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Language, D::Error> {
        Ok(match serde_json::Value::deserialize(from)?.as_str() {
            Some("en") => Language::En,
            Some("zh") => Language::Zh,
            _ => Language::System,
        })
    }
}

impl<'de> Deserialize<'de> for Appearance {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Appearance, D::Error> {
        Ok(match serde_json::Value::deserialize(from)?.as_str() {
            Some("light") => Appearance::Light,
            Some("dark") => Appearance::Dark,
            _ => Appearance::System,
        })
    }
}

/// How the app comes by a catalog newer than the one built into it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CatalogUpdates {
    /// Ask for a newer catalog at start and once a day. Off: only when the user asks.
    pub auto: bool,
    /// An npm registry to ask in place of npm's own and its mirror: one inside a company's
    /// network. The app asks no other, and trusts what this one answers.
    pub url: String,
}

impl Default for CatalogUpdates {
    fn default() -> CatalogUpdates {
        CatalogUpdates {
            auto: true,
            url: String::new(),
        }
    }
}

/// The user's own list of tools (`manifest`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnList {
    /// An `https://` link, or the path of a file. Empty: the user has no list.
    pub source: String,
    /// Ask the link at start and once a day. Off: only when the user asks.
    pub auto: bool,
}

impl Default for OwnList {
    fn default() -> OwnList {
        OwnList {
            source: String::new(),
            auto: true,
        }
    }
}

/// The mirror preset: one switch for all registries, and one per registry to leave it out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mirrors {
    /// Off: every package manager installs from its official registry.
    pub on: bool,
    /// The user answered the question about mirrors, or set the switch. The app asks once.
    pub asked: bool,
    pub npm: bool,
    pub homebrew: bool,
    pub cargo: bool,
    pub uv: bool,
}

impl Default for Mirrors {
    fn default() -> Mirrors {
        Mirrors {
            on: false,
            asked: false,
            npm: true,
            homebrew: true,
            cargo: true,
            uv: true,
        }
    }
}

/// The mirror of one registry in the preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Mirror {
    /// The package manager that installs from the registry.
    pub source: SourceKind,
    /// Who runs the mirror.
    pub by: &'static str,
    pub url: &'static str,
}

/// The preset. Each address was read on 2026-12-10: it answers the request the update check
/// makes, in the form the official registry answers it.
pub const MIRRORS: [Mirror; 4] = [
    Mirror {
        source: SourceKind::Npm,
        by: "npmmirror",
        url: "https://registry.npmmirror.com",
    },
    Mirror {
        source: SourceKind::Homebrew,
        by: "TUNA",
        url: "https://mirrors.tuna.tsinghua.edu.cn/homebrew-bottles",
    },
    Mirror {
        source: SourceKind::Cargo,
        by: "RsProxy",
        url: "https://rsproxy.cn/index",
    },
    Mirror {
        source: SourceKind::Uv,
        by: "TUNA",
        url: "https://pypi.tuna.tsinghua.edu.cn",
    },
];

/// npm's own registry.
pub const NPM: &str = "https://registry.npmjs.org";

/// The index uv installs from when no one names another.
pub const PYPI_SIMPLE: &str = "https://pypi.org/simple";

/// The name cargo knows the mirror by, for the length of one command.
const CARGO_MIRROR: &str = "toolup-mirror";

/// The variables a command reads its proxy from. curl reads the lowercase names, and only the
/// lowercase one for plain HTTP.
pub const PROXY_VARS: [&str; 6] = [
    "HTTPS_PROXY",
    "https_proxy",
    "HTTP_PROXY",
    "http_proxy",
    "ALL_PROXY",
    "all_proxy",
];

impl Mirrors {
    /// The mirror `source` installs from, when the preset is on and has the source in it.
    pub fn of(&self, source: SourceKind) -> Option<&'static str> {
        let takes_part = match source {
            SourceKind::Npm => self.npm,
            SourceKind::Homebrew => self.homebrew,
            SourceKind::Cargo => self.cargo,
            SourceKind::Uv => self.uv,
            _ => false,
        };
        let mirror = MIRRORS.iter().find(|mirror| mirror.source == source)?;
        (self.on && takes_part).then_some(mirror.url)
    }

    /// `--registry=…` for an npm command that installs.
    pub fn npm_args(&self) -> Vec<String> {
        let mirror = self.of(SourceKind::Npm);
        mirror
            .map(|url| format!("--registry={url}"))
            .into_iter()
            .collect()
    }

    /// The variables that point Homebrew's formula list and its bottles at the mirror. Homebrew
    /// falls back to its own servers for a file the mirror lacks. The variables that move the Git
    /// remotes are left out: `brew update` writes those into the user's Homebrew.
    pub fn homebrew_env(&self) -> Vec<(String, String)> {
        let Some(url) = self.of(SourceKind::Homebrew) else {
            return Vec::new();
        };
        vec![
            ("HOMEBREW_API_DOMAIN".to_string(), format!("{url}/api")),
            ("HOMEBREW_BOTTLE_DOMAIN".to_string(), url.to_string()),
        ]
    }

    /// `--config` arguments that make one cargo command read crates.io through the mirror. cargo
    /// takes a source replacement from its configuration only, and these arguments are
    /// configuration for one command. The crate keeps crates.io as its source in cargo's records.
    pub fn cargo_args(&self) -> Vec<String> {
        let Some(url) = self.of(SourceKind::Cargo) else {
            return Vec::new();
        };
        vec![
            "--config".to_string(),
            format!("source.crates-io.replace-with=\"{CARGO_MIRROR}\""),
            "--config".to_string(),
            format!("source.{CARGO_MIRROR}.registry=\"sparse+{url}/\""),
        ]
    }

    /// `--default-index …` for a uv command that installs or upgrades a tool. uv writes an index
    /// it was given into the tool's own record and upgrades from it afterwards. `recorded` is the
    /// index the tool has there. A tool on PyPI moves to the mirror when the mirror is on, a tool
    /// on the mirror moves back to PyPI when it is off, and a tool on an index the user chose
    /// stays on it.
    pub fn uv_args(&self, recorded: Option<&str>) -> Vec<String> {
        let mirror = MIRRORS
            .iter()
            .find(|mirror| mirror.source == SourceKind::Uv);
        let Some(mirror) = mirror.map(|mirror| format!("{}/simple", mirror.url)) else {
            return Vec::new();
        };
        let recorded = recorded.map(|index| index.trim_end_matches('/'));
        let index = match (self.of(SourceKind::Uv), recorded) {
            (Some(_), None | Some(PYPI_SIMPLE)) => mirror,
            (None, Some(recorded)) if recorded == mirror => PYPI_SIMPLE.to_string(),
            _ => return Vec::new(),
        };
        vec!["--default-index".to_string(), index]
    }

    /// Where the update check asks for the newest version of an npm package, of a crate and of a
    /// Python package: the registries the installs read.
    pub fn registries(&self) -> Registries {
        Registries {
            npm: self.of(SourceKind::Npm).unwrap_or(NPM),
            crates: self
                .of(SourceKind::Cargo)
                .unwrap_or("https://index.crates.io"),
            pypi: self.of(SourceKind::Uv).unwrap_or("https://pypi.org"),
        }
    }
}

/// The registries the update check reads, without a slash at the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Registries {
    pub npm: &'static str,
    /// The sparse index of crates.
    pub crates: &'static str,
    pub pypi: &'static str,
}

impl Settings {
    pub fn file(machine: &Machine) -> PathBuf {
        machine.data_dir().join("settings.json")
    }

    /// The settings of this machine's user. A file that is missing or that no one can read as
    /// settings gives the settings of a first start.
    pub fn load(machine: &Machine) -> Settings {
        let text = std::fs::read_to_string(Settings::file(machine)).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    }

    /// Keeps the settings. A key in the file that this version does not know stays there: a
    /// newer version may have written it. The proxy may carry a password, so on Unix only the
    /// user can read the file.
    pub fn save(&self, machine: &Machine) -> std::io::Result<()> {
        let file = Settings::file(machine);
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let before: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
        let mut kept = before.as_object().cloned().unwrap_or_default();
        if let serde_json::Value::Object(mine) = serde_json::to_value(self)? {
            kept.extend(mine);
        }
        store::save_private(&file, &serde_json::to_string_pretty(&kept)?)
    }

    /// The proxy variables for a command. None when the user set no proxy in Toolup.
    pub fn proxy_env(&self) -> Vec<(String, String)> {
        let vars = PROXY_VARS.iter().filter(|_| !self.proxy.is_empty());
        vars.map(|name| (name.to_string(), self.proxy.clone()))
            .collect()
    }

    /// The proxy without the name and the password it may carry, for the user to read.
    pub fn proxy_shown(&self) -> Option<String> {
        (!self.proxy.is_empty()).then(|| without_login(&self.proxy))
    }
}

/// `proxy` without `name:password@`.
pub fn without_login(proxy: &str) -> String {
    let (scheme, rest) = proxy.split_once("://").unwrap_or(("http", proxy));
    let host = rest.rsplit_once('@').map_or(rest, |(_, host)| host);
    format!("{scheme}://{host}")
}

/// A proxy as the user typed it, in the form the commands take: `http://host:port`. An address
/// without a scheme is an HTTP proxy. Empty stays empty: no proxy.
pub fn proxy(typed: &str) -> Result<String, String> {
    let typed = typed.trim();
    if typed.is_empty() {
        return Ok(String::new());
    }
    let (scheme, rest) = typed.split_once("://").unwrap_or(("http", typed));
    let scheme = scheme.to_ascii_lowercase();
    if !["http", "https", "socks5", "socks5h"].contains(&scheme.as_str()) {
        return Err(format!(
            "`{scheme}://` is not a proxy Toolup can use: it takes http://, https://, socks5:// \
             and socks5h://"
        ));
    }
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    let host_port = rest.rsplit_once('@').map_or(rest, |(_, host)| host);
    let (host, port) = match host_port.strip_prefix('[') {
        // An IPv6 address stands between brackets.
        Some(v6) => {
            let (host, after) = v6.split_once(']').ok_or("the proxy address has no `]`")?;
            (host, after.strip_prefix(':'))
        }
        None => match host_port.rsplit_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (host_port, None),
        },
    };
    let plain = |c: char| c.is_ascii_graphic() && !"/\\?#\"'`<>{}|^".contains(c);
    if host.is_empty() || !rest.chars().all(plain) {
        return Err(format!(
            "`{}` is not a proxy address: write it as http://host:port",
            without_login(typed)
        ));
    }
    if let Some(port) = port
        && !port.parse::<u16>().is_ok_and(|port| port > 0)
    {
        return Err(format!("`{port}` is not a port"));
    }
    Ok(format!("{scheme}://{rest}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_proxy_is_an_address_the_commands_take() {
        assert_eq!(proxy(""), Ok(String::new()));
        assert_eq!(proxy("  "), Ok(String::new()));
        assert_eq!(proxy("127.0.0.1:7890").unwrap(), "http://127.0.0.1:7890");
        assert_eq!(
            proxy(" http://proxy.corp:3128/ ").unwrap(),
            "http://proxy.corp:3128"
        );
        assert_eq!(proxy("HTTP://proxy.corp").unwrap(), "http://proxy.corp");
        assert_eq!(proxy("socks5://[::1]:1080").unwrap(), "socks5://[::1]:1080");
        assert_eq!(
            proxy("https://ada:secret@proxy.corp:443").unwrap(),
            "https://ada:secret@proxy.corp:443"
        );
        for wrong in [
            "ftp://proxy.corp:21",
            "http://",
            "http://proxy.corp:port",
            "http://proxy.corp:0",
            "http://proxy.corp:70000",
            "http://proxy corp:80",
            "http://proxy.corp/path",
            "http://[::1:80",
        ] {
            assert!(proxy(wrong).is_err(), "{wrong}");
        }
        // What the user reads has no password.
        assert!(
            !proxy("http://ada:secret@proxy corp")
                .unwrap_err()
                .contains("secret")
        );
        let settings = Settings {
            proxy: "http://ada:secret@proxy.corp:3128".to_string(),
            ..Settings::default()
        };
        assert_eq!(settings.proxy_shown().unwrap(), "http://proxy.corp:3128");
        assert_eq!(settings.proxy_env().len(), PROXY_VARS.len());
        assert_eq!(Settings::default().proxy_env(), Vec::new());
        assert_eq!(Settings::default().proxy_shown(), None);
    }

    #[test]
    fn a_mirror_is_in_force_when_the_preset_is_on_and_has_the_source() {
        let off = Mirrors::default();
        assert_eq!(off.of(SourceKind::Npm), None);
        assert_eq!(off.registries().npm, "https://registry.npmjs.org");
        assert!(off.npm_args().is_empty() && off.cargo_args().is_empty());
        assert!(off.homebrew_env().is_empty() && off.uv_args(None).is_empty());

        let on = Mirrors {
            on: true,
            cargo: false,
            ..Mirrors::default()
        };
        assert_eq!(
            on.of(SourceKind::Npm),
            Some("https://registry.npmmirror.com")
        );
        assert_eq!(on.of(SourceKind::Cargo), None);
        assert_eq!(on.of(SourceKind::Script), None);
        assert_eq!(on.npm_args(), ["--registry=https://registry.npmmirror.com"]);
        assert!(on.cargo_args().is_empty());
        let registries = on.registries();
        assert_eq!(registries.crates, "https://index.crates.io");
        assert_eq!(registries.pypi, "https://pypi.tuna.tsinghua.edu.cn");
    }

    #[test]
    fn a_uv_tool_that_has_the_mirror_in_its_record_goes_back_to_pypi() {
        let mirror = "https://pypi.tuna.tsinghua.edu.cn/simple";
        let on = Mirrors {
            on: true,
            ..Mirrors::default()
        };
        assert_eq!(on.uv_args(None), ["--default-index", mirror]);
        assert_eq!(on.uv_args(Some(PYPI_SIMPLE)), ["--default-index", mirror]);
        assert!(on.uv_args(Some(mirror)).is_empty());
        assert!(on.uv_args(Some("https://pypi.corp/simple")).is_empty());
        let off = Mirrors::default();
        assert_eq!(off.uv_args(Some(mirror)), ["--default-index", PYPI_SIMPLE]);
        assert_eq!(
            off.uv_args(Some("https://pypi.tuna.tsinghua.edu.cn/simple/")),
            ["--default-index", PYPI_SIMPLE]
        );
        // An index the user chose is the user's.
        assert!(off.uv_args(Some("https://pypi.corp/simple")).is_empty());
        assert!(off.uv_args(None).is_empty());
    }
}
