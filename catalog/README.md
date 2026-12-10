# Catalog

The tools Toolup knows, one TOML file per tool in `tools/`. Each file names the tool and gives one install method
(a recipe) per platform. `crates/toolup-core` builds these files into the app and checks them: `cargo test -p toolup-core`
fails when a file breaks a rule below.

Beside `tools/`: `catalog.toml` has the catalog's version and the address the apps ask for a newer catalog,
`roots.txt` has the root keys an app trusts for one, and `CHANGELOG.md` says what each version changed.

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
| `format` | `1`. The core skips a file with a higher number and reports that it needs a newer app. |
| `id` | Lowercase letters, digits and `-`. The file name is `<id>.toml`. |
| `category` | `runtimes`, `package-managers`, `vcs`, `ai`, `modern-unix`, `containers`, `cloud`, `databases` or `build`. |
| `bins` | Executable names without `.exe`. |
| `homepage` | An `https://` address. |
| `description` | Both `en` and `zh`. |
| `[version] args` | Optional. The arguments that make the first executable print its version, `["--version"]` by default. |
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

A tool has exactly one `[[recipe]]` for each of `macos`, `linux` and `windows`. One recipe can cover several platforms.

```toml
[[recipe]]
platforms = ["macos", "linux"]
source = "script"
docs = "https://docs.astral.sh/uv/getting-started/installation/"
requires = []                 # optional: ids of tools to install first

[recipe.reason]               # why this method, shown to the user
en = "..."
zh = "..."

[recipe.withdrawn]            # optional: the catalog takes the method back, and this says why
en = "..."
zh = "..."
```

`withdrawn` is for a method that has to stop at once: a script that moved or was taken over, a package that
was removed. Keep the rest of the recipe as it was, so an app still knows which installations the method made. The
app then installs nothing by the recipe, offers no switch to it, and updates no installation it made. It shows
the reason on the tool's page. Uninstalling stays. Publish the fixed recipe in a later version, without
`withdrawn`.

The other fields depend on `source`:

| `source` | Fields |
| --- | --- |
| `script` | `install` and `update`: commands, each a list of arguments. `uninstall`: commands, and `remove`: paths to delete (give one of the two, or both). `uninstall_deletes`: optional, the paths the `uninstall` commands delete. `bin_dirs`: the directories the script puts executables in. |
| `direct` | `repo` (`owner/name` on GitHub), `tag`, `asset`, `[recipe.arch]` with `x64` and `arm64`. Optional: `[recipe.bins]` (executable name to its path inside the archive) and `checksum` (the release file that lists SHA-256 sums). |
| `homebrew`, `winget`, `npm`, `uv` | `package` |
| `scoop` | `package`, optional `bucket` |
| `cargo` | `package`, optional `locked = true` |
| `unsupported` | None. The tool has no install method on these platforms that fits the rules. `docs` points to the official instructions. |

A package manager's recipe has no commands of its own. Toolup runs the package manager's:

| `source` | Install | Update | Uninstall |
| --- | --- | --- | --- |
| `homebrew` | `brew install <package>` | `brew upgrade <package>` | `brew uninstall <package>` |
| `npm` | `npm install -g <package>` | `npm install -g <package>@latest` | `npm uninstall -g <package>` |
| `cargo` | `cargo install <package>` | `cargo install <package>` | `cargo uninstall <package>` |
| `uv` | `uv tool install <package>` | `uv tool upgrade <package>` | `uv tool uninstall <package>` |

`cargo install` takes `--locked` when the recipe says `locked = true`. An update or an uninstall of an npm package
adds `--prefix` with the prefix the package sits in: the npm on PATH may belong to another Node.js. Toolup offers no
update for a crate that cargo built from a Git repository or a folder, and none for a uv tool that was installed
with a version constraint (`uv tool install ruff==0.5.0`).

A switch to the recommended method runs the recipe's install, then the uninstall of the old installation's own
source. With a `script` recipe, `bin_dirs` also says where a switch is not offered: an old installation that has its
command in one of these directories would take the new command with it when its source uninstalls it.

Commands run without a shell unless the list starts one (`["sh", "-c", "..."]`). Paths may start with `~` and may use
`%NAME%` for an environment variable. A command that starts with one of the tool's own executables (`uv self update`)
runs the executable of the installation it acts on, whatever PATH resolves the name to.

Toolup deletes the `remove` paths itself, so they are limited: a path starts with `~` or `%USERPROFILE%` and goes two
or more levels down (`~/.local/bin/uv`, not `~/.local`), or starts with `%LOCALAPPDATA%` or `%APPDATA%` and goes one
or more levels down. No `..`. The app checks again before it deletes. `uninstall_deletes` has no such limit: the app
shows those paths before the user confirms, and the tool's own command does the deleting.

A `direct` recipe uses placeholders: `{version}` and `{arch}` in `tag`, `asset` and the paths of `[recipe.bins]`, plus
`{asset}` in `checksum`. `tag` must contain `{version}`. Without `checksum`, the reference is the digest GitHub reports
for the release file.

The latest version is the tag that the `releases/latest` page of `repo` leads to. `asset` is the name of one release
file: a `.tar.gz` (or `.tgz`) with the executables inside, at the paths `[recipe.bins]` gives, or the executable
itself, and then the recipe has no `[recipe.bins]`. A recipe with another kind of archive stays in the catalog, and
the app says that it needs a newer version. `checksum` names a release file with lines of `<sha256>  <file name>`,
or with the one sum alone. Toolup unpacks files and directories only: an archive with a link in it is not installed.

## Compatibility

An app that meets a `source` or a recipe field it does not know keeps the tool, marks that recipe as needing a newer
app, and goes on reading the other recipes. Adding a source or a field therefore does not need a new `format`. Raise
`format` only when an old app could misread a file.

An app that gets a newer catalog with a file it cannot read (a higher `format`, or a file that is no tool) works
with the file of that name it was built with, and its settings name the file. A tool that is new in that catalog
is missing in that app until the app is updated.

## Versions and publishing

An app takes a catalog newer than its own from the address in `catalog.toml`. The catalog travels as a signed NSH
package, `catalog.nshpkg`: the files of `tools/` are its assets, and `version` in `catalog.toml` is its build
number. An app takes a package only when a root key of `roots.txt` certified the key that signed it, and only when
its version is higher than the one the app has. So every change that is published raises `version` by one and
gets an entry in `CHANGELOG.md`.

The keys are NSH's (`nsh keygen`, `nsh certify`, `nsh revoke`):

- The root key stays offline. Its public key is a line in `roots.txt`, and apps built from then on trust it.
  Several lines let a root key be replaced: add the new one, and drop the old one once no app in use needs it.
- A release key signs the packages. The root certifies it for the catalog's id alone and for a limited time:
  `nsh certify --root root.secret --key release.pub --apps com.example.toolup.catalog --days 90 --out release.cert`.
  A key with that certificate cannot sign an app, and a key certified for the app cannot sign a catalog.
- When a release key leaks, the root signs a revocation list that names it (`nsh revoke --key <id>`), and the list
  goes to the address as `revocations.json`. An app that reads it refuses what the key signed, also the catalog it
  took from that key before. Every list has a higher number than the last one (`--extend` keeps the entries).

To publish:

```sh
cargo run -p toolup-core --example publish_catalog -- release.secret release.cert <out dir>
```

It writes `<out dir>/catalog.nshpkg`, and writes nothing unless every tool file passes the checks, `CHANGELOG.md`
has an entry for the version, the version is higher than that of the package already in `<out dir>`, and an app
that trusts `roots.txt` takes the package. `nsh verify <package> --root root.pub` reads a package the same way.
Then put `catalog.nshpkg` (and `revocations.json`, when there is one) at the address.

Before that, a change goes through review, and its recipes run on the three platforms. The second step has no
automation yet.

The project has no root key and no address yet: `roots.txt` has no key and `url` is empty, so an app works with
the catalog it was built with.
