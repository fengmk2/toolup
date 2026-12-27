# Catalog

The tools Toolup knows, one TOML file per tool in `tools/`. Each file names the tool and gives its install methods
(recipes) for each platform: one for most tools, two for Node.js, pnpm and Bun. `crates/toolup-core` builds these files into the app and checks them: `cargo test -p toolup-core`
fails when a file breaks a rule below.

Beside `tools/`: `catalog.toml` names the npm package the apps take a newer catalog from, and says whether the
package is on npm yet.

The rules for choosing a recipe are in section 7.1 of [product-design.md](../product-design.md). In short: the method
the tool's own documentation recommends, and among several the one that needs no administrator rights and the fewest
prerequisites. Check the official documentation before you write or change a recipe, and put its address in `docs`.

## A tool

```toml
format = 1
id = "ripgrep"                # the file is tools/ripgrep.toml
name = "ripgrep"
homepage = "https://github.com/BurntSushi/ripgrep"
category = "modern-unix"
bins = ["rg"]                 # the first executable identifies the tool on PATH

[description]
en = "Line-oriented search tool that respects .gitignore"
zh = "按行搜索的工具，默认遵守 .gitignore"
```

| Field | Rule |
| --- | --- |
| `format` | `1`, or `2` for a file with several recipes for one platform. The core skips a file with a higher number and reports that it needs a newer app. Toolup 0.4.0 reads format 1 only. |
| `id` | Lowercase letters, digits and `-`. The file name is `<id>.toml`. |
| `category` | `runtimes`, `package-managers`, `vcs`, `ai`, `modern-unix`, `containers`, `cloud`, `databases` or `build`. |
| `bins` | Executable names without `.exe`. |
| `homepage` | An `https://` address. |
| `description` | Both `en` and `zh`. |
| `[version] args` | Optional. The arguments that make the first executable print its version, `["--version"]` by default. |
| `terminal` | Optional. `true` when the first executable, run without arguments, is a session the user works in, as `claude` is. The macOS app then runs it in the terminal window it opens. Leave it out for a command that needs arguments: the window then shows it at the prompt, not run. Toolup 0.9.1 and earlier ignore it. |
| `[latest]` | Where the tool's maker publishes the latest stable version. See below. |

## The latest version

The update check needs nothing from the catalog for a package manager's packages. Homebrew says which formulae it
can upgrade. A package from npm, cargo or uv is compared with the registry that package manager installs from: the
`latest` tag on the npm registry, the newest release in the crates.io index that is neither yanked nor a pre-release,
the version PyPI shows. With the mirror of a registry on in the user's settings, the update check asks the mirror,
because an update would install from it. For a tool with a `script` recipe, the update check reads the version from
the place `[latest]` names, so such a tool needs the table. A `[latest]` page is read where the catalog says, on
npm's own registry too: the script it belongs to downloads from the maker. Give one of these:

```toml
[latest]                      # the latest release of a GitHub repository
github = "astral-sh/uv"
tag = "{version}"             # how a release tag spells the version, for example "v{version}"

[latest]                      # the `latest` tag of a package on the npm registry
npm = "pnpm"

[latest]                      # a page of the maker's, over https
url = "https://static.rust-lang.org/rustup/release-stable.toml"
after = "version = '"         # optional: the version is the first one after this text
```

## Recipes

A tool has at least one `[[recipe]]` for each of `macos`, `linux` and `windows`. One recipe can cover several platforms.
Several recipes for one platform need `format = 2`. The first is the recommended method, and the app offers the others
for the user to pick from when it installs the tool. Give a second method only when the tool's documentation names
two that fit the rules and neither suits every user, as for Node.js, pnpm and Bun through Vite+ or another method
(decision D18 in [product-design.md](../product-design.md)).

```toml
[[recipe]]
platforms = ["macos", "linux"]
source = "script"
docs = "https://docs.astral.sh/uv/getting-started/installation/"
requires = []                 # optional: ids of tools to install first
takes_over = false            # optional: see below

[recipe.reason]               # why this method, shown to the user
en = "..."
zh = "..."

[recipe.withdrawn]            # optional: the catalog takes the method back, and this says why
en = "..."
zh = "..."
```

`takes_over = true` makes the recipe the only method once a tool in `requires` is installed, from any source. An
installation by one of the other methods then counts as from another source, and the app offers the switch. Such a
recipe comes first among the recipes for its platforms. Node.js, pnpm and Bun through Vite+ take over once Vite+ is
installed. Under `VP_ENV_FORBIDDEN=1`, where `vp env` installs nothing, the app leaves out the `vite-plus` recipes.
The app also leaves out a withdrawn, unsupported or unavailable recipe while the platform has another method.

`withdrawn` is for a method that has to stop at once: a script that moved or was taken over, a package that
was removed. Keep the rest of the recipe as it was, so an app still knows which installations the method made. The
app then installs nothing by the recipe, offers no switch to it, and updates no installation it made. It shows
the reason on the tool's page. Uninstalling stays. Publish the fixed recipe in a later version, without
`withdrawn`.

The other fields depend on `source`:

| `source` | Fields |
| --- | --- |
| `script` | `install` and `update`: commands, each a list of arguments. `uninstall`: commands, and `remove`: paths to delete (give one of the two, or both). `uninstall_deletes`: optional, the paths the `uninstall` commands delete. `bin_dirs`: the directories the script puts executables in. Leave out `install` for a tool the user installs by hand and Toolup only updates: Homebrew, whose installer asks for an administrator password. Such a recipe needs no `uninstall` or `remove`, and Toolup 0.1.0 skips it. Do not write `install = []`: 0.1.0 would run the empty install. |
| `direct` | `repo` (`owner/name` on GitHub), `tag`, `asset`, `[recipe.arch]` with `x64` and `arm64`. Optional: `[recipe.bins]` (executable name to its path inside the archive) and `checksum` (the release file that lists SHA-256 sums). |
| `homebrew` | `package`, optional `cask = true` for a cask. The name of a package from another tap is `owner/tap/name`. Toolup 0.7.0 and earlier do not know `cask`, and list the tool as needing a newer Toolup. |
| `winget`, `npm`, `uv` | `package` |
| `scoop` | `package`, optional `bucket` |
| `cargo` | `package`, optional `locked = true` |
| `unsupported` | None. The tool runs on these platforms, but Toolup has no install method there that fits the rules. The app lists the tool among the tools to install as not supported yet, and `docs` points to the official instructions. |
| `vite-plus` | `component`: `node`, `npm`, `pnpm`, `yarn` or `bun`. `requires` names `vite-plus`. An app that does not know the component marks the recipe as needing a newer app. Toolup 0.4.0 does not know this source. |
| `unavailable` | None. The tool does not run on these platforms, such as Homebrew on Windows. The app leaves it out of the tools to install. `docs` points to the official instructions. Toolup 0.2.0 and earlier do not know this source, and list the tool as needing a newer Toolup. |

A package manager's recipe has no commands of its own. Toolup runs the package manager's:

| `source` | Install | Update | Uninstall |
| --- | --- | --- | --- |
| `homebrew` | `brew install <package>` | `brew upgrade <package>` | `brew uninstall <package>` |
| `homebrew`, a cask | `brew install --cask <package>` | `brew upgrade --cask <name>` | `brew uninstall --cask <name>` |
| `npm` | `npm install -g <package>` | `npm install -g <package>@latest` | `npm uninstall -g <package>` |
| `cargo` | `cargo install <package>` | `cargo install <package>` | `cargo uninstall <package>` |
| `uv` | `uv tool install --managed-python <package>` | `uv tool upgrade --managed-python --python 3 <package>` | `uv tool uninstall <package>` |
| `vite-plus` | `vp env on <component>`, then `vp env install lts` (the component for a package manager: `vp env install pnpm`). For npm, then `vp env default npm@latest` | `vp env install lts` (`vp env install pnpm`) | None: Vite+ keeps it |

Without Vite+, the install of a `vite-plus` recipe installs Vite+ first by its own recipe, and runs the `vp` that
recipe puts in place. Without a default, Vite+'s `npm` runs the npm that comes with its Node.js, so the install of npm
sets the default `latest`. Toolup never runs a Vite+ shim (`node`, `npm`, `pnpm`) to learn a version, because a shim
downloads the version it runs first when it is missing. It asks `vp env current --json` (`vp env current pnpm --json`
for a package manager) from the home directory instead, and counts that version as installed once Vite+ has
downloaded it. A version the user set as Vite+'s default (`vp env default 24.24.0`), which `vp env list --json`
marks, is held: the update check skips it.

Use a cask only for a tool with a command, and only when the project publishes no formula: the scan knows a cask by
the command its receipt says it links into Homebrew's `bin`. The install names a cask of another tap in full, and
Homebrew 7 then trusts that cask alone. `<name>` is the last part, the name Homebrew keeps it under. An app from a
cask may update itself, so Toolup takes the version its command prints, and offers an update only when Homebrew has
a newer one. An upgrade of a running app quits it and opens it again.

`cargo install` takes `--locked` when the recipe says `locked = true`. An update or an uninstall of an npm package
adds `--prefix` with the prefix the package sits in: the npm on PATH may belong to another Node.js. Toolup offers no
update for a crate that cargo built from a Git repository or a folder, and none for a uv tool that was installed
with a version constraint (`uv tool install ruff==0.5.0`). A uv tool runs on a Python that uv manages: without
`--managed-python` uv takes the system's Python, and macOS's own 3.9 is too old for current tools. An upgrade keeps
the environment's Python, so `--python 3` moves an environment built on the system's Python to the managed one.

A switch to the recommended method runs the recipe's install, then the uninstall of the old installation's own
source. With a `script` recipe, `bin_dirs` also says where a switch is not offered: an old installation that has its
command in one of these directories would take the new command with it when its source uninstalls it.

Commands run without a shell unless the list starts one (`["sh", "-c", "..."]`). Paths may start with `~` and may use
`%NAME%` for an environment variable. Without `HOMEBREW_PREFIX`, which a window started from the Dock does not have,
`%HOMEBREW_PREFIX%` is the prefix Homebrew's installer picks: `/opt/homebrew` on Apple silicon, `/usr/local` on an
Intel Mac, `/home/linuxbrew/.linuxbrew` on Linux. A command that starts with one of the tool's own executables (`uv self update`)
runs the executable of the installation it acts on, whatever PATH resolves the name to.

Toolup deletes the `remove` paths itself, so they are limited: a path starts with `~` or `%USERPROFILE%` and goes two
or more levels down (`~/.local/bin/uv`, not `~/.local`), or starts with `%LOCALAPPDATA%` or `%APPDATA%` and goes one
or more levels down. No `..`. The app checks again before it deletes. `uninstall_deletes` has no such limit: the app
shows those paths before the user confirms, and the tool's own command does the deleting.

A `direct` recipe uses placeholders: `{version}` and `{arch}` in `tag`, `asset` and the paths of `[recipe.bins]`, plus
`{asset}` in `checksum`. `tag` must contain `{version}`. Without `checksum`, the reference is the digest GitHub reports
for the release file.

The latest version is the tag that the `releases/latest` page of `repo` leads to. `asset` is the name of one release
file: a `.tar.gz` (or `.tgz`) or a `.zip` with the executables inside, at the paths `[recipe.bins]` gives, or the
executable itself, and then the recipe has no `[recipe.bins]`. A recipe with another kind of archive stays in the
catalog, and the app says that it needs a newer version. Toolup reads `.zip` from 0.6.0: an older app says the same
of a recipe with one. `checksum` names a release file with lines of `<sha256>  <file name>`,
or with the one sum alone. Toolup unpacks files and directories only: an archive with a link in it is not installed.

## Compatibility

An app that meets a `source` or a recipe field it does not know keeps the tool, marks that recipe as needing a newer
app, and goes on reading the other recipes. Adding a source or a field therefore does not need a new `format`. Raise
`format` only when an old app could misread a file. Format 2 is such a case: Toolup 0.4.0 would take the first of
several recipes for a platform and ignore the rest, so it keeps its built-in `node.toml` and `pnpm.toml` instead.

An app that gets a newer catalog with a file it cannot read (a higher `format`, or a file that is no tool) works
with the file of that name it was built with, and its settings name the file. A tool that is new in that catalog
is missing in that app until the app is updated.

## Versions and publishing

An app takes a catalog newer than its own from the npm package that `catalog.toml` names, `toolup-catalog`. The
package holds the files of `tools/`, a `CHANGELOG.md` with one line per commit that changed them, a README and
the license. It has no script and no dependency: the app reads it, and nobody installs it.

A catalog's version is the minute of its publication in UTC, written `year.monthday.hourminute` without leading
zeros: the catalog published on 2026-12-11 at 09:30 is `2026.1211.930`. The publish tool takes the time of its
run, so nobody writes a version. The catalog built into an app has the time of the last commit that changed a
tool file. A build with uncommitted changes to a tool file takes its build time, and a build from a source tree
without git takes 0.

How an app takes a catalog:

- It asks npm's registry (`registry.npmjs.org`) for the `latest` version of the package and the SHA-512 of its
  file (`dist.integrity`).
- It goes on only with a version higher than the catalog it has. It refuses a version older than one it took
  before, and one dated more than a day after now.
- It downloads the file and takes it when its SHA-512 is the one the registry gave. It keeps the file and
  compares the hash again at every start.
- With the npm mirror of the settings on, it downloads the file from the mirror first, and npm's registry still
  names the version and the hash. While npm's registry gives no answer, the mirror's answer counts. The next
  time npm's registry answers, the app keeps such a catalog when npm's registry names the same version and
  hash, and drops it otherwise.
- With `catalog.url` in `settings.json`, it asks that npm registry alone and trusts its answers.

The project signs nothing and holds no key. Whoever can publish `toolup-catalog` decides which commands the apps
show their users, so the npm account has two-factor authentication, the package takes no token, and the one
workflow that publishes runs in a GitHub environment that takes `main` alone.

### Publishing

A person publishes: a merge to `main` publishes nothing. Start the workflow
[catalog-publish.yml](../.github/workflows/catalog-publish.yml) on the repository's Actions page ("Run
workflow"), or with:

```sh
gh workflow run catalog-publish.yml                    # publish what main has
gh workflow run catalog-publish.yml -f dry-run=true    # build the package and list the changes, publish nothing
```

The run checks out `main`, fetches the package npm has, and runs the publish tool. The tool writes no package
unless every tool file passes the checks and is committed, the version is higher than the published one, and
the app's own code reads every tool file back from the package. With the tool files as npm has them, the run
publishes nothing and succeeds. The run's summary lists the tool files that were added, changed and removed.
npm hands a version out a few minutes after it takes it in, and until then `latest` names the version before.
The run waits until `latest` is the new version, up to 30 minutes, and then asks npmmirror to copy the package.
When npm still holds the version back after 30 minutes, the run asks anyway and leaves a warning: npmmirror may
copy the version before, and copies the new one by itself later. A refusal from npmmirror is a warning too.

The workflow holds no secret. npm takes the publication because the package's settings name this repository,
the workflow's file and the environment `catalog` as its trusted publisher.

The tool also runs on a developer's machine. It writes the package to a directory and publishes nothing:

```sh
cargo run -p toolup-core --example publish_catalog -- <out dir> [<published dir>]
```

`<published dir>` is the package npm has, unpacked (`npm pack toolup-catalog`, then `tar -xzf` of the file gives
the directory `package`). Without it the tool makes a first publication.

The package's `CHANGELOG.md` has the subject line of every commit that changed a file of `tools/`. The package
is public: write those subjects for the users of the apps.

Before a publication, a change goes through review, and its recipes run on the three platforms. The second step
has no automation yet.

### The first publication

The owner of the npm account took these steps on 2026-12-11, and `catalog.toml` has `published = true` since.
They stay here for a package under another name.

npm sets a trusted publisher on a package that exists, and a new trusted publisher expires unless it publishes
within 2 days. The workflow publishes nothing while npm has the same tool files, so the first version on npm
holds the name and has no tool file. An app takes no catalog from it, and the workflow's first run publishes
every tool file. The owner of the npm account takes these steps once:

1. On GitHub, make the environment `catalog` in the repository's settings, with `main` as its only deployment
   branch.
2. Publish the version that holds the name: a directory with `package.json` (the name, a version in the
   catalog's form, a description and the license), `README.md` and `LICENSE`, then `npm publish <dir>`.
3. With the workflow on `main`, add the trusted publisher. npm does not check these values when it saves them:

   ```sh
   npm trust github toolup-catalog --file catalog-publish.yml --repo fengmk2/toolup --env catalog --allow-publish
   ```

4. Require two-factor authentication and disallow tokens: `npm access set mfa=publish toolup-catalog`. The
   workflow still publishes: npm gives it a token of its own for each run.
5. Within 2 days of step 3, start the workflow. It publishes the catalog of `main`, and the run shows that npm
   takes the workflow's publication.
6. Set `published = true` in `catalog.toml`. Apps built from then on ask the registry.

Keep the order of steps 2 and 6. An app that asks for a package name nobody owns takes the catalog of whoever
publishes under that name first.

What npm did on 2026-12-11: at the first `npm publish` of the new name it showed a version `0.0.0-stage`
("Temporary package placeholder for staged publishing") as `latest`, and a minute and a half later the version
that holds the name, `2026.1211.209`. Nobody approved anything. `0.0.0-stage` stays in the list of versions.
The workflow published `2026.1211.218` with the 14 tool files, and npm records "GitHub Actions" with the
trusted publisher's id as the one who published it.
