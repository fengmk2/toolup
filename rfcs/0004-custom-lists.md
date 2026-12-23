# RFC 0004: A list of your own tools, from a link or a file

- Status: accepted (2026-12-23), implemented for 0.9.0
- Date: 2026-12-23
- Related: [product-design.md](../product-design.md) section 4 (user C), section 5 (needs N8 and N10), section 10 (v1 leaves lists out, v1.2 has them); [catalog/README.md](../catalog/README.md); [RFC 0001](0001-catalog-publish-to-npm.md) for how the app fetches the catalog

## Summary

You write down the tools you want in one file, put it at an `https://` link or on disk, and give Toolup the address. Toolup compares the list with the machine and shows three groups: missing, on the list, and not on the list. One confirmation installs what is missing. A package that a coding agent installed shows up under "Not on the list", where you can uninstall it.

A list names catalog tools by id, and packages the catalog lacks by source and name, such as Homebrew's `wget`. It holds no commands.

A user asked for this with two needs: "you can have yours, I can have mine, load it and it is there", and finding what agents installed without asking. 0.8.0 covers part of the second: the app shows packages outside the catalog and updates and uninstalls them. It does not know which of them you wanted.

Decided by the maintainer (2026-12-23):

1. **A list names** catalog ids, and packages from Homebrew's own formulae, npm, crates.io and PyPI. It takes no install commands: whoever edits the file could then run commands on your machine.
2. **A tool that is not on the list** gets a mark, and you uninstall it one at a time. There is no button that uninstalls all of them, as `brew bundle cleanup` does: a wrong link or an emptied file would put your whole machine in one confirmation.
3. **One list at a time.** Several lists need rules for which one wins, and nobody has asked for them.
4. **You edit the list**, in your editor or on GitHub. Toolup writes a first one from the machine and reads it afterwards. Editing inside the app can follow.

## Where things stand

Checked on 2026-12-23 in the code of 0.8.0 and on an Apple silicon Mac with Homebrew 7.

**The catalog has 21 tools, built into the app.** A newer catalog comes from npm. The setting `catalog.url` names another npm registry for it, so a company can host the catalog, and a person with a text file cannot use it.

**The scan finds packages outside the catalog** from Homebrew, npm, cargo and uv. Each has an id made of source and name, `homebrew:wget`. The scan separates packages you asked for from dependencies. It does not list WinGet and Scoop packages outside the catalog, or casks outside it.

**The core updates and uninstalls those packages, and cannot install one.** `tasks::plan` answers `UnknownTool` for an install of `homebrew:wget` on a machine without it.

**A plan depends on the machine.** An install that needs a missing tool gets `Refusal::Requires`, and the app asks you to install that tool first. Toolup does not install Homebrew itself: its installer asks for an administrator password.

**"Update all" confirms many plans in one dialog**, with each command written out. You accept all of them or none.

**Crates outside the catalog update without `--locked`.** A catalog recipe can ask for `--locked`, and `bacon` does. Without it, cargo picks newer versions of a crate's dependencies than its author built it with. `cargo-nextest` depends on `locked-tripwire`, a crate meant to stop such a build, so this RFC first said that 0.8.0 should fail to update it. That was wrong: `cargo install cargo-nextest` built 0.9.154 without `--locked` on 2026-12-23.

What other tools do:

| Tool | List | Can it run code? | What it does with the rest |
| --- | --- | --- | --- |
| Homebrew `brew bundle` | `Brewfile`, with entries for formulae, npm, cargo, uv, WinGet and others | Yes: Homebrew evaluates the file as Ruby | `brew bundle cleanup` uninstalls what the file does not name, after a prompt or with `--force` |
| WinGet `export` and `import` | JSON of package ids per source | No | Nothing |
| mise | `mise.toml` | Yes, so mise asks you to trust a file first. Its paranoid mode ties the trust to the file's hash | Not compared here |
| Klim | YAML packs with names from its own registry | No | Not compared here |

## Design

### The file

```toml
format = 1
name = "My machines"

# Ids from Toolup's catalog. Toolup picks the install method for each platform.
tools = ["claude-code", "gh", "go", "ripgrep", "uv"]

# Packages the catalog does not have, by the name their package manager uses.
[packages]
homebrew = ["tree", "wget"]
npm = ["@biomejs/biome"]
cargo = ["cargo-nextest"]
uv = ["ruff"]
```

It is TOML, like the catalog, and takes comments. `format` is required. `name` is what the app shows; without it, the app shows the address.

- **No versions.** An entry means "installed, at the version its source gives". Pins stay on the machine, where they are today.
- **No platform sections.** One file serves a Mac and a Windows PC. An entry that cannot exist on a platform, such as a Homebrew package on Windows, goes under "Not for this platform" and does not count as missing.
- **No taps.** `homebrew` takes a formula's short name from `homebrew/core`. A name like `owner/tap/name` makes Homebrew fetch and trust a repository of anyone's. A tool from a tap needs a catalog recipe, as Codiff has.

The core checks each name before a command sees it, because package managers read more than names. npm takes `someone/repo` as a GitHub repository, `./x` as a directory and `https://…` as a file to download, and a name that starts with `-` would be an option. The rule for each source:

| Source | Accepted |
| --- | --- |
| `homebrew` | Lowercase letters, digits, `-`, `_`, `.`, `+`, `@` |
| `npm` | Letters, digits, `-`, `.`, `_`, `~`, with an optional `@scope/` of the same characters, no version |
| `cargo` | Letters, digits, `-`, `_` |
| `uv` | Letters, digits, `-`, `_`, `.`, no version and no extras |

Every name starts with a letter or a digit, and so does the part of an npm name after `@` and after `/`. A name that ends like a file is refused, because the package manager would look for that file: `.rb`, `.json` and `.gz` for Homebrew, `.tgz`, `.tar` and `.gz` for npm, and wheels, archives, `.txt`, `.toml` and `.py` for uv.

One bad entry does not void the list. The app shows it with the reason, and the rest works. The same goes for an id the catalog lacks, a source this version does not know, and an unknown key. A `format` above 1 refuses the file: "This list needs a newer Toolup".

### Where a list comes from

Settings gets a field that takes one of two things:

- **A link.** `https://` only, also after redirects. For a GitHub page of a file (`github.com/…/blob/…`) or a gist page, Toolup reads the raw file behind it. GitHub serves raw files with a cache of five minutes, so an edit can take that long to arrive.
- **A path to a file**, such as `~/dotfiles/toolup.toml`. Toolup reads it at each scan. This also covers private repositories: you clone them, and Toolup needs no token.

A link follows the catalog's schedule: Toolup asks at start and once a day, through the proxy from the settings, and when you press "Check now". A switch turns the first two off. Toolup keeps the last good copy in its data directory and works from it when the link does not answer, with the date of the copy and the error on the page. It refuses a file over 256 KiB or with more than 500 entries.

When no copy can be read, no list is in force. The app then says why and marks nothing. It must not treat a list it cannot read as an empty one, or every tool would show as "Not on the list".

`settings.json` gets `"list": { "source": "", "auto": true }`. A link may carry a secret in its query, so the app shows it without the query. The file is private to the user already.

### Trust

A list cannot hold a command, but installing a package runs code its author wrote: an npm install script, a crate's `build.rs`, a Python build. Someone who can edit the file behind your link can add a package name and wait for you to press "Install". Toolup limits that in four ways:

- A change to the list installs nothing and uninstalls nothing. You start each task.
- The confirmation shows each package with its full command, as today.
- Toolup stores when it first saw each entry. An entry that arrived after you set the link carries "Added to the list on 2026-12-23", on the page and in the confirmation.
- The core installs a package outside the catalog only when the list in force names it. A request for another one is refused.

Toolup does not sign or verify lists. As in RFC 0001, HTTPS proves the host, and you trust whoever can write to that address. The settings page says so next to the field: "Use a link only you, or people you trust, can edit".

### The comparison

A new module in the core, `manifest.rs` (product-design.md calls a list "清单（Manifest）"), takes the list, the catalog and the scan report, and returns one state per entry plus what is left over.

An entry matches an installation like this:

1. A tool id matches the tool from any source. A `ripgrep` from cargo counts, and the page still says that another source is recommended.
2. A package that a catalog recipe names counts as that tool. `homebrew = ["go"]` means the catalog's Go, and Toolup installs it the catalog's way.
3. Any other package matches an installation with the same source and name, also one that the scan counts as a catalog tool. Python names compare as PyPI compares them, `pre_commit` and `pre-commit` alike.

| State | Meaning |
| --- | --- |
| On the list | Installed |
| Missing | Not installed, and Toolup can install it |
| Needs you | Not installed, and Toolup has no method: the tool is unsupported here, or it needs a tool Toolup cannot install, such as Homebrew on a Mac without it, or rustup for a crate on Windows. The page says what to do |
| Not for this platform | The source or the tool does not exist here |
| Unknown | Its package manager did not answer the scan. Toolup must not offer an install on a guess |
| Not understood | A bad name, an id the catalog lacks, or a source this version does not know |

**Homebrew aliases.** `golang` is an alias of `go`: `brew install golang` works, and the next scan reports `go`. Toolup asks `brew info --json=v2` for the listed names that the scan lacks and uses the names in the answer. 40 names in one call took 0.6 seconds. One unknown name fails the whole call, so Toolup then asks name by name and reports the unknown one as not understood.

**Not on the list** holds catalog tools and packages you asked for that no entry matches. Three kinds stay out of it:

- Dependencies. They follow the package that needs them, and the app lists them apart today.
- Tools that something on the list needs. With `gemini-cli` on the list, Node.js shows as "Needed by Gemini CLI". npm packages need Node.js, crates need rustup, Python tools need uv, and formulae need Homebrew.
- Commands of unknown origin. A list cannot name them. They stay in their own section.

### Installing what is missing

The button "Install 6 missing" opens the dialog that "Update all" uses: each tool, its source, each command. A box in front of each entry is new, so you can leave one out. As today, tasks of one source run one after another, and a failed task does not stop the others.

On a new machine, some entries wait for others: npm packages need Node.js first, and their command depends on where Node.js ends up. Toolup confirms only commands it knows, so it works in rounds. The first confirmation has what can run now, including needed tools that the list does not name, marked "Needed by". After the next scan the page offers the rest. When Node.js, rustup and uv go into the first round, the second one covers the packages that need them.

Tasks of different sources run at the same time, so no two tasks of a round install the same tool. Node.js and pnpm both install Vite+ first when it is missing: Node.js goes into the first round and brings Vite+, and pnpm waits for it. A list that names Vite+ gets Vite+ first.

For a package outside the catalog, the core makes a tool with one recipe out of the entry and sends it through the existing install code, so mirrors and the proxy apply:

| Source | Command | Needs |
| --- | --- | --- |
| `homebrew` | `brew install wget` | `homebrew` |
| `npm` | `npm install -g @biomejs/biome` | `node` |
| `cargo` | `cargo install --locked cargo-nextest` | `rustup` |
| `uv` | `uv tool install --managed-python ruff` | `uv` |

`--locked` builds a crate with the dependency versions its author released it with. Updates of crates outside the catalog get it too. `--managed-python` is what Toolup passes for the catalog's uv tools.

### Making the first list

"Make a list from this machine" writes the file for you: installed catalog tools by id, then the packages you asked for by source. You copy it to the clipboard or save it to a path. Toolup does not overwrite a file that exists.

Some things do not fit a list: formulae from a tap, crates built from Git or a folder, linked npm packages. The export names them in comments with the reason, so you see what another machine will lack.

The file has no paths, versions or user names. It can name private packages of your company, and the page tells you to read it before you publish it.

### The interface

- **A "List" view** in the sidebar, once a list is set. It has a card for each group, and the table under the cards shows the selected one: Missing, with the button, Not on the list, On the list, and Other, for the rest of the states, when it has entries. The badge counts what is missing.
- **A mark "Not on the list"** in the Installed and "Outside the catalog" views, and on the page of the tool or package. Uninstall is on that page, as today.
- **A "List" section in Settings**: the address, "Check now", the switch, the time and result of the last check, and the export.

The terminal app gets the same view, from the same code. Without a list, both apps look as they do now.

Chinese texts: 清单, 缺少, 清单外, 清单内. "清单外" and the existing "目录外" (outside the catalog) are different sets: a `wget` you listed is outside the catalog and on the list.

### Compatibility

0.8.0 ignores the `list` setting and keeps it when it saves its own settings. The catalog format does not change. When the catalog gains a tool that your list names as a package, rule 2 of the comparison turns the entry into that tool, and your file keeps working.

### Several machines

A list at a link works on each machine that has Toolup: give the Mac mini the same address, open Toolup there, and it shows what that machine lacks. Managing the Mac mini from the MacBook over SSH gets its own RFC. The comparison takes a report and does not ask where it came from, so that RFC can reuse it.

### Tests

In the core, with fake package managers in a temporary home and a fake web:

- Reading: each kind of bad entry leaves the others, a higher `format`, the size limits, names that npm or uv would read as an address, an option or a version.
- Fetching: the raw file behind GitHub and gist pages, a redirect to `http://`, a link that fails with and without a kept copy, the date an entry was first seen.
- Comparing: each state on each platform, the three matching rules, Homebrew aliases, a source that did not answer, needed tools, and an unreadable list that marks nothing.
- Planning: the command for each source with and without mirrors, `--locked` on the update of a crate outside the catalog, a package the list does not name, and two rounds on a machine without Node.js.
- Exporting: the export read back gives nothing missing and nothing left over, apart from what its comments name.

In CI, on macOS and Linux with a temporary home: install one npm, one cargo and one uv package from a list, scan, and uninstall them. The Homebrew package goes into the runner's own Homebrew.

## Steps

1. The core: read and check a list, compare it, export one. No network and no installs.
2. The core: links, the kept copy, the setting.
3. The core: installs of listed packages, and `--locked` for crates outside the catalog.
4. The interface: Settings, the List view, the marks, the batch install. Both apps.
5. The documents: a page on the list format in the repository, README, and product-design.md (section 8.10, section 10 moves lists out of "v1 leaves out", v1.2 loses the item, decision D20).

Steps 1 to 4 ship together. Proposed version: 0.9.0.

## Out of scope

- Install commands and scripts in a list. A tool that needs one belongs in the catalog, where CI runs each recipe.
- Versions in a list.
- Uninstalling what is not on the list in one go. If picking them one at a time turns out slow, a selection with one confirmation can follow.
- Editing the list in the app, and several lists.
- Reading a `Brewfile`. It is Ruby, and Toolup would have to guess at anything beyond plain entries.
- A list for a project directory. Toolup manages global tools.
- WinGet and Scoop packages outside the catalog. The scan has to list them first; then `[packages]` can take `winget` and `scoop`.
- Checking a team against a shared list (N10).

## References

- [Brew Bundle and Brewfile](https://docs.brew.sh/Brew-Bundle-and-Brewfile), and `brew bundle --help` of Homebrew 7. The evaluation as Ruby is in Homebrew's `bundle/dsl.rb`.
- [`winget export`](https://learn.microsoft.com/windows/package-manager/winget/export) and [`winget import`](https://learn.microsoft.com/windows/package-manager/winget/import)
- [`mise trust`](https://mise.jdx.dev/cli/trust.html) and [paranoid mode](https://mise.jdx.dev/paranoid.html)
- [Klim: Adding Packs](https://nassiharel.github.io/klim-web/docs/guides/adding-packs/)
