# Catalog

The tools Toolup knows, one TOML file per tool in `tools/`. Each file names the tool and gives one install method
(a recipe) per platform. `crates/toolup-core` builds these files into the app and checks them: `cargo test -p toolup-core`
fails when a file breaks a rule below.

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
```

The other fields depend on `source`:

| `source` | Fields |
| --- | --- |
| `script` | `install` and `update`: commands, each a list of arguments. `uninstall`: commands, and `remove`: paths to delete (give one of the two, or both). `bin_dirs`: the directories the script puts executables in. |
| `direct` | `repo` (`owner/name` on GitHub), `tag`, `asset`, `[recipe.arch]` with `x64` and `arm64`. Optional: `[recipe.bins]` (executable name to its path inside the archive) and `checksum` (the release file that lists SHA-256 sums). |
| `homebrew`, `winget`, `npm`, `uv` | `package` |
| `scoop` | `package`, optional `bucket` |
| `cargo` | `package`, optional `locked = true` |
| `unsupported` | None. The tool has no install method on these platforms that fits the rules. `docs` points to the official instructions. |

Commands run without a shell unless the list starts one (`["sh", "-c", "..."]`). Paths may start with `~` and may use
`%NAME%` for an environment variable.

A `direct` recipe uses placeholders: `{version}` and `{arch}` in `tag`, `asset` and the paths of `[recipe.bins]`, plus
`{asset}` in `checksum`. `tag` must contain `{version}`. Without `checksum`, the reference is the digest GitHub reports
for the release file.

## Compatibility

An app that meets a `source` or a recipe field it does not know keeps the tool, marks that recipe as needing a newer
app, and goes on reading the other recipes. Adding a source or a field therefore does not need a new `format`. Raise
`format` only when an old app could misread a file.
