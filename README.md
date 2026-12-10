# Toolup

One place to install, update and remove developer command-line tools, as a desktop app and a terminal app built
with [NSH](https://github.com/longbridge/nsh). For each tool and platform, Toolup maintains one official install
method, so users do not choose between package managers.

Work in progress. The v1 scope is fixed and the prototypes have answered their questions. The app runs on macOS as
a window and in a terminal:

- It scans the machine and lists every installation of each catalog tool with its source and path. It marks the
  ones that came from another source than the catalog's recipe.
- It checks for updates. Homebrew answers for its formulae. A package from npm, cargo or uv is compared with the
  registry its package manager installs from: the npm registry, crates.io, PyPI, or the mirror the settings turn
  on. For a tool an official script installed, the catalog names the page that publishes the latest version.
- It installs, updates and uninstalls through Homebrew, npm, cargo, uv and official install scripts. Before a task
  starts, the app shows every command the task runs and every path it deletes. Tasks of one source run one at a
  time, and a running task can be cancelled.
- It switches an installation from another source to the catalog's install method, one tool at a time. The task
  installs first, checks that the new installation prints its version, and only then uninstalls the old one through
  the source it came from. When the install fails, the old installation stays. An installation of unknown origin
  stays too, and the task says where it is. There is no switch for an installation a version manager keeps, and
  none when the old installation has its command in the directory the official script installs into (uninstall it,
  then install).
- It installs official binaries itself where the catalog's recipe is `direct`: today ripgrep, fd, bat, jq and the
  GitHub CLI on Linux. The task reads the latest version from the tool's GitHub releases, downloads the release
  file and compares its SHA-256 with the one the release publishes: a file of sums beside the release file, or the
  digest GitHub keeps for it. It unpacks the file into `~/.local/share/toolup/tools/<tool>/<version>` and links the
  command into `~/.local/bin`. A sum that differs stops the task before anything is installed, and so does an
  archive that holds a link or a path outside its own directory. An update unpacks the new version, moves the link
  and deletes the old directory. An uninstall deletes the link and the tool's directory. A file in `~/.local/bin`
  that Toolup did not put there is left alone: the app offers no install, and names the file.
- When PATH does not have `~/.local/bin`, the question before such a task shows the line that puts it there and the
  file it goes to: `.zshrc`, `.bashrc` (`.bash_profile` on macOS), or a file of its own in fish's `conf.d`. The box
  beside it is ticked. The task adds the line once, at the end of the file, under a comment that names Toolup. A
  user who unticks the box gets no line, and the box starts unticked from then on.
- It keeps a history. A task that ended is a file with its plan, its status and every line it printed, and the next
  run of the app lists it. The newest 200 stay. A failed task stays at the top of the list until a later task of the
  same tool succeeds or fails, and it can run once more: the app plans it again on the machine as it is now, and
  asks with the commands as it did the first time.
- It holds an update back when the user says so, per installation. A pin keeps an installation at the version it
  has, for as long as it has that version. A skip leaves out one version, until its source offers a newer one.
  Neither shows among the updates, and "Update all" leaves both out.
- It says what the scan found wrong with the installations, in its Diagnostics view. A command that PATH resolves
  to an older version than another installation of the tool has comes first, with both versions and their sources.
  The other tools installed more than once follow, each with the installation its command runs. A row opens the
  tool's installations, where the user updates or uninstalls one through its source. An installation whose
  version the scan could not read is neither older nor newer than another. An older version a version manager
  keeps in front on purpose shows too: the view states what PATH resolves to, and changes nothing.
- It takes a proxy in its settings: `http://`, `https://`, `socks5://` or `socks5h://`. Each command of a task gets
  the address as `HTTPS_PROXY`, `HTTP_PROXY` and `ALL_PROXY`, in capitals and in small letters. Toolup's own
  downloads and version checks go through it too. Without one, they use the proxy of the environment Toolup
  started in, and reach the hosts of `NO_PROXY` directly. The question before a task names the proxy without its
  login, and so does the task's output.
- It has a preset of mirrors in China: npmmirror for npm, TUNA for Homebrew and PyPI, RsProxy for crates.io. One
  switch turns the four on, and each can go back to its official registry alone. A mirror goes to the one command
  that installs from it, and the question before the task shows it: `--registry=` for npm, two `--config`
  arguments for cargo, `--default-index` for uv, `HOMEBREW_API_DOMAIN` and `HOMEBREW_BOTTLE_DOMAIN` for Homebrew.
  Toolup writes no mirror into the configuration of a package manager, and does not set Homebrew's Git remotes
  (`brew update` would rewrite the remotes of the user's Homebrew checkout). Official scripts and official binaries
  come from their maker's address. A first start in Chinese asks about the preset once.
- uv keeps the index with each tool it installs, in the tool's `uv-receipt.toml`. A tool installed from the mirror
  upgrades from the mirror outside Toolup too. With the mirror off, the next update in Toolup passes
  `--default-index https://pypi.org/simple`, and uv records PyPI again. An index the user chose stays.
- Its settings say whether PATH has `~/.local/bin`, add the line for it, and take it out again. Taking it out
  removes the line under Toolup's comment and the empty line before it. A line the user wrote stays, a linked file
  stays a link, and the file keeps its permissions.
- It can take a catalog newer than the one built into it, so a recipe that stops working is fixed without a new
  app. A catalog travels as a signed NSH package (`nsh-package`): the tool files are the package's assets, and the
  catalog's version is its build number. The app takes a package when a root key built into the app certified the
  signing key for the catalog's id, the signature and the hash of every file check out, and the version is higher
  than the one in use. It keeps the package and checks it again at every start. It refuses a version older than one
  it took before, and a package signed by a key the root revoked. It asks at start and once a day, through the
  proxy. The settings turn that off, have a button that asks now, and show the catalog's version and the last
  look. A tool file in the format of a later app gives way to the file the app was built with, and the settings
  name it. This build trusts no key and has no address to ask: it works with the catalog built into it.
- It installs nothing by a recipe the catalog took back (`withdrawn`, with the reason in both languages): no
  install, no switch to it, and no update of an installation it made. The tool's page shows the reason.
  Uninstalling stays, and so does updating an installation from another source.

In a window the views are a list down the left, the tools a table of name, version and source, and the selected
tool an inspector on the right with each installation's path and buttons. An update shows beside the installed
version (`15.1.0 → 16.0.0`), with the part that changes on the one accent color, the yellow of a tool's handle.
That color marks what the user can act on: the update button, the count of updates, the changed part of a version.
The theme (light and dark) is in `app/nsh.json`. A tool's own logo stands before its name, in the color of the
text: 11 of the catalog's 14 tools have one in `app/src/icons/tools`, whose README names each source and its
terms, and the others show the first letter of their name. The terminal app has the same views as a row of tabs,
and the selected tool under the table. It shows no logos. Screenshots of the window on one Mac in both appearances
were the check of the look (2026-12-10). The terminal app's screen was read as text there.

What Toolup keeps is in `~/.local/share/toolup` (`%LOCALAPPDATA%\toolup` on Windows): `history/` has one JSON
file per task, `update-rules.json` has the pins and the skips, `tools/` has the official binaries with a
`receipt.json` per tool, and `settings.json` has the proxy, the mirrors, the answer about PATH and whether the app
looks for a newer catalog. The proxy is there as typed, with its password when it has one. On macOS and Linux
only the user can read the file. `catalog/` has the package of a newer catalog, the record of the last look, and
the highest version and the revocations the app has seen.

The tests install official binaries from release files they make themselves, with a network that answers from a
table. The core has also installed from GitHub once, through a small driver program in a Debian 12 container on
arm64 (2026-12-10): ripgrep 16.0.0, jq 1.8.2 and fd 10.5.2, with the PATH line in `.bashrc`, then one update and
the three uninstalls. The app itself has not started such a task on Linux, and no install from GitHub has run on
x64. The recipes of bat and the GitHub CLI match what GitHub publishes (tags, file names, sums), and neither was
installed.

The tests of the settings run `brew`, `npm`, `cargo` and `uv` as shell scripts, and the proxy is a listener on the
test's machine. Two mirror arguments met the real tools, with nothing installed (2026-12-10): cargo resolved a
dependency through the RsProxy index with the two `--config` arguments and wrote crates.io as its source into the
lock file, and `npm view --registry=` answered from npmmirror. How uv records an index was read off uv 0.13.13,
with a wheel made by hand. No task has installed through a mirror or a proxy on a real machine.

The Diagnostics view has run on one Mac, in a window and in a terminal, and listed three tools installed more
than once. CI's Windows runner has Git three times, and the view opens on that one finding there, headless and
in the terminal app. A command that runs an older version has shown up only on the machines the tests build.

The tests of the catalog's delivery sign packages with keys they make, and the address is a table in memory. One
test fetches from a listener on its own machine with the app's HTTPS client. One rehearsal ran the app with its
real core on a Mac (2026-12-10): a build that trusted a test root key and asked an address on the same machine
took catalog 2 at its first start and listed the tool only catalog 2 had, read the kept package at the next
start, and went on with it when the address stopped answering. The data directory was a temporary one, and the
build went back to trusting no key. No catalog has been published: the project has no root key and no address.

CI has run the checks on GitHub's runners since 2026-12-10 (see [CI](#ci)). The core's 104 tests pass on Linux
(x64 and arm64) as on macOS. On Windows (Server 2025, x64) cargo runs 49 of them, the unit tests and the tests
of the catalog's delivery: the others build a machine out of shell scripts. The app's 39 headless tests pass on
the three systems. On Linux and Windows the terminal app also scans the runner and shows a tool's installations,
the settings and the Diagnostics view. The scan of the Windows runner finds Git, the GitHub CLI, jq, Node.js and
rustup and names no source for any of them, where the Linux scan credits rustup to its official script. The
first scan on a Windows runner takes 13 to 15 s and later ones 1 to 2.4 s, and the `scan` example, a first scan,
did not read the GitHub CLI's version. Nobody has looked into why. No window has opened on Linux or Windows, no
task has run on Windows, and nobody has looked at the terminal app's screen on either system: tests pressed its
tabs and read its text.

Not built yet: tasks through WinGet and Scoop, archives other than `.tar.gz` for official binaries, the PATH
setting on Windows, the other settings of the design (the sources to scan, language and theme), and the run of
every recipe on three platforms before a catalog is signed.

- [product-design.md](product-design.md): user needs, product design and the v1 scope (in Chinese)
- [catalog](catalog): the tools and their install methods, one TOML file per tool, and how a catalog is published
- [crates/toolup-core](crates/toolup-core): the core library: the catalog and the delivery of a newer one, the
  scan and its findings, the update check, the tasks, the install of official binaries, the history, the rules
  about updates and the settings
- [app](app): the NSH app (TSX), and `ext/toolup-native`, the Rust module that hands the core to it
- [prototypes](prototypes): direct install of official binaries, terminal app packaging, reading WinGet
- [placeholder/crate](placeholder/crate): the `toolup` 0.0.1 crate that holds the name on crates.io

## Develop

You need Rust and NSH 0.9.0.

```sh
cargo test -p toolup-core                  # the catalog's checks, and scans and tasks on a machine built in a temp dir
cargo run -p toolup-core --example scan    # scan this machine and print the table (--json prints the report)
cargo run -p toolup-core --example scan -- --check   # also check for updates, and print what each update would run
```

The tests install nothing and stay off the network: `brew`, `sh` and the tools are shell scripts in a temporary
directory, the release files of official binaries are made in the test, and one test downloads from a server it
starts on this machine. `--check` runs `brew outdated` and reads the pages the catalog names. It changes nothing on the machine.

The app's commands run in `app/`:

```sh
nsh run                                    # the desktop app
nsh run --target tui                       # the terminal app
nsh check                                  # type check
nsh test                                   # the interface tests, headless
nsh test machine.test.tsx --target tui     # the real scan on the terminal host (--target macos for a window)
```

`App.test.tsx` puts stand-ins in place of the core: a fixed scan report, a fixed update check, tasks that only
record what the app asked for, and a history, rules, settings and an address of a newer catalog that live in the
test. NSH supports stand-ins in headless runs only. `machine.test.tsx` uses the real core to scan and to check
for updates. It starts no task and sets no rule, so it is the file to run with `--target`.

## CI

[.github/workflows/ci.yml](.github/workflows/ci.yml) runs on a push to `main` and on a pull request, when either
changes the core, the catalog or the app:

- `cargo fmt --check` on the core and on the app's Rust module.
- Clippy, `cargo test -p toolup-core` and the `scan` example on macOS (arm64), Linux (x64 and arm64) and Windows
  (x64). On Windows, cargo runs the unit tests and the tests of the catalog's delivery. The tests that build a
  machine out of shell scripts need macOS or Linux.
- `nsh check` and `nsh test` on macOS, Linux and Windows, then `nsh test machine.test.tsx --target tui` on Linux
  and Windows: the real scan of the runner in the terminal app.

The workflow installs the Rust and the NSH named at its top (`RUST_TOOLCHAIN`, `NSH_VERSION`), the versions the
checks ran with before the push. Raise them there by hand.
