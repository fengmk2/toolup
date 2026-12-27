# Changelog

Toolup's releases, newest first. Versions follow [Semantic Versioning](https://semver.org): before 1.0, a minor
version may change what the one before it did. The Release workflow takes a version's notes from its section here.

## 0.11.0 - 2026-12-27

On macOS, open any installed command in a terminal, typed at the prompt and not run.

- On macOS the desktop app opens an installed command in a terminal, uv and jq too, unless it opens as an app. Claude
  Code and Gemini CLI run at once, as before. Any other command waits at the prompt, not run, so you add what it should
  do and press Return. An installation your PATH does not lead to is there by its full path.
- This works with zsh, bash and fish 4. fish 3 starts with an empty prompt, and any other shell starts under the
  command.

Packages:

- macOS: one universal desktop app for Apple silicon and Intel, and the terminal app for each of them.
- Linux: the desktop app and the terminal app for x86_64 and aarch64. The desktop app needs GTK 4.14 or newer:
  Ubuntu 24.04, Debian 13, Fedora 40 or later. The terminal app comes as a build for glibc 2.17 or newer and as
  the musl build.
- Windows: the desktop app for x86_64, as a zip and as an installer that needs no administrator rights, and the
  terminal app for x86_64, `toolup-tui-<version>-windows-x86_64.zip`.
- `install.sh` and `install.ps1`, the install scripts.

Linux and Windows are still previews. Before this release a script installed, updated and uninstalled tools in both
apps on GitHub's runners for them. We have not tried the apps there on a computer someone works on.

`SHA256SUMS` holds each file's SHA-256. `gh attestation verify <file> --repo fengmk2/toolup` checks that a file was
built by this repository's Release workflow. `latest.json` and `latest.json.sig` are the signed manifest the desktop
app updates from. The desktop app 0.3.0 and later offers this version on its own: 0.5.2 and later at the foot of the
sidebar, 0.5.1 and earlier in an alert.

## 0.10.1 - 2026-12-27

In the desktop app, Installed scrolls with the pointer over a tool.

- With the tools in groups, the mouse wheel and the trackpad scroll the page with the pointer over a tool's row too.
  Since 0.7.0 they did so only over a title or between the groups.
- A click on a tool in a group that is partly out of view leaves the page where it is.

Packages:

- macOS: one universal desktop app for Apple silicon and Intel, and the terminal app for each of them.
- Linux: the desktop app and the terminal app for x86_64 and aarch64. The desktop app needs GTK 4.14 or newer:
  Ubuntu 24.04, Debian 13, Fedora 40 or later. The terminal app comes as a build for glibc 2.17 or newer and as
  the musl build.
- Windows: the desktop app for x86_64, as a zip and as an installer that needs no administrator rights, and the
  terminal app for x86_64, `toolup-tui-<version>-windows-x86_64.zip`.
- `install.sh` and `install.ps1`, the install scripts.

Linux and Windows are still previews. Before this release a script installed, updated and uninstalled tools in both
apps on GitHub's runners for them. We have not tried the apps there on a computer someone works on.

`SHA256SUMS` holds each file's SHA-256. `gh attestation verify <file> --repo fengmk2/toolup` checks that a file was
built by this repository's Release workflow. `latest.json` and `latest.json.sig` are the signed manifest the desktop
app updates from. The desktop app 0.3.0 and later offers this version on its own: 0.5.2 and later at the foot of the
sidebar, 0.5.1 and earlier in an alert.

## 0.10.0 - 2026-12-27

On macOS, open an installed tool from its page.

- On macOS the desktop app opens an installed tool from its page: Codiff as its app, Claude Code and Gemini CLI in a
  new terminal window, in your home directory. Each installation has its own button, so you pick which one runs. Tools
  that only do something with arguments, such as jq, have no button.
- The terminal is the one macOS opens `.command` files with: Terminal, unless you chose another. An app from a Homebrew
  cask outside the catalog opens too, when its command lies in the app.
- The terminal app, and the desktop app on Linux and Windows, have no such button yet.

Packages:

- macOS: one universal desktop app for Apple silicon and Intel, and the terminal app for each of them.
- Linux: the desktop app and the terminal app for x86_64 and aarch64. The desktop app needs GTK 4.14 or newer:
  Ubuntu 24.04, Debian 13, Fedora 40 or later. The terminal app comes as a build for glibc 2.17 or newer and as
  the musl build.
- Windows: the desktop app for x86_64, as a zip and as an installer that needs no administrator rights, and the
  terminal app for x86_64, `toolup-tui-<version>-windows-x86_64.zip`.
- `install.sh` and `install.ps1`, the install scripts.

Linux and Windows are still previews. Before this release a script installed, updated and uninstalled tools in both
apps on GitHub's runners for them. We have not tried the apps there on a computer someone works on.

`SHA256SUMS` holds each file's SHA-256. `gh attestation verify <file> --repo fengmk2/toolup` checks that a file was
built by this repository's Release workflow. `latest.json` and `latest.json.sig` are the signed manifest the desktop
app updates from. The desktop app 0.3.0 and later offers this version on its own: 0.5.2 and later at the foot of the
sidebar, 0.5.1 and earlier in an alert.

## 0.9.1 - 2026-12-24

In the terminal app, Ctrl+C quits after you select a tool.

- Ctrl+C quits the terminal app whatever row is selected. In 0.9.0 a selected row kept the app open: Ctrl+C copied the
  row. With text selected by the mouse, Ctrl+C still copies the text.
- The ⋯ menu of an installation stays open when a scan or an update check ends. In 0.9.0 it closed by itself.
- A button you press at the moment an update check ends does what it says. 0.9.0 could lose that press.
- Both apps are built with NSH 0.11.0. A menu opened with the mouse no longer highlights its first item.

Packages:

- macOS: one universal desktop app for Apple silicon and Intel, and the terminal app for each of them.
- Linux: the desktop app and the terminal app for x86_64 and aarch64. The desktop app needs GTK 4.14 or newer:
  Ubuntu 24.04, Debian 13, Fedora 40 or later. The terminal app comes as a build for glibc 2.17 or newer and as
  the musl build.
- Windows: the desktop app for x86_64, as a zip and as an installer that needs no administrator rights, and the
  terminal app for x86_64, `toolup-tui-<version>-windows-x86_64.zip`.
- `install.sh` and `install.ps1`, the install scripts.

Linux and Windows are still previews. Before this release a script installed, updated and uninstalled tools in both
apps on GitHub's runners for them. We have not tried the apps there on a computer someone works on.

`SHA256SUMS` holds each file's SHA-256. `gh attestation verify <file> --repo fengmk2/toolup` checks that a file was
built by this repository's Release workflow. `latest.json` and `latest.json.sig` are the signed manifest the desktop
app updates from. The desktop app 0.3.0 and later offers this version on its own: 0.5.2 and later at the foot of the
sidebar, 0.5.1 and earlier in an alert.

## 0.9.0 - 2026-12-23

A list of the tools you want, at a link or in a file: Toolup shows what is missing on this machine and what you did not
ask for, and installs the missing ones.

- A list of your own: name the tools you want in a file, on disk or at an `https://` link, and give Toolup the address
  in the settings. It takes ids of the catalog and packages from Homebrew, npm, crates.io and PyPI, and holds no
  commands. [docs/list.md](https://github.com/fengmk2/toolup/blob/main/docs/list.md) has the format.
- A new view, List, shows what is missing, what is not on the list, and what is on it. "Install missing" asks once for
  all of it, with a box for each tool, and installs a missing package manager before the packages that need it.
- Installed and Outside catalog mark what is not on the list, such as a package a coding agent installed. You
  uninstall those one at a time.
- "Make a list from this machine" writes a first list from what you have, to the clipboard or a new file.
- An update of a crate outside the catalog passes `--locked` to cargo, so the crate builds with the versions of its
  dependencies that its author released it with.

Packages:

- macOS: one universal desktop app for Apple silicon and Intel, and the terminal app for each of them.
- Linux: the desktop app and the terminal app for x86_64 and aarch64. The desktop app needs GTK 4.14 or newer:
  Ubuntu 24.04, Debian 13, Fedora 40 or later. The terminal app comes as a build for glibc 2.17 or newer and as
  the musl build.
- Windows: the desktop app for x86_64, as a zip and as an installer that needs no administrator rights, and the
  terminal app for x86_64, `toolup-tui-<version>-windows-x86_64.zip`.
- `install.sh` and `install.ps1`, the install scripts.

Linux and Windows are still previews: the desktop app has not run an install, an update or a removal on them. CI
runs every catalog recipe there through the same planner and tasks.

`SHA256SUMS` holds each file's SHA-256. `gh attestation verify <file> --repo fengmk2/toolup` checks that a file was
built by this repository's Release workflow. `latest.json` and `latest.json.sig` are the signed manifest the desktop
app updates from. The desktop app 0.3.0 and later offers this version on its own: 0.5.2 and later at the foot of the
sidebar, 0.5.1 and earlier in an alert.

## 0.8.0 - 2026-12-23

Packages the catalog does not list can be updated and uninstalled, Codiff and Go join the catalog, and the scan on
Windows finds what npm installed.

- Outside catalog: each package from Homebrew, npm, cargo or uv has details, an update, an uninstall, a pin and a
  skip, as a catalog tool has. The task runs the package manager's own command. "Update all" there covers the
  packages you asked for.
- The page lists the newest installs first, with the date, so what an agent or a script installed lately is at the
  top. Toolup does not know who ran an install.
- Dependencies have a list of their own that says which packages need each one. Toolup does not uninstall a formula
  that another installed formula needs.
- Commands of unknown origin have a list too: files in `~/.local/bin`, `~/go/bin`, `/usr/local/bin` and other
  directories of yours on PATH that no package manager Toolup reads has a record of. Toolup shows where each one is,
  and does not run, update or delete it.
- Codiff is in the catalog: through its Homebrew cask on Macs with Apple silicon. On Linux and Windows the app points
  to Codiff's own instructions.
- Go is in the catalog: through Homebrew on macOS and Linux. The scan finds a Go from go.dev's own package in
  `/usr/local/go`, also when a window from the Dock does not have it on PATH.
- A catalog tool installed from a Homebrew cask, such as Claude Code, shows Homebrew as its source and can be updated
  and uninstalled through it. The scan did not know where such a command came from.
- The question before a Homebrew uninstall says that Homebrew then also removes the dependencies nothing needs.
- An update through cargo builds a crate with the features it was installed with.
- On Windows, a tool installed with npm, or with uv into a directory on PATH, shows once. The scan listed its command a
  second time, from an unknown source.
- The scan waits up to 60 s for npm to list its packages, where it gave up after 15 s. On Windows the first npm after
  a start could take longer, and the tools npm installed were missing or had no source. When npm gives no list, the
  app now says that its packages may be missing.
- The first scan after Windows starts no longer leaves out the version of a tool that was slow while npm started. The
  scan asks that tool again once npm has answered, which can add up to 5 s.

Packages:

- macOS: one universal desktop app for Apple silicon and Intel, and the terminal app for each of them.
- Linux: the desktop app and the terminal app for x86_64 and aarch64. The desktop app needs GTK 4.14 or newer:
  Ubuntu 24.04, Debian 13, Fedora 40 or later. The terminal app comes as a build for glibc 2.17 or newer and as
  the musl build.
- Windows: the desktop app for x86_64, as a zip and as an installer that needs no administrator rights, and the
  terminal app for x86_64, `toolup-tui-<version>-windows-x86_64.zip`.
- `install.sh` and `install.ps1`, the install scripts.

Linux and Windows are still previews: the desktop app has not run an install, an update or a removal on them. CI
runs every catalog recipe there through the same planner and tasks.

`SHA256SUMS` holds each file's SHA-256. `gh attestation verify <file> --repo fengmk2/toolup` checks that a file was
built by this repository's Release workflow. `latest.json` and `latest.json.sig` are the signed manifest the desktop
app updates from. The desktop app 0.3.0 and later offers this version on its own: 0.5.2 and later at the foot of the
sidebar, 0.5.1 and earlier in an alert.

## 0.7.0 - 2026-12-21

A redesigned desktop window, and fixes that runs of every catalog recipe on macOS, Linux and Windows turned up.

- The desktop window has a new design, in light and dark: a grey sidebar and page with white cards, placeholders
  while the scan runs, the scan's figures on cards, and one Tasks list whose rows open to show a task's output. The
  terminal app keeps its look.
- A new black app icon. On macOS 26 and later the system draws it from an Icon Composer document.
- A window started from the Dock or a launcher has no Homebrew on PATH. The scan now finds the commands of Homebrew
  formulae there, keg-only ones such as rustup included, and the global packages of the npm that Vite+ or Homebrew
  keeps. A task runs a package manager it finds off PATH with that directory first in PATH, so Homebrew's npm finds
  its node, and finds cargo in the keg of a rustup that Homebrew linked alone.
- uv installs a tool on a Python that uv manages (`--managed-python`), and an update moves a tool built on the
  system's Python there. On macOS a tool no longer stays on macOS's own Python 3.9, where pre-commit could not update
  past 4.3.0. The first time, uv downloads that Python from GitHub, about 70 MB.
- On Windows, with Toolup started from a PowerShell 7 terminal, the install scripts of uv, Vite+, Claude Code and Bun
  failed in Windows PowerShell, which loaded PowerShell 7's modules. Toolup now runs Windows PowerShell without them.
- Vite+ 1.11 marks as the default the version that `lts` or `latest` selects, and Toolup took that mark for a version
  you set and refused to update npm, pnpm or Node.js through Vite+. It now holds a Vite+ default only when you set
  that exact version.
- For an official binary from GitHub, the request for the release file's SHA-256 carries the token in `GH_TOKEN` or
  `GITHUB_TOKEN` when you set one. GitHub's API takes 60 requests an hour from an address without a token. No other
  host gets the token.

Packages:

- macOS: one universal desktop app for Apple silicon and Intel, and the terminal app for each of them.
- Linux: the desktop app and the terminal app for x86_64 and aarch64. The desktop app needs GTK 4.14 or newer:
  Ubuntu 24.04, Debian 13, Fedora 40 or later. The terminal app comes as a build for glibc 2.17 or newer and as
  the musl build.
- Windows: the desktop app for x86_64, as a zip and as an installer that needs no administrator rights, and the
  terminal app for x86_64, `toolup-tui-<version>-windows-x86_64.zip`.
- `install.sh` and `install.ps1`, the install scripts.

Linux and Windows are still previews: the desktop app has not run an install, an update or a removal on them. CI
runs every catalog recipe there through the same planner and tasks.

`SHA256SUMS` holds each file's SHA-256. `gh attestation verify <file> --repo fengmk2/toolup` checks that a file was
built by this repository's Release workflow. `latest.json` and `latest.json.sig` are the signed manifest the desktop
app updates from. The desktop app 0.3.0 and later offers this version on its own: 0.5.2 and later at the foot of the
sidebar, 0.5.1 and earlier in an alert.

## 0.6.0 - 2026-12-14

Install scripts, a musl build that runs on Alpine, a Scoop bucket, and Toolup's first features for Windows.

- Official binaries may come as `.zip` archives, as most releases for Windows do. Toolup unpacks them under the same
  rules as a `.tar.gz`: no links, and nothing outside the archive's own directory.
- On Windows, Toolup puts its bin directory first in the PATH of your account, from the question before an install
  or from the settings, and takes it out again from the settings. A new terminal has the directory.
- Toolup reads the apps Scoop installed for you, with their versions and the newest one in their bucket, and updates
  and uninstalls them through Scoop. A catalog recipe may install through Scoop.
- Install scripts: `curl -fsSL https://github.com/fengmk2/toolup/releases/latest/download/install.sh | sh` on macOS
  and Linux, and `irm https://github.com/fengmk2/toolup/releases/latest/download/install.ps1 | iex` on Windows. They
  install the terminal app for your user and check it against the release's `SHA256SUMS`. `install.sh --app` also
  installs the desktop app. Run the script again to update.
- A build of the terminal app for Linux with musl, `toolup-tui-musl-<version>-linux-<arch>.tar.gz`, statically linked:
  it runs on Alpine. The install script takes it on a Linux with musl.
- The repository is a Scoop bucket: `scoop bucket add toolup https://github.com/fengmk2/toolup`, then
  `scoop install toolup` for the terminal app or `scoop install toolup-app` for the desktop app.
- The settings say how to update a copy that does not update itself: `brew upgrade toolup` for Homebrew's terminal
  app, `scoop update toolup` or `scoop update toolup-app` for Scoop's, the script's line for a script's copy, and the
  releases page for a terminal app from a release. The desktop app from Scoop leaves its updates to Scoop.

Packages:

- macOS: one universal desktop app for Apple silicon and Intel, and the terminal app for each of them.
- Linux: the desktop app and the terminal app for x86_64 and aarch64. The desktop app needs GTK 4.14 or newer:
  Ubuntu 24.04, Debian 13, Fedora 40 or later. The terminal app comes as a build for glibc 2.17 or newer and as
  the musl build.
- Windows: the desktop app for x86_64, as a zip and as an installer that needs no administrator rights, and the
  terminal app for x86_64, `toolup-tui-<version>-windows-x86_64.zip`.
- `install.sh` and `install.ps1`, the install scripts.

Linux and Windows are still previews: the app has not run an install, an update or a removal on them.

`SHA256SUMS` holds each file's SHA-256. `gh attestation verify <file> --repo fengmk2/toolup` checks that a file was
built by this repository's Release workflow. `latest.json` and `latest.json.sig` are the signed manifest the desktop
app updates from. The desktop app 0.3.0 and later offers this version on its own: 0.5.2 at the foot of the sidebar,
0.5.1 and earlier in an alert.

## 0.5.2 - 2026-12-14

The desktop app shows its own update as it downloads.

- The desktop app shows its own update at the foot of the sidebar: the new version and its notes, the download as it
  runs, with Cancel, then Restart to update. A downloaded update also installs when you quit Toolup. Until now an
  alert asked, and nothing showed while the update downloaded.
- With a language picked in the settings, the window no longer builds its views twice at start, which ran the scan
  and the update check twice.

Packages:

- macOS: one universal desktop app for Apple silicon and Intel, and the terminal app for each of them.
- Linux: the desktop app and the terminal app for x86_64 and aarch64. The desktop app needs GTK 4.14 or newer:
  Ubuntu 24.04, Debian 13, Fedora 40 or later.
- Windows: the desktop app for x86_64, as a zip and as an installer that needs no administrator rights, and the
  terminal app for x86_64, `toolup-tui-<version>-windows-x86_64.zip`. Unzip it and run `Toolup\toolup.exe` in a
  terminal.

Linux and Windows are still previews: the app has not run an install, an update or a removal on them.

`SHA256SUMS` holds each file's SHA-256. `gh attestation verify <file> --repo fengmk2/toolup` checks that a file was
built by this repository's Release workflow. `latest.json` and `latest.json.sig` are the signed manifest the desktop
app updates from. The desktop app 0.3.0 and later offers this version on its own, 0.5.1 and earlier in an alert.
From 0.5.2 on, the sidebar shows the next update.

## 0.5.1 - 2026-12-13

A patch for the scan with Vite+: 0.5.0 counted versions that Vite+ had not downloaded for you.

- With Vite+, a Node.js or package manager counts as installed once Vite+ has downloaded the version
  `vp env current` says its shim runs from your home directory. Until then the tool's page names that version, and
  installing downloads it now. With Vite+ alone, Toolup no longer lists the Node.js and pnpm that Vite+'s installer
  keeps for itself ([voidzero-dev/vite-plus#3847](https://github.com/voidzero-dev/vite-plus/issues/3847)). When
  Vite+'s default follows the newest release and a new one comes out, the tool shows as not installed until you
  install it or run its command.

Packages:

- macOS: one universal desktop app for Apple silicon and Intel, and the terminal app for each of them.
- Linux: the desktop app and the terminal app for x86_64 and aarch64. The desktop app needs GTK 4.14 or newer:
  Ubuntu 24.04, Debian 13, Fedora 40 or later.
- Windows: the desktop app for x86_64, as a zip and as an installer that needs no administrator rights, and the
  terminal app for x86_64, `toolup-tui-<version>-windows-x86_64.zip`. Unzip it and run `Toolup\toolup.exe` in a
  terminal.

Linux and Windows are still previews: the app has not run an install, an update or a removal on them.

`SHA256SUMS` holds each file's SHA-256. `gh attestation verify <file> --repo fengmk2/toolup` checks that a file was
built by this repository's Release workflow. `latest.json` and `latest.json.sig` are the signed manifest the desktop
app updates from. The desktop app 0.3.0 and later offers this version on its own.

## 0.5.0 - 2026-12-13

Toolup installs Node.js and the JavaScript package managers through Vite+, the settings switch the language and the
appearance, and Windows gets the terminal app.

- Settings switch the language (English, 中文) and the appearance (light, dark). Both follow the system until you
  pick one. The desktop app and the terminal app share the choice.
- Node.js and pnpm install through Vite+ (`vp env`). Without Vite+, the install asks which method to use, with
  Vite+ selected: Vite+ (installed first), or Homebrew's `node` on macOS and Linux and pnpm's own script. Windows
  installs Node.js through Vite+ alone. With Vite+ installed, Toolup offers Vite+ only, marks a Node.js or pnpm
  from another source as not the recommended source, and offers the switch.
- The Node.js and pnpm that Vite+ provides now show with the source Vite+, and Toolup updates them with
  `vp env install`. It offers no uninstall: Vite+ downloads them again on the next run. A version you set as Vite+'s
  default is held.
- The catalog adds npm, Yarn and Bun. npm and Yarn install through Vite+, and Bun through Vite+ or its own script.
  Installing npm also sets Vite+'s npm default to `latest`, since Vite+ otherwise runs the npm of its Node.js.
- The npm that comes with a Node.js, and Corepack's `yarn` and `pnpm`, show with the source Node.js. Toolup leaves
  them to that Node.js: removing one through Homebrew would remove Node.js. The scan no longer runs a Corepack
  shim, which may download a package manager first.
- The catalog's format 2 allows several install methods for one platform. Toolup 0.4.0 keeps its own files for
  Node.js and pnpm.
- The update check says when Homebrew does not trust the tap a formula came from, and shows the `brew trust`
  command to run. Homebrew 7 leaves such a formula out of `brew outdated`, and Toolup used to call it up to date.

Packages:

- macOS: one universal desktop app for Apple silicon and Intel, and the terminal app for each of them.
- Linux: the desktop app and the terminal app for x86_64 and aarch64. The desktop app needs GTK 4.14 or newer:
  Ubuntu 24.04, Debian 13, Fedora 40 or later.
- Windows: the desktop app for x86_64, as a zip and as an installer that needs no administrator rights, and the
  terminal app for x86_64, `toolup-tui-<version>-windows-x86_64.zip`. Unzip it and run `Toolup\toolup.exe` in a
  terminal.

With Vite+ 1.10.0 alone, Toolup lists Node.js 24.23.0 and pnpm 10.34.9 as installed through Vite+. Vite+'s installer
keeps them to install Vite+ itself, and `vp env list` reports them like the versions you install
([voidzero-dev/vite-plus#3847](https://github.com/voidzero-dev/vite-plus/issues/3847)).

Linux and Windows are still previews: the app has not run an install, an update or a removal on them.

`SHA256SUMS` holds each file's SHA-256. `gh attestation verify <file> --repo fengmk2/toolup` checks that a file was
built by this repository's Release workflow. `latest.json` and `latest.json.sig` are the signed manifest the desktop
app updates from.

## 0.4.0 - 2026-12-12

The terminal app has its own packages, and Homebrew installs both apps.

- Each release carries the terminal app for macOS (Apple silicon and Intel) and Linux (x86_64 and aarch64),
  `toolup-tui-<version>-<system>-<arch>.tar.gz`. Unpack it and run `toolup`, with the `nsh` folder beside it. The
  Linux build needs glibc 2.17 or newer, so it runs on CentOS 7 and later.
- This repository is a Homebrew tap. Add it with `brew tap fengmk2/toolup https://github.com/fengmk2/toolup` and
  `brew trust fengmk2/toolup`. Then `brew install toolup` installs the terminal app, and
  `brew install --cask toolup` the desktop app on macOS.
- The terminal app does not update itself: `brew upgrade toolup` updates it. The desktop app keeps updating itself,
  also when it came from the cask.

Packages:

- macOS: one universal desktop app for Apple silicon and Intel, and the terminal app for each of them.
- Linux: the desktop app and the terminal app for x86_64 and aarch64. The desktop app needs GTK 4.14 or newer:
  Ubuntu 24.04, Debian 13, Fedora 40 or later.
- Windows: the desktop app for x86_64, as a zip and as an installer that needs no administrator rights. Windows has
  no terminal app yet.

Linux and Windows are still previews: the app has not run an install, an update or a removal on them. Before this
release, 0.4.0-rc.1 updated itself to 0.4.0-rc.2 on macOS, Linux and Windows.

`SHA256SUMS` holds each file's SHA-256. `gh attestation verify <file> --repo fengmk2/toolup` checks that a file was
built by this repository's Release workflow. `latest.json` and `latest.json.sig` are the signed manifest the desktop
app updates from.

## 0.4.0-rc.3 - 2026-12-12

A prerelease that tries the terminal app's packages and the Homebrew tap. Releases from this one on also carry the
terminal app, `toolup-tui-<version>-<system>-<arch>.tar.gz`, for macOS (aarch64 and x86_64) and Linux (x86_64 and
aarch64). Unpack it and run `toolup` with the `nsh` folder beside it. The Linux build needs glibc 2.17 or newer. The
Homebrew tap, with the terminal app as a formula and the desktop app as a cask, starts with 0.4.0. Nothing else
changed since 0.3.0.

## 0.4.0-rc.2 - 2026-12-12

The second prerelease of the self-update rehearsal: 0.4.0-rc.1 updates itself to this version. Like 0.3.0, it looks
for an update in the latest release. Nothing else changed since 0.3.0.

## 0.4.0-rc.1 - 2026-12-12

A prerelease that rehearses self-update. It looks for an update in the release 0.4.0-rc.2, not in the latest
release, so it never offers 0.3.0 or a later regular version. Install 0.3.0 instead. Nothing else changed since
0.3.0.

## 0.3.0 - 2026-12-12

Toolup updates itself from this version on. 0.2.0 and earlier cannot, so download 0.3.0 by hand.

- Toolup looks for a new version at start and once a day, shows what changed, and asks before it installs it,
  unless you turned on automatic updates in that prompt. It installs only an update signed with the key of
  Toolup's releases.
- The settings show Toolup's version and build, with a button that checks for an update.
- On Windows the tools to install leave out Homebrew, which does not run there.

Packages:

- macOS: one universal app for Apple silicon and Intel.
- Linux: x86_64 and aarch64. The app needs GTK 4.14 or newer: Ubuntu 24.04, Debian 13, Fedora 40 or later.
- Windows: x86_64, as a zip and as an installer that needs no administrator rights.

Linux and Windows are still previews. The app has not run an install, an update or a removal on them, and has not
updated itself there.

`SHA256SUMS` holds each file's SHA-256. `gh attestation verify <file> --repo fengmk2/toolup` checks that a file was
built by this repository's Release workflow. `latest.json` and `latest.json.sig` are the signed manifest the app
updates from.

## 0.2.0 - 2026-12-12

The windowed app again, without self-update. 0.1.0 cannot update itself, so download 0.2.0 by hand.

- Windows: the app installs, updates and uninstalls bat, fd, the GitHub CLI, Git, jq and ripgrep through WinGet. An
  install asks WinGet for the installer for the current user, which needs no administrator rights. The scan finds
  what WinGet installed, and the update check asks WinGet which packages have a newer version. When App Installer,
  which brings WinGet, is not registered for your account, the app gives Microsoft's command that registers it.
- Windows: the app opens no console window for the commands it runs. 0.1.0 opened one for each tool the scan
  ran when the app started, and one for each command of a task.
- Git installs through Homebrew on macOS, the first method on Git's download page, and through WinGet on Windows.
  On Linux the app points to the distribution's package manager, which needs root.
- The catalog has Homebrew. You install it with the command on brew.sh, and Toolup checks for its releases and
  updates it with `brew update`. On a Mac without it, bat, fd, the GitHub CLI, jq and ripgrep ask for Homebrew
  first. 0.1.0 offered them and ran a `brew install` that failed.
- A tool from a Homebrew formula that wraps an npm package, such as `brew install gemini-cli`, is Homebrew's: the
  app updates it with `brew upgrade`. 0.1.0 listed it twice and updated it with npm inside Homebrew's directory.
- The catalog has Vite+ (`vp`), installed with its install script. The scan takes `vp` for the tool, and the
  `node` and `pnpm` beside it for Vite+'s shims.
- A failed task has a "Copy for an agent" button. It copies a report to paste to a coding agent: the commands, the
  end of their output, the machine, the settings and the installations the scan found, without logins or tokens.
- A tool's page links to its file in the catalog on GitHub, to read the recipe and the update check it follows.
- The app has an icon: a shell prompt turned up, in the app's yellow. 0.1.0 shows the system's generic icon.

Packages:

- macOS: one universal app for Apple silicon and Intel.
- Linux: x86_64 and aarch64. The app needs GTK 4.14 or newer: Ubuntu 24.04, Debian 13, Fedora 40 or later.
- Windows: x86_64, as a zip and as an installer that needs no administrator rights.

Linux and Windows are still previews. The app has not run an install, an update or a removal on them. On Windows,
CI's core tests install, update and uninstall jq through WinGet, on a GitHub runner that runs as an administrator.

`SHA256SUMS` holds each file's SHA-256. `gh attestation verify <file> --repo fengmk2/toolup` checks that a file was
built by this repository's Release workflow.

## 0.1.0 - 2026-12-11

The first release: the windowed app only, unsigned, without self-update.

- macOS: one universal app for Apple silicon and Intel.
- Linux: x86_64 and aarch64. The app needs GTK 4.14 or newer: Ubuntu 24.04, Debian 13, Fedora 40 or later.
- Windows: x86_64, as a zip and as an installer that needs no administrator rights.

Linux and Windows are previews. The app has not run an install, an update or a removal on them, and on Windows it
cannot install the five tools that come from WinGet (bat, fd, GitHub CLI, jq, ripgrep).

Nothing is signed:

- macOS stops the app the first time you open it after a download in a browser. Open System Settings, Privacy &
  Security, and click "Open Anyway", or run `xattr -dr com.apple.quarantine /Applications/Toolup.app`.
- Windows SmartScreen stops the installer and the app. Click "More info", then "Run anyway".

`SHA256SUMS` holds each file's SHA-256. `gh attestation verify <file> --repo fengmk2/toolup` checks that a file was
built by this repository's Release workflow.
