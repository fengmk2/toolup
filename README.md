# Toolup

[![CI](https://github.com/fengmk2/toolup/actions/workflows/ci.yml/badge.svg)](https://github.com/fengmk2/toolup/actions/workflows/ci.yml)
[![catalog on npm](https://img.shields.io/npm/v/toolup-catalog?label=catalog)](https://www.npmjs.com/package/toolup-catalog)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Toolup installs, updates and removes developer command-line tools, from a desktop app or a terminal app. For each
tool and platform it keeps one official install method, so you don't choose between Homebrew, npm, cargo, uv and
install scripts yourself. It is built with [NSH](https://github.com/longbridge/nsh) and a Rust core.

> [!NOTE]
> Toolup is in development. [0.10.1](https://github.com/fengmk2/toolup/releases/tag/v0.10.1), the latest release, has
> the desktop app and the terminal app, unsigned, and the desktop app updates itself from signed releases. It runs on
> macOS as a window and in a terminal. On Linux and Windows the app has installed, updated and uninstalled tools on
> GitHub's runners. We have not tried it there on a computer someone works on: Linux and Windows are previews.
> [docs/status.md](docs/status.md) lists what has been checked and where.

## Features

- Scans the machine and lists every installation of each tool, with its source and path, and marks the ones that
  came from another source than the recommended one.
- Checks for updates against Homebrew, the npm registry, crates.io, PyPI, or the release page of a tool an
  official script installed.
- Installs, updates and uninstalls through Homebrew, npm, cargo, uv, official install scripts, and official
  release binaries that Toolup downloads itself, checks against the published SHA-256 and links into
  `~/.local/bin`.
- Shows every command a task will run and every path it will delete before the task starts.
- Moves a tool to its recommended source: it installs the new one, checks that it prints its version, then
  uninstalls the old one.
- Lists what else Homebrew, npm, cargo and uv installed, the newest first, and updates or uninstalls it. It also shows
  the dependencies that came along and the commands on PATH that no package manager has a record of.
- Compares the machine with a list of your own, a file on disk or at a link: it installs what is missing in one go, and
  marks what is not on the list, such as a tool a coding agent installed. [docs/list.md](docs/list.md) has the format.
- Finds tools installed more than once, and commands on PATH that run an older version than another installation.
- Keeps a history of tasks, and lets you pin an installation or skip one version. A failed task copies a report
  to paste to a coding agent: the commands, the end of their output, the machine and the settings.
- Sends every task and its own downloads through one proxy, and has a preset of mirrors in China (npmmirror, TUNA,
  RsProxy) that it passes to each command without writing them into a package manager's configuration.
- Takes catalog updates from npm, so a broken recipe is fixed without a new app.

## Supported tools

The catalog has 21 tools. Each row names the install method Toolup uses on each platform. Where a row names two,
the first is the recommended one, and the app asks which one to use ³.

| Tool        | macOS                   | Linux                   | Windows                 |
| ----------- | ----------------------- | ----------------------- | ----------------------- |
| bacon       | cargo                   | cargo                   | cargo                   |
| bat         | Homebrew                | release binary          | WinGet                  |
| Bun         | Vite+ or install script | Vite+ or install script | Vite+ or install script |
| Claude Code | install script          | install script          | install script          |
| Codiff      | Homebrew ⁴              | not managed ¹           | not managed ¹           |
| fd          | Homebrew                | release binary          | WinGet                  |
| Gemini CLI  | npm                     | npm                     | npm                     |
| GitHub CLI  | Homebrew                | release binary          | WinGet                  |
| Git         | Homebrew                | not managed ¹           | WinGet                  |
| Go          | Homebrew                | Homebrew                | not managed ¹           |
| Homebrew    | update only ²           | update only ²           | not managed ¹           |
| jq          | Homebrew                | release binary          | WinGet                  |
| Node.js     | Vite+ or Homebrew       | Vite+ or Homebrew       | Vite+                   |
| npm         | Vite+                   | Vite+                   | Vite+                   |
| pnpm        | Vite+ or install script | Vite+ or install script | Vite+ or install script |
| pre-commit  | uv                      | uv                      | uv                      |
| ripgrep     | Homebrew                | release binary          | WinGet                  |
| rustup      | install script          | install script          | not managed ¹           |
| uv          | install script          | install script          | install script          |
| Vite+       | install script          | install script          | install script          |
| Yarn        | Vite+                   | Vite+                   | Vite+                   |

¹ The scan finds the tool, and the app points to the official instructions.
² You install Homebrew with the command on brew.sh, which asks for an administrator password. Toolup checks for
  Homebrew's releases and updates it with `brew update`.
³ Vite+ (`vp env`) installs Node.js and the package managers, and Toolup installs Vite+ first when it is missing.
  With Vite+ on the machine, Vite+ is the only method. The npm that comes with a Node.js, and Corepack's `yarn`
  and `pnpm`, stay with that Node.js: Toolup shows them and leaves them alone.
⁴ A cask from the project's own tap, for Macs with Apple silicon. It installs the app and links its `codiff` command.

A Homebrew recipe needs Homebrew: on a Mac without it, the app asks you to install Homebrew from brew.sh first.
On Windows, Toolup asks WinGet for the installer that installs for the current user, so an install needs no
administrator rights. Toolup reads what WinGet installed, and its updates, through WinGet's COM interface.

To add a tool or change a recipe, see [catalog/README.md](catalog/README.md).

## Install

From 0.6.0, an install script installs the terminal app for your user, with no administrator rights. On macOS and
Linux it goes into `~/.local/share/toolup/self`, linked from `~/.local/bin/toolup`:

```bash
curl -fsSL https://github.com/fengmk2/toolup/releases/latest/download/install.sh | sh
```

Add `-s -- --app` after `sh` to install the desktop app too: into `~/Applications` on macOS, and with a menu entry
on Linux. On Windows, in PowerShell, the script puts the terminal app in `%LOCALAPPDATA%\toolup\self` and that
directory in the Path of your account:

```powershell
irm https://github.com/fengmk2/toolup/releases/latest/download/install.ps1 | iex
```

Both check the download against the release's `SHA256SUMS`. Run the script again to update. `TOOLUP_VERSION=0.6.0`
installs that version.

Or download the desktop app for your system from the [latest release](https://github.com/fengmk2/toolup/releases/latest):

| System                         | File                                                                                         |
| ------------------------------ | -------------------------------------------------------------------------------------------- |
| macOS, Apple silicon and Intel | `Toolup-<version>-macos-universal.zip`: unzip it and move `Toolup.app` to Applications       |
| Linux x86_64 and aarch64       | `Toolup-<version>-linux-<arch>.tar.gz`: unpack it and run the `Toolup` executable inside      |
| Windows x86_64                 | `Toolup-<version>-windows-x86_64-setup.exe`, which needs no administrator rights, or the zip |

The Linux app needs GTK 4.14 or newer: Ubuntu 24.04, Debian 13, Fedora 40 or later.

From 0.4.0-rc.3, each release also has the terminal app, `toolup-tui-<version>-<system>-<arch>.tar.gz`, for macOS
(aarch64 and x86_64) and Linux (x86_64 and aarch64). Unpack it and run `toolup`, with the `nsh` folder beside it. The
Linux build needs glibc 2.17 or newer, so it runs on CentOS 7 and later. From 0.5.0, Windows x86_64 has it too, as
`toolup-tui-<version>-windows-x86_64.zip`: unzip it and run `Toolup\toolup.exe` in a terminal. From 0.6.0, Linux
also has `toolup-tui-musl-<version>-linux-<arch>.tar.gz`, linked statically with musl, which runs on Alpine.

The files are not signed. macOS stops the app the first time you open it: open System Settings, Privacy & Security,
and click "Open Anyway", or run `xattr -dr com.apple.quarantine /Applications/Toolup.app`. Windows SmartScreen stops
the installer: click "More info", then "Run anyway". `SHA256SUMS` in the release holds each file's SHA-256, and
`gh attestation verify <file> --repo fengmk2/toolup` checks that the Release workflow built a file.

0.2.0 and earlier do not update themselves: download a new release the same way. Later versions look for one at start
and once a day, and install only an update signed with the key of Toolup's releases. The terminal app does not update
itself: Homebrew, Scoop or the install script updates it, and its settings name the command.

### Homebrew

From 0.4.0, the repository is also a Homebrew tap with both apps, on macOS and Linux:

```bash
brew tap fengmk2/toolup https://github.com/fengmk2/toolup
```

```bash
brew trust fengmk2/toolup
```

```bash
brew install toolup
```

```bash
brew install --cask toolup
```

The first command needs the URL because the repository's name does not start with `homebrew-`. Homebrew 7 loads
formulae and casks only from taps you trust, hence the second. `brew install toolup` installs the terminal app as
`toolup`, and `brew upgrade` updates it. `--cask` installs the desktop app on macOS, which updates itself. The cask
removes the quarantine attribute after install, so macOS does not stop the unsigned app the first time it opens.

### Scoop

From 0.6.0, the repository is also a Scoop bucket for Windows:

```powershell
scoop bucket add toolup https://github.com/fengmk2/toolup
```

```powershell
scoop install toolup
```

```powershell
scoop install toolup-app
```

`toolup` is the terminal app, and `toolup-app` the desktop app, with a shortcut in the Start menu. `scoop update`
updates both: the desktop app from Scoop does not update itself.

## Build from source

To build and run Toolup yourself, you need [Rust](https://rustup.rs) and NSH 0.11.0:

```bash
curl -fsSL https://nsh.dev/install.sh | NSH_VERSION=v0.11.0 sh
```

On Windows, in PowerShell:

```powershell
$env:NSH_VERSION = "v0.11.0"; irm https://nsh.dev/install.ps1 | iex
```

Then, from a clone of this repository:

```bash
cd app
nsh run                  # the desktop app
nsh run --target tui     # the terminal app
```

## Usage

The app scans the machine at start. Its views:

- **Installed**: the catalog's tools on this machine, with version and source. Select one to see each installation's
  path and to update, uninstall or move it. On macOS the desktop app also opens it: Codiff as its app, Claude Code and
  Gemini CLI in a new terminal window, in your home directory.
- **Updates**: installations with a newer version. "Update all" leaves out pinned and skipped ones.
- **Other source**: installations that came from another source than the recommended one.
- **Diagnostics**: tools installed more than once, and commands on PATH that run an older version.
- **Not installed**: catalog tools this machine does not have.
- **Outside catalog**: what is installed beside the catalog's tools, the newest first. **Packages** you installed
  through Homebrew, npm, cargo or uv, to update or uninstall. **Dependencies** that came with them, and what needs
  each. **Unknown origin**: commands no package manager has a record of, with their paths. Toolup does not run or
  delete those.
- **Tasks**: running and finished tasks, with everything they printed. A failed task can run again.
- **Settings**: proxy, mirrors, the PATH line for `~/.local/bin`, and catalog updates.

The terminal app has the same views as a row of tabs.

## Configuration

Toolup keeps its data in `~/.local/share/toolup` (`%LOCALAPPDATA%\toolup` on Windows):

| Path                | What it holds                                                                                |
| ------------------- | -------------------------------------------------------------------------------------------- |
| `settings.json`     | The proxy, the mirrors, the answer about PATH, and whether the app looks for a newer catalog |
| `history/`          | One JSON file per finished task                                                              |
| `update-rules.json` | Pins and skips                                                                               |
| `tools/`            | Official binaries Toolup installed, with a `receipt.json` per tool                           |
| `catalog/`          | The newest catalog taken from npm, and the record of the last look                           |
| `open/`             | The scripts that open a tool in a terminal window, on macOS                                  |

`settings.json` keeps the proxy as typed, with its password if it has one. On macOS and Linux only you can read
the file. Set `catalog.url` in it to take catalog updates from your own npm registry instead of npm's.

## The catalog

Each tool is a TOML file in [catalog/tools](catalog/tools): where its homepage is, how to find its latest version,
and one recipe per platform with the reason for that choice. The app has the catalog built in, and takes a newer
one from the npm package [`toolup-catalog`](https://www.npmjs.com/package/toolup-catalog). It checks the download
against the SHA-512 npm's registry gives, and never takes a version older than one it has.

A maintainer publishes the catalog by starting a GitHub Actions workflow. [catalog/README.md](catalog/README.md)
describes the file format, the rules for choosing a recipe, and how publishing works.
[RFC 0001](rfcs/0001-catalog-publish-to-npm.md) has the design of the delivery.

## Development

The core:

```bash
cargo test -p toolup-core                            # catalog checks, and scans and tasks on a machine built in a temp dir
cargo run -p toolup-core --example scan              # scan this machine and print the table (--json for the report)
cargo run -p toolup-core --example scan -- --check   # also check for updates, and print what each update would run
```

The tests install nothing and stay off the network: `brew`, `sh` and the tools are shell scripts in a temporary
directory, the release files of official binaries are made in the test, and one test downloads from a server it
starts on this machine. `--check` runs `brew outdated` and reads the pages the catalog names, and changes nothing.

The app, in `app/`:

```bash
nsh check                                  # type check
nsh test                                   # the interface tests, headless
nsh test machine.test.tsx --target tui     # the real scan on the terminal host (--target macos for a window)
```

`App.test.tsx` puts stand-ins in place of the core: a fixed scan report, a fixed update check, tasks that only
record what the app asked for, and settings and a registry that live in the test. `machine.test.tsx` uses the real
core to scan, check for updates and ask npm for a newer catalog. It starts no task and sets no rule, so it is the
file to run with `--target`. It writes the catalog it takes to your data directory, as the app does.

The app's icon is `app/icon.svg`, a tile on the grid of macOS app icons. After editing it, run `scripts/icon.sh` to
redraw `app/icon.png`, 1024 by 1024, which `nsh.json` names and every package takes its icon from. The script draws
with headless Chrome.

On macOS 26 and later the app shows `app/icon.icon` instead, an Icon Composer document (open it in Icon Composer,
which comes with Xcode): a black fill and the prompt and cursor as two glass layers, whose dark, clear and tinted
looks the system draws. NSH packages only the PNG, so after `nsh package . --target macos -o <out>` run
`scripts/macos-icon.sh <out>`: it compiles the document into the bundle's `Assets.car` with Xcode 26's `actool`,
names it in `Info.plist`, signs the bundle again as NSH did, and writes the update archive again. Keep the two
icons alike when changing either.

### CI

- [ci.yml](.github/workflows/ci.yml) runs on pushes to `main` and on pull requests that change the core, the
  catalog or the app: `cargo fmt --check`, Clippy, the core's tests and the `scan` example on macOS (arm64), Linux
  (x64 and arm64) and Windows (x64), then `nsh check`, `nsh test` and the real scan in the terminal app. On Windows
  cargo runs the unit tests and the tests of the catalog's delivery: the tests that build a machine out of
  shell scripts need macOS or Linux. A test
  reads every tool file the way the app does, so a TOML syntax error, a misspelt or missing field, or a tool with
  no recipe for a platform fails CI with the file's name. The Rust and NSH versions are pinned at the top of the
  workflow (`RUST_TOOLCHAIN`, `NSH_VERSION`): raise them there by hand. The macOS jobs run on pull requests and on a
  run started by hand, and pushes to `main` skip them: a macOS minute counts as ten of the account's Actions minutes.
- [recipes.yml](.github/workflows/recipes.yml) runs every recipe of the catalog for real, each on a runner of its
  own: macOS (arm64), Linux (x64 and arm64) and Windows (x64). Through
  [examples/recipes.rs](crates/toolup-core/examples/recipes.rs) it installs the tools the recipe requires, then the
  tool, finds it in the scan, asks for its latest version, updates it and uninstalls it, the way the app's tasks do.
  On macOS and Linux each run gets an empty home directory and the system's PATH, as the windowed app has when
  started from the Dock; on Windows it runs in the runner's account. It runs every day, on pushes to `main` that
  change the catalog, and by hand for the recipes you name (`jq@homebrew uv@script`). A recipe that requires a tool
  you install by hand, such as Homebrew, is skipped on a runner without it.
- [package.yml](.github/workflows/package.yml) packages the windowed app when `app/`, the workflow or
  `.github/scripts` changes: macOS (one universal app), Linux (x64 and arm64, built on Ubuntu 24.04 for GTK 4.14) and
  Windows (x64). On Windows NSH also writes an Inno Setup installer, and the job installs the app with it. Each job
  checks that the package carries Toolup's icon, starts the app, waits for its window, fails when the window is
  narrower than 900, and keeps the files under their
  release names (`Toolup-<version>-<platform>`), a screenshot and the app's output as the run's artifacts for five
  days. The packages are not signed.
- [package-tui.yml](.github/workflows/package-tui.yml) packages the terminal app on the same changes, for macOS
  (Apple silicon on `macos-latest`, Intel on `macos-15-intel`) and Linux (x86_64 and aarch64, linked by zig against
  glibc 2.17) and Windows (x86_64). Each job starts the package and waits for the first tab: in a pseudo-terminal on
  macOS and Linux, then quits it with SIGTERM, and in a console of its own on Windows, whose screen the check reads
  before it presses Ctrl+C. Windows gets a zip in place of NSH's tar.gz.
- [app-tasks.yml](.github/workflows/app-tasks.yml) installs, updates and uninstalls tools for real in the packaged
  app, in its window and in a terminal, on Linux and Windows. A script presses what a user presses and checks on disk
  what came of it. It runs on a release's files before their draft, and on a published version when a person starts it.
- [release.yml](.github/workflows/release.yml) builds a release as a draft when a push to `main` changes the
  version: see Releasing below.
- [release-published.yml](.github/workflows/release-published.yml) runs when a release is published: see
  Releasing below.
- [update-rehearsal.yml](.github/workflows/update-rehearsal.yml) installs a published release on each platform,
  presses Update in its window, quits it and starts the version it installed. Only a person starts it.
- [workflows.yml](.github/workflows/workflows.yml) runs actionlint, with shellcheck, when a workflow file changes.
  Run `actionlint` in the repository to do the same locally.
- [catalog-publish.yml](.github/workflows/catalog-publish.yml) publishes the catalog to npm. Only a person starts it.

### Releasing

[RFC 0002](rfcs/0002-release-process.md) describes the process. For now it covers the windowed app and the terminal
app, unsigned, and the Homebrew tap.

1. On a branch, run `scripts/version.sh 0.1.0`. It sets the version in `app/nsh.json` (with the version it
   requires of the native module), `app/nsh.lock`, both `Cargo.toml` and both `Cargo.lock`, and raises `build` in
   `app/nsh.json` by one. CI fails when these disagree. A version such as `0.4.0-rc.1` becomes a prerelease, which
   neither `releases/latest` nor installed apps see.
2. Add a `## 0.1.0 - <date>` section to [CHANGELOG.md](CHANGELOG.md). The release's notes come from it.
3. Open a PR, and merge it when CI passes.
4. The merge changes the version on `main`, and that starts the Release workflow. It packages the windowed app on
   every platform and the terminal app on macOS, Linux and Windows x86_64, starts each package once, and creates a draft release
   with the files, `SHA256SUMS` and build attestations. It also signs `latest.json`, the manifest the installed apps
   update from, with `UPDATE_KEY`, a secret of the `release` environment. After a failed run, delete any draft it left and start the workflow again
   by hand:

   ```bash
   gh workflow run release.yml -f version=0.1.0
   ```
5. Read the draft on GitHub and publish it. Publishing creates the tag `v0.1.0` and starts
   [release-published.yml](.github/workflows/release-published.yml). It writes the Homebrew formula and cask from the
   release's `SHA256SUMS`, installs both through Homebrew on macOS (both processors) and Linux (both processors), and
   starts what Homebrew installed. For a regular release it then commits `Formula/toolup.rb` and `Casks/toolup.rb` to
   `main`; a pre-release stops after the installs.

## Project layout

| Path                                     | Contents                                                                                         |
| ---------------------------------------- | ------------------------------------------------------------------------------------------------ |
| [app](app)                               | The NSH app (TSX), and `ext/toolup-native`, the Rust module that hands the core to it            |
| [catalog](catalog)                       | The tools and their install methods, one TOML file per tool                                      |
| [crates/toolup-core](crates/toolup-core) | The core: catalog, scan, update check, tasks, official binaries, history, update rules, settings |
| [docs](docs)                             | [What works and what has been checked](docs/status.md), [your own list](docs/list.md)            |
| [rfcs](rfcs)                             | Design proposals                                                                                 |
| [Formula](Formula), [Casks](Casks)       | The Homebrew tap: After publishing writes both files for each release                           |
| [prototypes](prototypes)                 | Direct install of official binaries, terminal app packaging, reading WinGet                      |
| [placeholder/crate](placeholder/crate)   | The `toolup` 0.0.1 crate that holds the name on crates.io                                        |
| [product-design.md](product-design.md)   | User needs, product design and the v1 scope (in Chinese)                                         |

## Contributing

Most changes to what Toolup installs are edits to one file in [catalog/tools](catalog/tools). Read
[catalog/README.md](catalog/README.md) first, and run `cargo test -p toolup-core` before you open a pull request. A merged catalog change reaches users at the next
publication.

## License

[MIT](LICENSE)
