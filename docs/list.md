# Your own list

Write down the tools you want in a file, and give Toolup its address under Settings, List. Toolup compares the file
with the machine and shows what is missing, what is on the list, and what you or a coding agent installed that is not
on it. Use the same address on each of your machines.

## The file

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

| Key        | Holds                                                                                                     |
| ---------- | --------------------------------------------------------------------------------------------------------- |
| `format`   | Required, and `1`. A higher number is for a newer Toolup, and this one then reads nothing from the file.  |
| `name`     | What the settings call the list. Optional.                                                                |
| `tools`    | Ids of catalog tools: the names of the files in [catalog/tools](../catalog/tools), without `.toml`.        |
| `homebrew` | Formulae of Homebrew's own collection. An alias works: `golang` is `go`. No casks and no taps.            |
| `npm`      | Package names, with their scope if they have one.                                                         |
| `cargo`    | Crates from crates.io that install a command.                                                             |
| `uv`       | Packages from PyPI that install a command.                                                                |

A name stands alone, without a version, an address or a path. Toolup refuses a name its package manager could read as
one of those, such as `someone/repo` or `tool.tgz` for npm. The file holds no install commands: a tool that needs one
belongs in the [catalog](../catalog/README.md).

An entry Toolup cannot use does not spoil the others. The List view shows it under "Other", with the reason. Two more
kinds are there:

- An entry that does not exist on a system, such as a Homebrew formula on Windows. One file serves a Mac and a Windows
  PC.
- An entry that needs a tool you have to install yourself, such as a formula on a Mac without Homebrew.

If the catalog has a tool you list as a package, Toolup treats the entry as that tool. `homebrew = ["go"]` means the
catalog's Go.

A file can have 500 entries and 256 KiB.

## Where to keep it

- **At a link.** Toolup takes `https://` links. For the page of a file on GitHub, or of a gist, it reads the file
  behind the page. GitHub can take five minutes to show an edit. Toolup asks the link at start and once a day, and
  when you press "Check now". A switch turns the first two off. When the link does not answer, Toolup works from the
  last copy it read and says so.
- **In a file on the machine**, by a path such as `~/dotfiles/toolup.toml`. Toolup reads it at each scan. Use this for
  a private repository: clone it, and give Toolup the path.

Use a link that only you, or people you trust, can edit. A list cannot hold a command, but each package runs code of
its author when it installs, and whoever edits your list can put a package on it. Toolup installs nothing by itself:
you confirm each command. An entry that came after you set the link carries the date it arrived.

When Toolup can read neither the link nor a copy, it says why, and marks nothing as missing or not on the list.

## Make a first one

Settings, List, "Make a list from this machine" writes a list of what you have: the catalog's tools, then the packages
you asked for. Copy it, or save it to a path. Toolup does not write over a file that exists. What a list cannot name,
such as a formula from a tap or a crate built from a folder, is in the comments at the end.

Read the file before you publish it: it can name private packages of your company.

Toolup does not change your list after that. Edit it in your editor or on GitHub.

## What Toolup does with it

- **Install missing** asks once for everything that can install now, with each command. Untick what you do not want.
  A package waits for its package manager: on a new Mac, Node.js installs first, and the list then offers the npm
  packages.
- **Not on the list** has the catalog's tools and the packages you asked for that no entry names. Uninstall them one at
  a time from their page. Dependencies are not in it, and neither are tools that something on the list needs: an npm
  package needs Node.js.
- Installed and Outside catalog mark the same tools.
- Toolup installs a package outside the catalog only while your list names it.
