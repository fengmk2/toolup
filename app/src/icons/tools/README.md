# The marks of the catalog's tools

One file per tool, named by the tool's id in the catalog. `../../ToolIcon.tsx` shows a mark beside the tool's
name, in the color of the text. A tool with no file here gets the first letter of its name.

Each file is one black shape on a 24 point square. The downloads (2026-12-10) carried a title, and jq's also a
style rule for a dark appearance: the files here have neither.

Each mark is the trademark of its project or company. Toolup shows it to say which tool a row is about. The
terms below are the ones the source states. Nobody has read each owner's brand guidelines against this use.

## From Simple Icons

Fourteen marks come from [Simple Icons](https://simpleicons.org) 16 (`simple-icons` on npm), which draws each brand's
logo as one path. Homebrew's came later, from 16.40.0 (2026-12-11), and Bun's, npm's and Yarn's from 16.41.0
(2026-12-13). The collection is CC0 1.0, and its disclaimer leaves permissions and brand guidelines to
whoever uses a mark. The source and the license of each are from the collection's own data.

| File | Mark | Source the collection names | Terms it names |
| --- | --- | --- | --- |
| `bat.svg` | bat | `doc/logo-header.svg` in sharkdp/bat | none (the repository is MIT or Apache 2.0) |
| `bun.svg` | Bun | bun.sh/press-kit | none |
| `claude-code.svg` | Claude Code | code.claude.com | none |
| `gemini-cli.svg` | Google Gemini | gemini.google.com | none |
| `gh.svg` | GitHub | github.com/logos | guidelines on that page |
| `git.svg` | Git | git-scm.com/community/logos | CC BY 3.0 |
| `homebrew.svg` | Homebrew | `assets/img/homebrew.svg` in Homebrew/brew.sh | none (the repository is BSD 2-Clause) |
| `node.svg` | Node.js | nodejs.org/en/about/branding | guidelines on that page |
| `npm.svg` | npm | npmjs.com | guidelines at docs.npmjs.com/policies/logos-and-usage |
| `pnpm.svg` | pnpm | pnpm.io/logos | none |
| `pre-commit.svg` | pre-commit | `logo.svg` in pre-commit/pre-commit.com | none (that repository has no license file) |
| `rustup.svg` | Rust | rust-lang.org | CC BY-SA 4.0, and the Rust media guide |
| `uv.svg` | uv | docs.astral.sh/uv | none |
| `yarn.svg` | Yarn | `yarn-kitten-circle.svg` in yarnpkg/assets | CC BY 4.0, and guidelines in that repository |

The GitHub CLI, the Gemini CLI and rustup have no mark of their own: they carry GitHub's, Gemini's and Rust's.

Three of these need a credit:

- The Git logo is by Jason Long, under the Creative Commons Attribution 3.0 Unported License
  (https://creativecommons.org/licenses/by/3.0/). Simple Icons redrew it in one color.
- The Rust logo belongs to the Rust Foundation. Its trademark policy gives the logo under the Creative Commons
  Attribution license 4.0 (https://creativecommons.org/licenses/by/4.0/), where the collection's data says
  CC BY-SA 4.0. Simple Icons redrew it in one color. The policy also limits uses that look official or endorsed.
- The Yarn logo is from yarnpkg/assets, under the Creative Commons Attribution 4.0 International License
  (https://creativecommons.org/licenses/by/4.0/). Simple Icons redrew it in one color.

## From the project

- `codiff.svg` is the front page and the two signs of `electron/icons/Codiff.icon/Assets/codiff.svg` in
  nkzw-tech/codiff (2026-12-23), whose `LICENSE` is MIT, copyright Nakazawa Tech. Changed here: one color, the
  signs cut out of the page, and neither the background, the two pages behind it nor the shadows.
- `jq.svg` is `docs/public/icon.svg` in jqlang/jq. jq's `COPYING` puts everything under `docs/` under the
  Creative Commons Attribution 3.0 license (https://creativecommons.org/licenses/by/3.0/). Changed here: one
  color where the file has two grays, and no style rule.
- `vite-plus.svg` is the mark of `docs/public/favicon.svg` in voidzero-dev/vite-plus (2026-12-11), whose
  `LICENSE` is MIT, copyright VoidZero Inc. Changed here: the file's first path alone, in black, without the
  masked ellipses that shade it, on a square around the file's 17 by 16 box.

## Tools without a file

- fd: its logo (`doc/logo.svg` in sharkdp/fd) is a folder tree beside the letters "fd", set in two fonts the
  file does not carry. In a 16 point square nobody could read it.
- bacon: Canop/bacon has `img/logo-icon.svg`. The repository is AGPL 3.0 and says nothing else about the logo,
  so the file was left where it is.
- ripgrep: BurntSushi/ripgrep has no logo file.
- go: go.dev/brand (2026-12-22) asks not to use the Go logo without permission, and takes the name in plain
  text. Simple Icons has the logo. The Gopher is under CC BY 4.0, but it is a drawing, not a mark for a 16 point square.

## Adding one

Take the mark from the project's own site or repository, or from Simple Icons. Keep the shapes and drop the
rest: scripts, styles, links, titles. Add the import and the tool's id to `ToolIcon.tsx`, and a row here.
