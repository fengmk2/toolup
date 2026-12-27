//! What a scan shows to be wrong with the installations of a tool: a command that PATH resolves
//! to an older version than another installation has, and a tool installed more than once.
//! A finding names the installations. What to do about them is the user's choice, through the
//! actions of each installation.

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

use crate::scan::ToolReport;
use crate::version;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// PATH resolves the tool's command to one installation, and another has a newer version.
    Shadowed,
    /// The tool is installed more than once, and the scan read no newer version than the one
    /// PATH resolves to.
    Duplicate,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub kind: Kind,
    /// The tool's id in the catalog.
    pub tool: String,
    /// The installation PATH resolves the command to, by its place among the tool's
    /// installations. `None`: PATH has none of them.
    pub active: Option<usize>,
    /// For `Shadowed`: the installations with a newer version than the active one, the newest
    /// first.
    pub newer: Vec<usize>,
}

/// The findings about `tools`: the commands PATH resolves to an older version first, then the
/// other tools installed more than once, each kind in the order of `tools`. An installation
/// whose version the scan could not read is neither older nor newer than another.
pub fn findings(tools: &[ToolReport]) -> Vec<Finding> {
    let mut found: Vec<Finding> = tools.iter().filter_map(finding).collect();
    found.sort_by_key(|finding| finding.kind != Kind::Shadowed);
    found
}

fn finding(tool: &ToolReport) -> Option<Finding> {
    if tool.instances.len() < 2 {
        return None;
    }
    let version = |index: usize| tool.instances[index].version.as_deref();
    let active = tool.instances.iter().position(|instance| instance.active);
    let mut newer: Vec<usize> = match active.and_then(version) {
        Some(running) => (0..tool.instances.len())
            .filter(|index| version(*index).is_some_and(|other| version::newer(other, running)))
            .collect(),
        None => Vec::new(),
    };
    // The newest first. Two of one version stay in the order of the report.
    newer.sort_by(|a, b| match (version(*a), version(*b)) {
        (Some(a), Some(b)) if version::newer(a, b) => Ordering::Less,
        (Some(a), Some(b)) if version::newer(b, a) => Ordering::Greater,
        _ => Ordering::Equal,
    });
    let kind = match newer.is_empty() {
        true => Kind::Duplicate,
        false => Kind::Shadowed,
    };
    Some(Finding {
        kind,
        tool: tool.id.clone(),
        active,
        newer,
    })
}

#[cfg(test)]
mod tests {
    use super::{Finding, Kind, findings};
    use crate::catalog::{Category, SourceKind};
    use crate::scan::{Instance, Standing, ToolReport};

    /// A tool with one installation per version, in PATH order. `active`: the place of the one
    /// PATH resolves to.
    fn tool(id: &str, versions: &[Option<&str>], active: Option<usize>) -> ToolReport {
        let instance = |(index, version): (usize, &Option<&str>)| Instance {
            source: SourceKind::Homebrew,
            manager: None,
            package: Some(id.to_string()),
            version: version.map(str::to_string),
            bin: id.to_string(),
            path: None,
            on_path: active == Some(index),
            real_path: None,
            active: active == Some(index),
            standing: Standing::Recommended,
            latest: None,
            outdated: false,
            held: false,
            cask: false,
            rule: None,
            opens: None,
        };
        ToolReport {
            id: id.to_string(),
            name: id.to_string(),
            category: Category::ModernUnix,
            recipe_source: None,
            instances: versions.iter().enumerate().map(instance).collect(),
        }
    }

    fn found(kind: Kind, tool: &str, active: Option<usize>, newer: &[usize]) -> Finding {
        Finding {
            kind,
            tool: tool.to_string(),
            active,
            newer: newer.to_vec(),
        }
    }

    #[test]
    fn a_tool_installed_once_has_no_finding() {
        assert_eq!(findings(&[]), []);
        assert_eq!(findings(&[tool("jq", &[Some("1.8.2")], Some(0))]), []);
        // PATH does not have it: that is no finding of these two kinds.
        assert_eq!(findings(&[tool("jq", &[Some("1.8.2")], None)]), []);
    }

    #[test]
    fn the_command_path_resolves_to_is_older_than_another_installation() {
        let tools = [tool("rg", &[Some("14.1.0"), Some("15.1.0")], Some(0))];
        assert_eq!(
            findings(&tools),
            [found(Kind::Shadowed, "rg", Some(0), &[1])]
        );

        // Every newer one, the newest first. One of the same version is not newer, and a
        // release is newer than its own pre-release.
        let versions = [
            Some("22.19.0"),
            Some("22.21.0-rc.1"),
            Some("22.21.0"),
            Some("26.15.0"),
            Some("22.19"),
            Some("20.19.6"),
            Some("26.15.0"),
        ];
        let tools = [tool("node", &versions, Some(0))];
        assert_eq!(
            findings(&tools),
            [found(Kind::Shadowed, "node", Some(0), &[3, 6, 2, 1])]
        );

        // The active one need not be the first the scan lists.
        let tools = [tool("rg", &[Some("15.1.0"), Some("14.1.0")], Some(1))];
        assert_eq!(
            findings(&tools),
            [found(Kind::Shadowed, "rg", Some(1), &[0])]
        );
    }

    #[test]
    fn a_tool_installed_more_than_once_runs_its_newest_version() {
        let tools = [tool("rg", &[Some("15.1.0"), Some("14.1.0")], Some(0))];
        assert_eq!(
            findings(&tools),
            [found(Kind::Duplicate, "rg", Some(0), &[])]
        );
        let tools = [tool("rg", &[Some("15.1.0"), Some("15.1.0")], Some(0))];
        assert_eq!(
            findings(&tools),
            [found(Kind::Duplicate, "rg", Some(0), &[])]
        );
    }

    #[test]
    fn a_version_nobody_could_read_is_neither_older_nor_newer() {
        // The active one printed no version.
        let tools = [tool("git", &[None, Some("2.54.0")], Some(0))];
        assert_eq!(
            findings(&tools),
            [found(Kind::Duplicate, "git", Some(0), &[])]
        );
        // Another one printed none, or something that is no version.
        let tools = [tool(
            "git",
            &[Some("2.54.0"), None, Some("latest")],
            Some(0),
        )];
        assert_eq!(
            findings(&tools),
            [found(Kind::Duplicate, "git", Some(0), &[])]
        );
        // PATH has none of them: there is no version the command runs.
        let tools = [tool("node", &[Some("20.19.6"), Some("24.13.0")], None)];
        assert_eq!(
            findings(&tools),
            [found(Kind::Duplicate, "node", None, &[])]
        );
    }

    #[test]
    fn the_older_commands_come_first() {
        let tools = [
            tool("bat", &[Some("0.26.0"), Some("0.25.0")], Some(0)),
            tool("fd", &[Some("10.5.2")], Some(0)),
            tool("jq", &[Some("1.7.1"), Some("1.8.2")], Some(0)),
            tool("pnpm", &[Some("12.28.0"), Some("10.27.0")], Some(0)),
            tool("rg", &[Some("14.1.0"), Some("15.1.0")], Some(0)),
        ];
        let kinds: Vec<(Kind, String)> = findings(&tools)
            .into_iter()
            .map(|finding| (finding.kind, finding.tool))
            .collect();
        let expected = [
            (Kind::Shadowed, "jq"),
            (Kind::Shadowed, "rg"),
            (Kind::Duplicate, "bat"),
            (Kind::Duplicate, "pnpm"),
        ];
        assert_eq!(kinds, expected.map(|(kind, tool)| (kind, tool.to_string())));
    }

    #[test]
    fn a_finding_serializes_for_the_interface() {
        let tools = [tool("rg", &[Some("14.1.0"), Some("15.1.0")], Some(0))];
        let json = serde_json::to_value(findings(&tools)).unwrap();
        assert_eq!(
            json,
            serde_json::json!([{ "kind": "shadowed", "tool": "rg", "active": 0, "newer": [1] }])
        );
    }
}
