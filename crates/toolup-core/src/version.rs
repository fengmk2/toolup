//! Reading a version out of what a tool prints.

/// The first dotted number in `text`, with a pre-release or build suffix if it has one.
///
/// Covers what tools print for `--version`: `ripgrep 16.0.0`, `jq-1.8.2`, `gh version 2.106.1
/// (2026-11-30)`, `go version go1.25.3 darwin/arm64`, `v26.14.0`.
pub fn extract(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut start = 0;
    while start < bytes.len() {
        let after_number =
            start > 0 && (bytes[start - 1].is_ascii_digit() || bytes[start - 1] == b'.');
        if !bytes[start].is_ascii_digit() || after_number {
            start += 1;
            continue;
        }
        let mut end = start;
        let mut dots = 0;
        loop {
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            let more =
                end + 1 < bytes.len() && bytes[end] == b'.' && bytes[end + 1].is_ascii_digit();
            if !more {
                break;
            }
            dots += 1;
            end += 1;
        }
        if dots == 0 {
            start = end.max(start + 1);
            continue;
        }
        // `1.0.0-beta.2`, `0.9.8+build.5`
        if end + 1 < bytes.len()
            && matches!(bytes[end], b'-' | b'+')
            && bytes[end + 1].is_ascii_alphanumeric()
        {
            end += 1;
            while end < bytes.len()
                && (bytes[end].is_ascii_alphanumeric() || matches!(bytes[end], b'.' | b'-' | b'+'))
            {
                end += 1;
            }
            while matches!(bytes[end - 1], b'.' | b'-' | b'+') {
                end -= 1;
            }
        }
        return Some(text[start..end].to_string());
    }
    None
}

/// Whether version `a` is newer than version `b`: by their dotted numbers, and a version with a
/// pre-release suffix is older than the same numbers without one, a checkout past them newer.
/// `false` when either is not a version.
pub fn newer(a: &str, b: &str) -> bool {
    match (parse(a), parse(b)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// Where a version stands among those with its numbers, earliest first.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    /// `2.0.0-rc.1`
    Pre(String),
    Release,
    /// So many commits after the release, as `git describe` writes them: `7.0.21-6-gd0bf59d`.
    Past(u64),
}

/// The numbers of a version and its stage.
fn parse(version: &str) -> Option<(Vec<u64>, Stage)> {
    let version = version.strip_prefix('v').unwrap_or(version);
    let (numbers, suffix) = match version.find(['-', '+']) {
        Some(at) => version.split_at(at),
        None => (version, ""),
    };
    let mut numbers = numbers
        .split('.')
        .map(|part| part.parse::<u64>().ok())
        .collect::<Option<Vec<u64>>>()?;
    // `1.2` and `1.2.0` are the same version.
    while numbers.len() > 1 && numbers.last() == Some(&0) {
        numbers.pop();
    }
    let stage = match suffix.strip_prefix('-') {
        None | Some("") => Stage::Release,
        Some(pre) => commits_past(pre).map_or_else(|| Stage::Pre(pre.to_string()), Stage::Past),
    };
    Some((numbers, stage))
}

/// The commits of `6-gd0bf59d`: a count, then `g` and an abbreviated commit, maybe `-dirty`.
fn commits_past(suffix: &str) -> Option<u64> {
    let suffix = suffix.strip_suffix("-dirty").unwrap_or(suffix);
    let (commits, commit) = suffix.split_once("-g")?;
    let is_commit = commit.len() >= 4 && commit.chars().all(|c| c.is_ascii_hexdigit());
    is_commit.then(|| commits.parse().ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::{extract, newer};

    #[test]
    fn compares_versions_by_their_numbers() {
        assert!(newer("0.13.13", "0.9.8"));
        assert!(newer("12.28.0", "10.27.0"));
        assert!(newer("1.8.2", "1.7.1-apple"));
        assert!(newer("2.0.0", "2.0.0-rc.1"));
        assert!(newer("2.0.0-rc.2", "2.0.0-rc.1"));
        assert!(!newer("2.1", "2.1.0"));
        assert!(!newer("1.29.3", "1.29.3"));
        assert!(!newer("1.29.2", "1.29.3"));
        assert!(!newer("nightly", "1.0.0"));
    }

    #[test]
    fn a_checkout_past_a_release_is_not_older_than_it() {
        // `git describe` of Homebrew six commits after the 7.0.21 tag.
        assert!(!newer("7.0.21", "7.0.21-6-gd0bf59d"));
        assert!(!newer("7.0.21", "7.0.21-6-gd0bf59d-dirty"));
        assert!(newer("7.0.22", "7.0.21-6-gd0bf59d"));
        assert!(newer("7.0.21", "7.0.20-6-gd0bf59d"));
    }

    #[test]
    fn finds_the_version_in_what_tools_print() {
        for (text, version) in [
            (
                "ripgrep 16.0.0\n\nfeatures:+pcre2\nsimd(compile):+NEON",
                "16.0.0",
            ),
            ("jq-1.8.2", "1.8.2"),
            (
                "gh version 2.106.1 (2026-11-30)\nhttps://github.com/cli/cli/releases/tag/v2.106.1",
                "2.106.1",
            ),
            ("go version go1.25.3 darwin/arm64", "1.25.3"),
            ("v26.14.0", "26.14.0"),
            ("git version 2.50.1 (Apple Git-155)", "2.50.1"),
            ("2.1.337 (Claude Code)", "2.1.337"),
            ("uv 0.9.8 (Homebrew 2025-11-07)", "0.9.8"),
            ("rustup 1.29.3 (e4f3ad6f8 2026-10-28)", "1.29.3"),
            ("aws-cli/2.31.0 Python/3.13.7 Darwin/25.0.0", "2.31.0"),
            ("openjdk version \"21.0.5\" 2024-10-15", "21.0.5"),
            ("tool 1.0.0-beta.2 (abc)", "1.0.0-beta.2"),
            ("tool 0.171.0-alpha.3.", "0.171.0-alpha.3"),
            ("Docker version 28.5.1, build e180ab8", "28.5.1"),
            ("pnpm 11.0 is here", "11.0"),
        ] {
            assert_eq!(extract(text).as_deref(), Some(version), "{text}");
        }
    }

    #[test]
    fn a_text_without_a_dotted_number_has_no_version() {
        for text in [
            "",
            "command not found",
            "build e180ab8 on x86_64",
            "version 7",
        ] {
            assert_eq!(extract(text), None, "{text}");
        }
    }
}
