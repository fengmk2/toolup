# Toolup

One place to install, update and remove developer command-line tools, as a desktop app and a terminal app built
with [NSH](https://github.com/longbridge/nsh). For each tool and platform, Toolup maintains one official install
method, so users do not choose between package managers.

Work in progress. The v1 scope is fixed and the prototypes have answered their questions. The app runs on macOS as
a window and in a terminal:

- It scans the machine and lists every installation of each catalog tool with its source and path. It marks the
  ones that came from another source than the catalog's recipe.
- It checks for updates. Homebrew answers for its formulae. A package from npm, cargo or uv is compared with the
  registry its package manager installs from: the npm registry, crates.io, PyPI. For a tool an official script
  installed, the catalog names the page that publishes the latest version.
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

What Toolup keeps is in `~/.local/share/toolup` (`%LOCALAPPDATA%\toolup` on Windows): `history/` has one JSON
file per task, `update-rules.json` has the pins and the skips, `tools/` has the official binaries with a
`receipt.json` per tool, and `settings.json` has the answer about PATH.

The tests install official binaries from release files they make themselves, with a network that answers from a
table. The core has also installed from GitHub once, through a small driver program in a Debian 12 container on
arm64 (2026-12-10): ripgrep 16.0.0, jq 1.8.2 and fd 10.5.2, with the PATH line in `.bashrc`, then one update and
the three uninstalls. The app itself has not started such a task on Linux, and nothing has run on x64. The recipes
of bat and the GitHub CLI match what GitHub publishes (tags, file names, sums), and neither was installed.

Not built yet: tasks through WinGet and Scoop, archives other than `.tar.gz` for official binaries, the PATH
setting on Windows, taking the PATH line back from the app, and everything on Windows and Linux beyond the code
compiling.

- [product-design.md](product-design.md): user needs, product design and the v1 scope (in Chinese)
- [catalog](catalog): the tools and their install methods, one TOML file per tool
- [crates/toolup-core](crates/toolup-core): the core library: the catalog, the scan, the update check, the tasks,
  the install of official binaries, the history and the rules about updates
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
record what the app asked for, and a history and rules that live in the test. NSH supports stand-ins in headless
runs only. `machine.test.tsx` uses the real core to scan and to check for updates. It starts no task and sets no
rule, so it is the file to run with `--target`.
