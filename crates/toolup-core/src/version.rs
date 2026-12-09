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

#[cfg(test)]
mod tests {
    use super::extract;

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
