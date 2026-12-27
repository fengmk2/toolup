# RFC 0002: Releasing Toolup, starting with 0.1.0

- Status: in use since 0.1.0. 0.1.0 (2026-12-11), 0.2.0 and 0.3.0 (both 2026-12-12) shipped the windowed app only, 0.3.0 with self-update; 0.4.0 (2026-12-12) added the terminal app for macOS and Linux and the Homebrew tap; 0.5.0 (2026-12-13) added the terminal app for Windows x86_64, 0.5.1 the same day fixed the scan with Vite+, 0.5.2 (2026-12-14) showed the windowed app's own update, 0.6.0 (2026-12-14) added the install scripts, the musl build, the Scoop bucket and the Windows features of "Scope of 0.6.0", 0.7.0 (2026-12-21) redesigned the windowed app and is the first built with NSH 0.10.1, 0.8.0 (2026-12-23) updates and uninstalls packages outside the catalog, 0.9.0 (2026-12-23) compares the machine with a list of your own, 0.9.1 (2026-12-24) quits the terminal app on Ctrl+C after a row is selected and is the first built with NSH 0.11.0, 0.10.0 (2026-12-27) opens a tool from its page on macOS, 0.10.1 (the same day) scrolls the grouped tools with the pointer over a row, and 0.11.0 (the same day) opens any command at the prompt of a terminal on macOS; signing and Windows arm64 wait
- Date: 2026-12-11
- Related: [product-design.md](../product-design.md) sections 8.8 (how the TUI ships) and 8.9, decision D16, and the open items in section 11 on the repository's location and a Windows code signing certificate; section 2 of [prototypes/README.md](../prototypes/README.md) (TUI packaging); [RFC 0001](0001-catalog-publish-to-npm.md) (publishing the catalog)

## Summary

Merging the release PR starts a release: the PR changes the version, and a push to `main` that changes the version starts the `release` workflow. The workflow checks the version, packages on all three platforms, signs and notarizes the macOS packages, writes checksums and signed update manifests, creates a draft release, and installs the draft on clean machines. The maintainer reviews the draft and clicks Publish by hand; users see the new version only after that. Once the release is out, another workflow writes the new version into the Homebrew formula, the cask and the Scoop manifests in this repository.

Decided (2026-12-11):

- 0.1.0, published on 2026-12-11, has the windowed app only: unsigned, without self-update, install scripts or an icon. 0.2.0, published on 2026-12-12, is the same with an icon, and 0.3.0, published the same day, adds self-update. 0.4.0, published the same day after three prereleases, adds the terminal app for macOS and Linux and the Homebrew tap. The rest of this RFC's scope moved to 0.5.0: the terminal app on Windows, the musl build, the install scripts and Scoop. On 2026-12-13, 0.5.0 took the terminal app on Windows and features from outside this RFC, and the rest moved on to 0.6.0. Signing waits.
- The Homebrew tap lives in this repository. Nothing goes to homebrew-core. It arrives in 0.4.0 with the terminal app's packages, still unsigned: 0.1.0 to 0.3.0 have no terminal app for the formula. The cask removes the quarantine attribute after install, so Gatekeeper does not stop the unsigned app the first time it opens (decided 2026-12-12).
- 0.3.0 has self-update in the windowed app. 0.1.0 and 0.2.0 have none, so their users download 0.3.0 or later by hand. The terminal app does not update itself, however it was installed (decided 2026-12-12): Homebrew and Scoop update it, and running the install script again does too. Its settings page shows the command for the way it was installed. A release therefore signs one update manifest, `latest.json`, for the windowed app.
- The repository is public, since 2026-12-11. Before that, gitleaks scanned 44 commits and found no secrets.
- The app id is `com.fengmk2.toolup`. Once released, self-update, the settings directory and the operating system all identify the app by it, so it stays fixed.
- Merging the release PR starts the `release` workflow. It builds only a draft, which step 4 publishes.
- The first release is 0.1.0, as this RFC's title says. 0.0.1 never shipped.
- No Apple Developer Program for now: the macOS packages carry only an ad hoc signature and are not notarized. Users download from GitHub, not the App Store. "Signing and notarization" covers the consequences.
- Windows stays unsigned too (decided 2026-12-12). SmartScreen stops a program or installer downloaded in a browser until the user clicks "More info" and then "Run anyway".
- The Scoop bucket lives in this repository, in `bucket/`, like the tap (decided 2026-12-12).
- 0.5.0 has the terminal app on Windows x86_64. 0.6.0 has the musl build, `install.sh` and `install.ps1`, and the Scoop bucket. It also adds three features the apps lack on Windows: tasks through Scoop, official binaries that come as zip archives, and the PATH setting (decided 2026-12-12 for 0.5.0, moved to 0.6.0 on 2026-12-13). Windows arm64 waits. "Scope of 0.6.0" has the details.

Nothing is left to decide for 0.6.0: Windows signing and the place of the Scoop bucket were settled on 2026-12-12.

PR 3 ran the process for the first time, as 0.1.0: `scripts/version.sh` set every version number at once, and merging the PR started `release.yml`, which called `package.yml` to package and then created a draft release. A maintainer published it on 2026-12-11. It has only the windowed app, unsigned, with no self-update, no install scripts and no icon. 0.2.0 and 0.3.0 went the same way on 2026-12-12, except that their release commits went straight to `main` instead of through a PR. 0.3.0's draft also carried the signed `latest.json`.

"Blockers for all platforms" lists the features to add before the release. Several of its Windows and Linux items are development work, beyond the release process itself.

## Where things stand

Facts that bear on releasing, all checked on 2026-12-11:

- Six files hold the version: `app/nsh.json` (next to `"build"`, and as the version its `"dependencies"` require of `toolup-native`), `app/nsh.lock`, both `Cargo.toml` and both `Cargo.lock`. `scripts/version.sh` keeps them equal, and CI checks that they agree. NSH reads a dependency without a requirement as `*`, which accepts no prerelease, so `nsh package` refused `0.4.0-rc.1` until `nsh.json` named the version. Before PR 3 they held 0.0.0 with build 1; PR 3 set 0.1.0 with build 2, the version of the first release, 0.2.0 has build 3, 0.3.0 build 4, and the rehearsal's 0.4.0-rc.1 and 0.4.0-rc.2 builds 5 and 6. On crates.io, `toolup` is a 0.0.1 placeholder.
- The app id was `com.example.toolup` and is now `com.fengmk2.toolup`. The app's icon is `app/icon.svg`; `scripts/icon.sh` draws it into the PNG that `nsh.json` names. It came after 0.1.0, which shows the system's generic icon. `CHANGELOG.md` arrives with PR 3. The app does not show its own version anywhere. The terminal host ignores command-line arguments, so `toolup --version` does not exist.
- Packaging: the terminal app's packaging prototype ran on all three platforms. On Linux it proved that zig can link against glibc 2.17 and that a static musl build works, and the package started in images of 14 distributions (section 2 of `prototypes/README.md`). `package.yml` packages the windowed app in CI, and the window opened on all three platforms (PR 3). The Linux window is 1200×800; before `nsh.json` set a size it was 390 wide. On Windows, the job first runs the Inno Setup installer that NSH compiles, which installs into `%LOCALAPPDATA%\Programs\Toolup`, then starts the installed app.
- Features: on macOS, both the windowed app and the terminal app scan, check for updates and run tasks. On Linux and Windows, CI scanned the runners with the real core, and on 2026-12-24 the released 0.9.0 installed, updated and uninstalled tools on GitHub's Linux and Windows runners, in the window and in a terminal.
- Of the catalog's 14 tools on Windows: bat, fd, gh, jq and ripgrep install through WinGet, which the core does not implement, so task planning refuses them (`Refusal::SourceNotReady`); git, node and rustup have no install method that works without admin rights; the remaining 6 use a script, cargo, npm or uv.
- Self-update does not exist yet: `app/nsh.json` has no `updater`.
- The repository has been public since 2026-12-11, on a GitHub Free account. While it was private, this month's runs used up the 2000 free minutes, and GitHub stopped starting jobs. Public repositories run on standard runners without counting minutes, and they get environment protection rules and build attestations.

## Blockers for all platforms

**Must fix before the release:**

| Blocker | Platform | Work |
|---|---|---|
| No self-update | All | Generate the update manifest key; see "Self-update" |
| No WinGet support, so 5 tools cannot install | Windows | Implement WinGet install, update and uninstall in the core |
| The app has never run a task on Linux or Windows | Linux, Windows | On the runners, with a temporary home directory, run a real install, update and uninstall through each source |

**Can ship, at a cost:**

- The Windows program and installer are unsigned. When a user downloads one in a browser and runs it, SmartScreen blocks it until the user clicks "More info" and then "Run anyway". The rehearsal will show whether SmartScreen also blocks files that the install script or Scoop downloads.
- The Linux windowed app needs GTK 4.14 or later: Ubuntu 24.04 and later, Debian 13, and Fedora 40 and later work; Ubuntu 22.04 (GTK 4.6) and Debian 12 (GTK 4.8) do not, and users there can only use the terminal app. I found nothing on whether NSH's AppImage bundles GTK; the first packaging run will show.
- Only CI has seen the terminal app in a Windows console. On 2026-12-12 `package-tui.yml` started it in a console of its own on the `windows-2025` image and read that console's screen ([run 48995699059](https://github.com/fengmk2/toolup/actions/runs/48995699059)): the title, the row of tabs and the empty tool list while the first scan ran, with the box-drawing characters intact. Ctrl+C, put into the console's input, ended it with exit code 0. The 0.5.0 Release run checked the released package the same way on 2026-12-13 ([run 49097388216](https://github.com/fengmk2/toolup/actions/runs/49097388216)). Nobody has used it in Windows Terminal or over SSH, and nothing has run on Windows arm64.
- The macOS terminal app's x86_64 package builds on the `macos-15-intel` runner. GitHub says it is the last x86_64 macOS runner and retires with the macOS 15 image in fall 2027; after that, the build has to cross-compile.

## Scope of 0.6.0

| Platform | Windowed app | Terminal app |
|---|---|---|
| macOS | One universal package (Apple silicon and Intel) | arm64, x86_64 |
| Linux | x86_64, aarch64; needs GTK 4.14 and glibc 2.39 | x86_64, aarch64, each as a glibc 2.17 build and a musl build |
| Windows | x86_64 | x86_64 |

0.1.0 to 0.3.0 have only the windowed app: one universal package on macOS, x86_64 and aarch64 on Linux, and x86_64 on Windows. 0.4.0 adds the terminal app for macOS and for Linux with glibc 2.17. 0.5.0 adds it on Windows, and 0.6.0 adds the musl build for Linux. Windows arm64 waits: nobody has run NSH there, and `windows-11-arm` would need a first build of its own and another cache.

0.6.0 also adds three features the apps need on Windows, development work beyond the release process:

- Install, update and uninstall through Scoop, one of the Windows sources in section 10 of the product design. No catalog recipe uses Scoop yet.
- Official binaries that come as zip archives, as most Windows releases do. Direct installs read only `.tar.gz` today.
- The PATH setting on Windows. On macOS and Linux the settings page adds a line to a shell profile; Windows keeps the user's PATH in the registry.

The terminal app's settings page also gains the command that updates it: `brew upgrade toolup`, `scoop update toolup`, or the install script's line.

The Linux windowed app builds on `ubuntu-24.04` and so needs glibc 2.39. `ubuntu-latest` is now 26.04, and a build there would need glibc 2.43. The windowed app links the system's GTK, and nobody has tried the prototype's zig linking, used for the terminal app, on the windowed app.

The release notes of 0.1.0 to 0.3.0 mark Linux and Windows as previews. I suggest keeping that until tasks on those platforms have run on real users' machines for a round.

## Version numbers

- SemVer, with tags written `v0.1.0`. Before 1.0, a minor version bump may carry breaking changes.
- The six files keep the same version, and each release raises `build` in `app/nsh.json` by one. NSH uses `build` to tell which signed package is newer. `scripts/version.sh` changes all six at once, and CI checks that they agree.
- The catalog keeps its own versions, taken from the time of publishing (RFC 0001). The app and the catalog release separately, and the `format` field in tool files keeps them compatible: when a file has a newer format, an older app falls back to its own built-in copy.
- `toolup` on crates.io stays the 0.0.1 placeholder and does not follow app releases.

## Release files

File names follow `<name>-<version>-<system>-<arch>.<extension>`, the pattern `nsh update-manifest` requires. The windowed app is `Toolup`, the terminal app is `toolup-tui`, and the musl build is `toolup-tui-musl`. Case alone (`Toolup` and `toolup`) cannot tell the two apps apart: the Windows and macOS file systems ignore case by default, so two files downloaded into the same directory would overwrite each other.

| File | Contents |
|---|---|
| `Toolup-0.4.0-macos-universal.zip` | The `.app`, signed and notarized, with the notarization ticket stapled |
| `Toolup-0.4.0-linux-{x86_64,aarch64}.tar.gz` | Linux windowed app: the executable, the package and the `.desktop` file |
| `Toolup-0.4.0-windows-x86_64.zip` | Windows windowed app: `Toolup.exe` and the package |
| `Toolup-0.4.0-windows-x86_64-setup.exe` | Installer for the Windows windowed app: compiled by Inno Setup, installs into `%LOCALAPPDATA%\Programs\`, needs no admin rights |
| `toolup-tui-0.4.0-macos-{aarch64,x86_64}.tar.gz` | macOS terminal app, signed and notarized |
| `toolup-tui-0.4.0-linux-{x86_64,aarch64}.tar.gz` | Linux terminal app, glibc 2.17 |
| `toolup-tui-musl-0.4.0-linux-{x86_64,aarch64}.tar.gz` | Linux terminal app, statically linked with musl |
| `toolup-tui-0.4.0-windows-x86_64.zip` | Windows terminal app. NSH produces a `tar.gz`, and the workflow repacks it as a zip |
| `latest.json`, `latest.json.sig` | The windowed app's update manifest and its signature |
| `notes.md`, `notes.zh.md` | Text shown in the update prompt |
| `SHA256SUMS` | The SHA-256 of each file above |
| `install.sh`, `install.ps1` | Install scripts |

NSH's update manifest picks a file for each machine by `<system>-<arch>` (for example `linux-x86_64`), and one key maps to one file. The terminal app has no manifest, since it does not update itself; otherwise its glibc and musl builds would each need one.

The first manifest run has to show whether the `universal` zip can serve both the `macos-aarch64` and `macos-x86_64` keys. If it cannot, upload the same zip twice, once under each architecture's name.

## Signing and notarization

**macOS, for now: unsigned.** The package carries only the ad hoc signature that NSH adds. Apple silicon requires at least an ad hoc signature, so the app runs. Whether Gatekeeper blocks it depends on whether the file has the quarantine attribute:

- A zip downloaded in a browser has the quarantine attribute, and Gatekeeper blocks the extracted `.app` the first time it opens. From macOS 15, the user clicks "Open Anyway" in System Settings > Privacy & Security, or runs `xattr -dr com.apple.quarantine /Applications/Toolup.app`. The README's Install section spells out this step. The release notes of 0.1.0 did too, and from 0.2.0 they leave it out.
- Files downloaded with `curl` have no quarantine attribute. Gatekeeper does not block the terminal app that `install.sh` installs, the windowed app that `install.sh --app` installs, or a new version that self-update downloads.
- Homebrew adds the quarantine attribute to apps that casks download, and Homebrew 5.0 removed `--no-quarantine`, so Gatekeeper would block a windowed app from the cask on first open too. The cask in this repository removes the attribute after install, in `postflight_steps` (the form Homebrew 7 requires in place of a `postflight` block), so the app opens like one from `install.sh --app`. Homebrew checks the zip's SHA-256 before that step runs. The terminal app from the formula never gets the attribute.

**macOS, once we sign.** Join the Apple Developer Program (99 US dollars a year) and get a Developer ID Application certificate. The workflow takes four steps:

1. `nsh package --target macos --arch universal --sign "Developer ID Application: …"`.
2. Submit for notarization with `xcrun notarytool submit --wait`, using an App Store Connect API key as the credential.
3. Staple the notarization ticket to the `.app` with `xcrun stapler staple`, so machines without a network can verify it offline.
4. Check the result with `codesign --verify --deep --strict` and `spctl --assess`.

Notarization requires a signature with the hardened runtime and a timestamp. NSH's signing code lives in the `nsh` command, and I have not seen the arguments it passes, so the first packaging run has to check this. If the signature falls short, the workflow re-signs with `codesign` itself. The terminal app's executables get signed with the same certificate and go to notarization in a zip.

What staying unsigned costs: from macOS 15, users can no longer open a blocked app by Control-clicking it; they have to allow it in System Settings > Privacy & Security. Homebrew 5.0 removed `--no-quarantine` and announced that from 2026-09-01 it disables casks that fail the Gatekeeper check (see References). That rule covers Homebrew's own casks: in Homebrew 7.0.21, `brew audit` runs the signing check only for official taps or with `--signing`, and no style rule stops a third-party cask from removing the attribute.

**Windows: unsigned (decided 2026-12-12).** The options, for when we sign:

- Azure Artifact Signing: 9.99 US dollars a month, but individual developers must be in the US or Canada; organizations from more countries qualify.
- An OV certificate: individuals can buy one. The private key has to live on a hardware token or in the CA's cloud signing service, and CI can only sign with the latter.

"Blockers for all platforms" covers what leaving Windows unsigned costs. If we sign later, `build` in `app/nsh.json` goes up by one as usual, and existing installs get the signed version through self-update.

**Linux.** Linux has no common signing mechanism. Users can check downloads against `SHA256SUMS`. With the repository public, the workflow generates build attestations with `actions/attest-build-provenance`, and users can run `gh attestation verify` to confirm that a file came from this build of this repository. On the GitHub Free plan, build attestations work only in public repositories.

**The update manifest key.** `nsh keygen toolup-updater` generates an Ed25519 key pair. The public key goes into `updater.publicKey` in `app/nsh.json`. The private key goes into a GitHub environment secret, with an offline backup. If we lose the private key, installed apps cannot recognize new manifests, and users have to reinstall by hand.

The workflow's secrets all live in the GitHub environment `release`, which allows only `main`:

- The Developer ID certificate (`.p12`) and its password
- The App Store Connect API key (`.p8`), its key id and its issuer id
- The update manifest's private key

Updating the tap and the bucket needs no extra token: both live in this repository, and the workflow commits with its own `GITHUB_TOKEN`.

## Release steps

### 1. The release PR

- `scripts/version.sh 0.4.0` sets the version and raises `build` by one.
- `CHANGELOG.md` gets a `## 0.4.0 - <date>` section, in English. The Chinese notes go in `release-notes/0.4.0.zh.md`. The update prompt shows one of the two, by system language.
- Merge into `main` once CI passes.

### 2. Build (merging the release PR starts `release.yml`)

The workflow runs in the environment `release` and accepts only `main`. A push to `main` starts it when the push changes the version in `app/nsh.json`. A person can also start it by hand with the version, to build the draft again after a failed run. It first checks that:

- the six files agree on the version, and a run started by hand names that version;
- `CHANGELOG.md` has a section for it;
- the tag `v0.4.0` does not exist yet.

If any check fails, it creates nothing. Then it packages in parallel:

| Job | Runner | What it does |
|---|---|---|
| macOS windowed app | `macos-latest` (arm64) | Package with `--arch universal`, sign, notarize, staple, zip |
| macOS terminal app, arm64 | `macos-latest` | `nsh package --target tui`, later signed and notarized |
| macOS terminal app, x86_64 | `macos-15-intel` | The same. `nsh package --target tui` builds only for the host |
| Linux windowed app | `ubuntu-24.04`, `ubuntu-24.04-arm` | Install `libgtk-4-dev`, then `nsh package --target linux` |
| Linux terminal app | `ubuntu-24.04`, `ubuntu-24.04-arm` | `nsh package --target tui` with zig as the linker (glibc 2.17); later also the prototype's `musl.sh` |
| Windows windowed app and terminal app | `windows-latest` | `nsh package --target windows` and `--target tui`. When Inno Setup 6 is on the machine, `nsh package` also writes `Toolup.iss` and compiles it into `Toolup-setup.exe` (`PrivilegesRequired=lowest`). `windows-latest` comes with Inno Setup |

In the prototype, a first build took 12 to 18 minutes on Linux and 21 to 35 minutes on Windows; with a restored cache, it took 1.5 to 3.5 minutes on Linux and 3 minutes on Windows. Each platform's build directory compresses to about 1 GB, and GitHub caps each repository's cache at 10 GB, so with more jobs we have to choose what to cache.

### 3. Draft and smoke tests

Since 2026-12-14 `release.yml` installs the terminal app from the gathered files with the install scripts before it creates the draft: `install.sh --app` on both macOS runners and both Linux runners, the musl build in Alpine on the Linux runners, and `install.ps1` on Windows. Each starts the installed app in a terminal and waits for its first screen. A failure leaves no draft. From the release after 0.9.0, `release.yml` also calls `app-tasks.yml` before the draft: it installs, updates and uninstalls tools in the gathered apps, in the window and in a terminal, on Linux and Windows. The list below is the full plan.

- Gather every file and write `SHA256SUMS`.
- Run `nsh update-manifest --key … --notes notes.md --notes zh=notes.zh.md --base-url https://github.com/<repo>/releases/download/v0.4.0 --out latest.json` over the windowed app's update archives, to produce the manifest and its signature. `--base-url` points at this release's own address, which later releases cannot move.
- Generate build attestations while the repository is public.
- Create the draft with `gh release create v0.4.0 --draft --target <commit>` and upload every file. The body comes from this version's CHANGELOG section.
- Smoke-test, downloading from the draft:
  - On each platform, install the terminal app with the install script, start it in tmux (a console on Windows), and check the first screen, key presses and quitting. On Linux, install it in several distribution containers with the prototype's `ci-run.sh`.
  - On each platform, start the windowed app once, confirm the process stays alive, and save a screenshot to the job's artifacts. Linux uses xvfb.
  - On macOS, run `spctl --assess` and `xcrun stapler validate` on the windowed app.

Users cannot see a draft, and `releases/latest` does not point at one. If something goes wrong up to here, delete the draft, fix the problem and start `release.yml` by hand; nothing has gone out.

### 4. Publish

No workflow publishes a draft. Once its checks pass, `gh release edit v0.4.0 --draft=false --latest` publishes it, as 0.8.0 was. Up to 0.7.0 a maintainer clicked "Publish release" on the draft's page, which does the same. From then on:

- `releases/latest/download/…` points at the new version;
- the install scripts install it;
- installed windowed apps find it through self-update.

We never delete a published version. If it has a problem, release a patch version such as 0.2.1, because the install scripts, Homebrew, Scoop and installed apps may already point at it.

### 5. After publishing (`release-published.yml`, started by the release event)

From the release's `SHA256SUMS`, the workflow generates these files and commits them to `main` in this repository. Since 2026-12-12 it writes the two Homebrew files with `.github/scripts/homebrew.sh`, and from 0.6.0 the Scoop manifests, in this repository like the tap (decided 2026-12-12), with `.github/scripts/scoop.sh`. On `windows-latest` it installs Scoop, adds a bucket of the new manifests, installs both apps through it and starts each:

| File | Contents |
|---|---|
| `Formula/toolup.rb` | Terminal app: macOS on both architectures, the glibc build on both Linux architectures |
| `Casks/toolup.rb` | macOS windowed app, with `auto_updates true` since the app updates itself |
| `bucket/toolup.json` | Windows terminal app, command `toolup` |
| `bucket/toolup-app.json` | Windows windowed app: creates a Start menu shortcut and stays off PATH |

Before committing, the workflow checks the generated Ruby files with `brew style`, puts them in a tap of their own on each runner, and runs the README's commands (`brew tap` with a URL, `brew trust`, `brew install` by short name) on macOS (`macos-latest` and `macos-15-intel`) and Linux (`ubuntu-24.04` and `ubuntu-24.04-arm`): the formula, `brew test` and the `toolup` on PATH everywhere, and on macOS the cask, which must leave no quarantine attribute and open a window. A pre-release, such as 0.4.0-rc.3, stops after these installs, so the tap keeps the latest release. A run started by hand for an older version leaves a newer tap alone. The first run, for 0.4.0-rc.3 on 2026-12-12 ([run 48940074405](https://github.com/fengmk2/toolup/actions/runs/48940074405)), passed on all four runners (Homebrew 7.0.17 to 7.0.20). On macOS, Homebrew's download carried the quarantine attribute and the installed `Toolup.app` did not, and the app opened a window on both processors. The workflow's `permissions` grant `contents: write`. Commits pushed with `GITHUB_TOKEN` do not start CI. If `main` later requires PRs, this step opens a PR instead.

Users install like this:

```bash
brew tap <owner>/toolup https://github.com/<owner>/toolup
```

```bash
brew trust <owner>/toolup
```

```bash
brew install toolup
```

```bash
brew install --cask toolup
```

The repository name does not start with `homebrew-`, so `brew tap` needs the repository URL. Homebrew 7 (7.0.21 checked) loads a formula or cask by its short name only from a tap in `brew trust`'s list; without it, only `brew install <owner>/toolup/toolup` for the formula works, and no cask does. With both packages named `toolup`, `brew install toolup` installs the formula, and the windowed app needs `--cask`. Homebrew clones the whole repository, which packs to under 500 KB today.

On Windows:

```powershell
scoop bucket add toolup https://github.com/<owner>/toolup
scoop install toolup
```

Scoop looks for manifests in the repository's `bucket/` directory.

## Install scripts

macOS and Linux:

```bash
curl -fsSL https://github.com/<owner>/toolup/releases/latest/download/install.sh | sh
```

1. Detect the system, the architecture and the C library (musl when `/lib/ld-musl-*` exists), and pick a package.
2. Download that package and `SHA256SUMS`, check the SHA-256, and stop on a mismatch.
3. Extract the terminal app into `~/.local/share/toolup/self/` and link `~/.local/bin/toolup` to it. The directory name carries no version; running the script again replaces the whole directory.
4. With `--app`: on Linux, extract the windowed app into `~/.local/share/toolup/app/` and put the `.desktop` file in `~/.local/share/applications/`; on macOS, put `Toolup.app` in `~/Applications/`.
5. When `~/.local/bin` is not on PATH, print the line to add, and leave the user's files alone.

Windows:

```powershell
irm https://github.com/<owner>/toolup/releases/latest/download/install.ps1 | iex
```

This script installs only the terminal app: it extracts into `%LOCALAPPDATA%\toolup\self\`, adds that directory to the user's PATH, and says what it changed. The windowed app installs from the release's `-setup.exe`, which creates its own Start menu shortcut and uninstall entry.

Neither script needs admin rights. Both accept `TOOLUP_VERSION=0.6.0` to pick a version. Running one again installs the latest version over the old one, which is how a terminal app from a script updates: it does not update itself.

Downloads from GitHub are slow in mainland China, and 0.6.0 does not address that. Later, the scripts could accept a download URL prefix.

## Self-update

A version can only update itself with the abilities it shipped with. 0.1.0 and 0.2.0 have none, so their users download 0.3.0 or later by hand. 0.3.0 has what this section describes for the windowed app. The terminal app does not update itself (decided 2026-12-12).

**Configuration.** `app/nsh.json` has, since 2026-12-12:

```json
"updater": {
  "github": "fengmk2/toolup",
  "publicKey": "0rtd0EOCvHtJonItVR122w9r/5ARaNS1Liq5Q748luE="
}
```

`nsh keygen` made the key pair. The secret half is the secret `UPDATE_KEY` of the environment `release`, which takes `main` alone, and a copy the maintainer keeps offline. NSH refuses a manifest that is not signed once `publicKey` is set, and requires the key for `url` and `channels`. The terminal app has no manifest.

**When to check.** The windowed app checks at startup and once a day, with NSH's `promptForUpdate` in its quiet form: it shows a prompt only for a version the user did not skip. The settings page shows the app's version and build and a "Check for updates" button, whose check reports every outcome. A development run (`nsh run`, `nsh test`) has no version and checks nothing.

**The manifest.** With an `updater`, `nsh package` writes beside each package the archive an installed app updates from, named `Toolup-<version>-<os>-<arch>`. `package.yml` keeps it in `dist/update`. `release.yml` signs `latest.json` over these archives with `nsh update-manifest --base-url https://github.com/fengmk2/toolup/releases/download/v<version>`, and uploads the archives, the manifest and its signature with the packages. Two things decided the details, both seen on 2026-12-12 with NSH 0.9.0 on an Apple silicon Mac:

- The app takes the archive of its `<os>-<arch>`, `macos-aarch64` or `macos-x86_64`. For the universal build `nsh package` writes the same archive under both names, 22 MB each. On Linux and Windows the update archive has the name of the package people download, and `release.yml` checks that the two are the same file.
- The updater refuses the `ditto` zip that people download: unpacked by the updater, the bundle fails `codesign --verify` ("a sealed resource is missing or invalid"). NSH's own `.tar.gz` installs, and `codesign` accepts the result.

**How to update.** When a new version exists, NSH's update prompt asks the user. Once they agree, the app downloads it, checks the signature and the SHA-256, and replaces itself:

| Installed with | Update |
|---|---|
| A zip or installer from a release, or `install.sh --app` | The app replaces itself: the whole `.app` on macOS, the whole directory on Linux, and the directory's files one by one on Windows (NSH's approach, since Windows does not allow renaming the directory of a running program) |
| The Inno Setup installer (Windows windowed app) | The same. The version that the uninstall entry shows under the system's "Installed apps" stays the same until the next install from an installer |
| Homebrew cask (windowed app) | The app replaces itself. The cask declares `auto_updates true`, so Homebrew does not compete with it |
| Homebrew formula (terminal app) | No replacement: the terminal app never looks for an update, and `brew upgrade toolup` installs the next version |
| The install script (terminal app) | No replacement; running the script again installs the next version, and the settings page shows its line |
| Scoop | No replacement; the app suggests `scoop update toolup` or `scoop update toolup-app` |
| A location the user cannot write to | No replacement; the app links to the download page. NSH handles this case itself |

The executable's path tells the install method: under Homebrew's `Cellar/` means the formula, and under `scoop\apps\` means Scoop.

**Checked on 2026-12-12.** On an Apple silicon Mac, a 0.2.0 build pointed at a local server with a test key asked for `latest.json` and `latest.json.sig` at start. NSH's updater crate, given that build's configuration, refused the manifest when a byte changed after signing and when the signature was missing, took 0.2.1 from the signed one, checked the archive's SHA-256 and installed it over the 0.2.0 build. For 0.3.0 the Release workflow signed `latest.json` with `UPDATE_KEY`. Before publishing, the same crate, given the configuration inside the 0.3.0 app, refused a changed manifest and an unsigned one, offered 0.3.0 to a 0.2.0 configuration on all five platform keys, matched every archive's SHA-256 and installed the macOS archive over the app from the downloadable zip. After publishing, the check passed again with the manifest from `releases/latest/download/` and the archives from the manifest's addresses. Nobody has seen the prompt yet, and no update has run on Linux or Windows.

**The rehearsal (2026-12-12).** 0.4.0-rc.1 had `updater.url` set to rc.2's manifest, `releases/download/v0.4.0-rc.2/latest.json`, and rc.2 went back to `github`. Both went out as prereleases, so `releases/latest` stayed on 0.3.0. The [Update rehearsal](../.github/workflows/update-rehearsal.yml) workflow (`gh workflow run update-rehearsal.yml -f from=0.4.0-rc.1 -f to=0.4.0-rc.2`) installed rc.1 on macOS, Linux x86_64, Linux aarch64, and Windows from the installer and from the zip. Each job turned on NSH's automatic updates in the app's data directory (`updates/prompt.json`), since nobody can answer the prompt there, and started the app. Its check at start downloaded rc.2 and staged it. The job then quit the app as a user does (`NSRunningApplication.terminate()` on macOS, SIGTERM on Linux, closing the window on Windows), found rc.2 on disk and started it. On macOS `codesign --verify --deep --strict` accepted the updated app, and on Windows the installer's `unins000.exe` stayed. All five passed in [run 48935379755](https://github.com/fengmk2/toolup/actions/runs/48935379755). The prompt window, with its notes and buttons, still needs a person: open rc.1 with automatic updates off, and it offers rc.2.

**The rehearsal since 0.5.2.** From 0.5.2 the app offers an update in a card of its own and no longer calls NSH's prompt, so `updates/prompt.json` has no effect. The first run from 0.6.0 to 0.7.0 waited for a log line that 0.6.0 never writes, and failed on all five ([run 50948078690](https://github.com/fengmk2/toolup/actions/runs/50948078690)). The workflow now presses the card's Update through the platform's accessibility API: AXPress on macOS, AT-SPI on Linux, UI Automation on Windows. It waits for "Restart to update", quits the app and checks the version on disk as before. The next run passed on all five ([run 50995899878](https://github.com/fengmk2/toolup/actions/runs/50995899878)).

**The terminal app.** NSH 0.9.0's terminal host compiles in the update code (`nsh-tui-host` enables the `dev` feature of `nsh-platform-tui`, which includes `updater`), and the terminal app never calls it: `updatesItself()` in `app/src/selfUpdate.ts` is false when `platform.idiom` is `terminal`. Nobody has seen NSH's update prompt in a terminal.

## When something fails

| Case | What to do |
|---|---|
| Packaging or signing fails | Fix it and start `release.yml` by hand: the fix keeps the version, so merging it starts nothing. No draft exists yet |
| Notarization rejects the package | `xcrun notarytool log <id>` shows why. The usual causes are a missing hardened runtime or an unsigned executable inside the package |
| The draft's smoke tests fail | Delete the draft, fix the problem, and start `release.yml` by hand |
| A published version has a problem | Release a patch version. Do not delete published versions |
| The commit that updates the tap fails after publishing | Rerun `release-published.yml`, which touches only those four files |
| The Developer ID certificate leaks | Revoke it in Apple's developer portal and get a new one. Gatekeeper will block the published versions, so release them again with the new certificate |
| The update manifest's private key leaks | Release a new version with a new public key. Installed older apps still trust the old key, and while the key is out, someone else can push updates to them; this scheme cannot stop that |

## Before 0.6.0

This list started as "Before 0.4.0". 0.4.0 shipped on 2026-12-12 with items 7 to 9 done for macOS and Linux. 0.5.0 (2026-12-13) takes the Windows terminal app of item 8; what remains is for 0.6.0.

1. ~~Settle what the summary leaves open.~~ Settled on 2026-12-12.
2. ~~Before making the repository public, scan the commit history with a tool such as gitleaks.~~ Scanned and made public on 2026-12-11. Every commit's author name and email are now visible.
3. ~~Replace the app id~~ (now `com.fengmk2.toolup`), ~~add an app icon~~ (`app/icon.svg`), ~~and show the version on the settings page~~.
4. ~~Implement WinGet in the core.~~ 0.2.0 has it, and CI installs, updates and uninstalls jq through WinGet. Run real tasks through each source on Linux and Windows runners.
5. ~~Package the windowed app for all three platforms in CI, start it once and take a screenshot.~~ [package.yml](../.github/workflows/package.yml) does it, and `release.yml` calls it. Signing comes with item 1's decisions.
6. ~~A version script, a CI check and `CHANGELOG.md`.~~ Added in PR 3.
7. ~~Generate the update manifest key and wire up self-update in the windowed app~~ (2026-12-12, shipped in 0.3.0), ~~and in the terminal app~~ (dropped on 2026-12-12: the terminal app does not update itself).
8. Write `release.yml` (PR 3 added an unsigned, windowed-only version, started by merging a release PR), ~~`release-published.yml`~~ (2026-12-12, for Homebrew; the Scoop bucket on 2026-12-14), ~~`install.sh` and `install.ps1`~~ (2026-12-14, in `scripts/`), and move the prototype's Linux packaging scripts into their permanent place (~~`zig-link.sh`~~ moved to `.github/scripts` on 2026-12-12, ~~`musl.sh`~~ on 2026-12-14). On 2026-12-14 `package-tui.yml` gained the musl build and `release.yml` the installs from the scripts, before the draft; both run for the first time with 0.6.0. ~~Package the terminal app for macOS and Linux~~ ([package-tui.yml](../.github/workflows/package-tui.yml), 2026-12-12) ~~and Windows x86_64~~ (2026-12-12, as a zip). A first Windows build took 19 minutes, and one from the cache 2.5. The zip holds a fresh copy of NSH's tar.gz: the core writes WinGet's `Microsoft.Management.Deployment.winmd` beside the program before its first WinGet read, so the folder the check ran the app from has one more file. ~~Set up the environment `release`~~ (2026-12-12: `main` only, with `UPDATE_KEY`), and add the signing secrets when signing comes.
9. ~~Rehearse with two prereleases first: `0.4.0-rc.1` and `0.4.0-rc.2`.~~ Done for the windowed app on 2026-12-12; see "The rehearsal" under Self-update. The terminal app needs none, since it does not update itself. A prerelease never becomes `latest`, so neither the install scripts nor installed apps can see it. When packaging rc.1, point its three manifest addresses at rc.2's fixed address (`releases/download/v0.4.0-rc.2/…`), install rc.1 on each platform, and see whether it updates to rc.2. Release 0.4.0 once the rehearsal passes. 0.3.0 shipped without this rehearsal: its signed manifest and archives were checked before and after publishing, and installed on macOS only (see "Checked on 2026-12-12").
10. ~~Add the Windows features of "Scope of 0.6.0" to the apps: tasks through Scoop, zip archives for official binaries, and the PATH setting on Windows. Show the command that updates the terminal app on its settings page.~~ Done on 2026-12-14. Tests and clippy for Windows check them; nobody has run them on a real Windows machine yet. The settings page names `brew upgrade toolup`, `scoop update toolup`, or the install script's line, and the releases page for a terminal app from a release. The desktop app from Scoop does not update itself and names `scoop update toolup-app`.

## Found along the way

GitHub's documentation says private repositories on the Free plan cannot use environment protection rules (required reviewers, deployment branch limits). On 2026-12-11 the catalog's environment `catalog` got an "only `main`" rule, and the API read the rule back, but nobody verified that it took effect while the repository was private. The workflow has its own `if: github.ref == 'refs/heads/main'`, and npm checks only the workflow file name and the environment name. The repository went public the same day, so the rule now takes effect, and the environments can add required reviewers.

## Out of scope

- Mac App Store, Microsoft Store, Flathub, homebrew-core, winget-pkgs.
- deb, rpm and AppImage: installing a deb or rpm needs admin rights, unlike everything else Toolup installs. AppImage waits until we have seen the first packaging run.
- Command-line mode (`toolup list --json`), planned for v1.1.
- Delta updates: `nsh update-manifest --previous` can generate patches. Revisit once a second version exists.
- Toolup listing itself in the catalog and managing its own installs: later.

## References

- `nsh package --help` and `nsh update-manifest --help` (NSH 0.9.0), and the source of the `nsh-updater` 0.9.0 crate (`lib.rs`, `install.rs`)
- [Removing support for `--no-quarantine` for casks (Homebrew/brew#20755)](https://github.com/Homebrew/brew/issues/20755)
- [Why casks gets deprecated because of gatekeeper check (Homebrew discussion #6482)](https://github.com/orgs/Homebrew/discussions/6482)
- [What Homebrew 5.0.0 means for your Mac fleet](https://workbrew.com/blog/homebrew-5-0-0)
- [Code signing options for Windows app developers (Microsoft)](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options)
- [Using artifact attestations to establish provenance for builds (GitHub)](https://docs.github.com/actions/security-guides/using-artifact-attestations-to-establish-provenance-for-builds)
- [GitHub Actions: macOS 13 runner image is closing down](https://github.blog/changelog/2025-09-19-github-actions-macos-13-runner-image-is-closing-down/)
- [Deployments and environments (GitHub)](https://docs.github.com/actions/reference/deployments-and-environments)
