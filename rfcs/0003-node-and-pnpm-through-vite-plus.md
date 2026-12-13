# RFC 0003: Node.js and pnpm through Vite+, or a second method

- Status: accepted, implemented for 0.5.0. Extended to npm, Yarn and Bun on 2026-12-13, and the scan goes by `vp env current` since the same day (see "Addendum")
- Date: 2026-12-13
- Related: [product-design.md](../product-design.md) sections 7.1 (the rules for choosing a method), 7.3 (installations from another source) and 10 (v1 leaves out "letting the user pick an install method"), decision D1; [catalog/README.md](../catalog/README.md) "Recipes" and "Compatibility"; [RFC 0002](0002-release-process.md) "Scope of 0.6.0"

## Summary

Node.js and pnpm each get two install methods. When Vite+ is on the machine, Toolup offers one: Vite+ installs and manages them, through `vp env`. Without Vite+, the user picks one of two, with Vite+ selected: Vite+ (Toolup installs Vite+ first), or the second method. For Node.js the second method is Homebrew on macOS and Linux, and Windows has Vite+ alone; for pnpm it is pnpm's own script, the catalog's method today.

This changes the design in four places:

- The catalog lets a platform have several recipes. The first one is the recommended one.
- A new source, `vite-plus`, installs a tool through Vite+, and a recipe can take over from the others when the tools it requires are installed.
- The scan gives the Node.js and pnpm that Vite+ provides the source `vite-plus`, and Toolup updates them. Today the scan lists them as a version manager's and Toolup leaves them alone.
- The install confirmation asks for the method when more than one is on offer, in the windowed app and in the terminal app.

It also changes the product design: v1 left out letting the user pick a method (section 10, decision D1). Node.js and pnpm become the exception, as decision D18.

Decided by the maintainer (2026-12-12):

1. It ships in 0.5.0.
2. Node.js's second method is the platform's package manager.
3. Without Vite+, the Vite+ method is the recommended one and starts selected.
4. With Vite+ installed, a Node.js or pnpm from another source keeps working through its source, and the app marks it as not the recommended source. Its page offers the switch to Vite+ (section 7.3) when Toolup can uninstall the old one: a Homebrew `node`, a pnpm from pnpm's script. A version manager's Node.js (nvm, fnm, Volta) stays read-only, as today.

Decided by the maintainer (2026-12-13):

5. Windows has no second method for Node.js. WinGet's Node.js needs administrator rights (see "Where things stand"), which section 7.1 rules out, so on Windows Node.js installs through Vite+ alone.
6. Toolup offers no uninstall for the Node.js and pnpm that Vite+ provides. Vite+ downloads a version again on the next run of `node`, so removing versions does not take Node.js away. The page says so and names the two ways out: `vp env off node` prefers another Node.js, and uninstalling Vite+ removes them all.

## Where things stand

Checked on 2026-12-13 on an Apple silicon Mac, with Vite+ 1.10.0 and Homebrew 7.0.21.

**The catalog.** `node.toml` has one recipe, `unsupported` on all three platforms, because "the recipe is not decided yet". `pnpm.toml` installs with pnpm's script everywhere. `vite-plus.toml` installs with Vite+'s script (`curl -fsSL https://vite.plus | bash`, `irm https://vite.plus/ps1 | iex`). A tool has exactly one recipe for each platform, and the check enforces it: Toolup 0.4.0 refuses a file with two recipes for a platform ("2 recipes for macos: a platform has one") and keeps the file it was built with.

**`requires`.** Section 7.1 says the core queues a missing prerequisite before the tool and lists both in the confirmation. The core does less: it refuses a plan whose recipe requires a missing tool (`Refusal::Requires`), and the app says to install that tool first.

**The scan.** An executable under Vite+'s directories (`~/.local/share/vite-plus/`, `~/.vite-plus/`, `AppData/Local/vite-plus/`) belongs to the version manager `vp`, with source `manager`. Toolup lists it and neither updates nor uninstalls it. An npm package installed into Vite+'s Node.js stays an npm package (`gemini` on this Mac).

**Vite+'s `vp env`**, rehearsed with `HOME` and `VP_HOME` pointing at empty temporary directories:

- `vp env setup` writes shims into `$VP_HOME/bin`: `node`, `npm`, `npx`, `pnpm`, `pnpx`, `yarn`, `bun` and others. Vite+'s install script hands over to `vp`, which sets these up.
- With no default configured, `node` runs the newest LTS (26.15.0) and `pnpm` the newest release (12.29.0). The first run downloads them.
- `vp env install lts` and `vp env install pnpm` download without running anything. `vp env install` with no version fails outside a project: "No Node.js version found in current project".
- `vp env default 24` stores the exact version, 24.24.0. `vp env default lts` stores the alias `lts`, which follows new LTS releases. `vp env default pnpm@latest` does the same for pnpm.
- `vp env current --json` gives the Node.js it would run: `version`, `source` (`lts`, `default`), `bin_path`, `installed`, and `mode`. `vp env list --json` lists the installed versions of Node.js and of each package manager, with `current` and `default`. `vp env list-remote --lts --json` lists the LTS releases and marks `latest_lts`.
- `mode` is `managed` in a fresh `VP_HOME`. `vp env off node` switches it to `system_first`, where the shims prefer a Node.js found elsewhere on PATH; `vp env on node` switches back. `vp env on pnpm` and `vp env off pnpm` do the same for pnpm. The maintainer's Mac runs Node.js in `system_first`.
- `vp env uninstall 26.15.0` removed the version `node` ran. The next `node --version` downloaded it again.
- With nothing downloaded, `vp env current --json` still names the version `node` would run, with `"installed": false`, and `vp env list --json` has empty lists. `vp env which pnpm` fails ("pnpm 12.29.0 is not installed") and downloads nothing.
- An exact default marks its version `"default": true` in `vp env list --json`, for Node.js and for pnpm. An alias marks none. `vp env default` prints the defaults as text only.
- With `VP_ENV_FORBIDDEN=1`, Vite+'s install script installs Vite+ without its Node.js management, and `vp env install` refuses: "Vite+ does not manage Node.js; it neither downloads nor uses a managed Node.js". pnpm gets the same refusal.

**Homebrew.** `node` is 26.15.0 and linked. `node@24` (24.24.0) is keg-only: its commands are not on PATH. `node` follows the newest Node.js release, which can be newer than the newest LTS. On the maintainer's Mac, devcontainer, nx and qwen-code depend on `node`, so `brew uninstall node` would refuse to run.

**WinGet.** `OpenJS.NodeJS.LTS` 26.15.0 is a WiX MSI with `Scope: machine` and `ElevationRequirement: elevatesSelf`. Toolup's WinGet tasks pass `--scope user`, so WinGet would find no installer; without that flag, Windows asks for administrator rights.

## Design

### The catalog

A platform may have several recipes. They are the methods the app may offer, and the first is the recommended one. A tool file with several recipes for a platform declares `format = 2`. Toolup 0.4.0 reads format 1 only, so it keeps the files it was built with: Node.js stays not supported there, and pnpm installs by script.

A new source, `vite-plus`, with one field, `component`: `node` or `pnpm`. Toolup runs `vp`'s commands, as it runs a package manager's:

| `component` | Install | Update | Uninstall |
| --- | --- | --- | --- |
| `node` | `vp env on node`, then `vp env install lts` | `vp env install lts` | None |
| `pnpm` | `vp env on pnpm`, then `vp env install pnpm` | `vp env install pnpm` | None |

`vp env on` makes the shims use Vite+'s copy even when another one is on PATH. A user who ran `vp env off node` sees `vp env on node` among the steps of the confirmation. Toolup sets no default: Vite+'s own (`lts` for Node.js, the newest pnpm) stays, and so does one the user set.

A new recipe field, `takes_over = true`: when every tool in the recipe's `requires` is installed, the app offers this recipe and no other. A `takes_over` recipe must come first and must have `requires`.

`node.toml` becomes:

```toml
format = 2
id = "node"
name = "Node.js"
# homepage, category, bins and description as today

[[recipe]]
platforms = ["macos", "linux", "windows"]
source = "vite-plus"
component = "node"
requires = ["vite-plus"]
takes_over = true
docs = "https://viteplus.dev/guide/env"

[recipe.reason]
en = "Vite+ installs Node.js without administrator rights, keeps it on the newest LTS, and switches versions per project."
zh = "Vite+ 不需要管理员权限就能安装 Node.js，让它保持在最新 LTS，并按项目切换版本。"

[[recipe]]
platforms = ["macos", "linux"]
source = "homebrew"
package = "node"
requires = ["homebrew"]
docs = "https://nodejs.org/en/download"

[recipe.reason]
en = "Node.js's download page lists Homebrew among the package managers. Homebrew's `node` follows the newest release."
zh = "Node.js 的下载页把 Homebrew 列为包管理器之一。Homebrew 的 `node` 跟着最新版本走。"

```

On Windows the `vite-plus` recipe is the only one, so a machine without Vite+ gets one method there too: Vite+, installed first.

`pnpm.toml` gets the same `vite-plus` recipe with `component = "pnpm"` in front of its three script recipes, and `format = 2`.

### The methods on offer

The core decides which recipes the app offers on a machine:

1. The core leaves out a recipe that is withdrawn, `unsupported` or `unavailable` while another one remains.
2. With `VP_ENV_FORBIDDEN=1` in Toolup's environment, it leaves out the `vite-plus` recipes, which `vp env` would refuse. A tool left with no recipe shows as not supported, with the `docs` link.
3. When a `takes_over` recipe has all of its `requires` installed, the core offers it alone.
4. Otherwise it offers every remaining recipe, the first one recommended.

"Installed" means the scan found an installation of the tool, from any source. On a machine with Vite+, Node.js and pnpm have one method, and the app shows them as today. A method whose `requires` Toolup cannot install, such as Homebrew, stays on offer: picking it gives today's "install Homebrew first".

A request to install names the recipe the user picked. A request without one takes the recommended recipe, so older callers keep working.

### Installing Vite+ along the way

When the user picks the Vite+ method and Vite+ is missing, the plan installs Vite+ first, by Vite+'s own recipe, then runs the `vp env` commands. The confirmation lists both, as section 7.1 describes for prerequisites. The PATH Toolup started with does not have Vite+'s `bin` yet, so the `vp env` steps name `vp` by its full path: `~/.local/share/vite-plus/bin/vp`, `%LOCALAPPDATA%\vite-plus\bin\vp.exe` on Windows. Steps that run `npm`, `cargo` or `uv` already fall back to a full path when PATH lacks the command.

Only `vite-plus` recipes queue their prerequisite this way in 0.5.0. Other recipes keep `Refusal::Requires`.

### The scan

`node`, `npm`, `npx` and `pnpm` executables in Vite+'s directories get the new source `vite-plus`, in place of `manager`. Other executables there keep their attribution: `vp` itself stays the Vite+ tool's, and npm packages stay npm's.

The scan runs no Vite+ shim: a shim downloads the version it resolves when that version is missing, so `node --version` could start a download of Node.js. The scan asks `vp`, from the home directory, where Vite+ uses the global default:

- `vp env current --json` names the Node.js the shims run there and says whether Vite+ has downloaded it; `vp env current pnpm --json` does the same for pnpm. Once Vite+ has downloaded that version, it is the installation's version.
- Until then the shim alone is no installation, and the tool is not installed. The report names the version the shim would download at its next run, and the tool's page shows it beside the install button.
- When `vp env current` does not answer, an installation that `vp env list --json` lists stays, of an unknown version, and one it does not list goes.
- `vp env list --json` gives only the exact defaults (see the update check). It lists every version Vite+ keeps, and does not say how each one came (see the addendum).

Until 2026-12-13 the scan took the installed versions from `vp env list --json`, the newest one when `vp env current` named one not downloaded.

With source `vite-plus`, the existing rules apply. When the offered method is Vite+, an installation of Node.js from Homebrew is not the recommended source, and its page offers the switch: the plan runs the Vite+ recipe's install, then `brew uninstall node`. Homebrew refuses while other formulae depend on `node`; the task then fails at that step and the Homebrew installation stays, beside the new one. Which one runs depends on PATH order, and the diagnostics page already shows it.

When `vp env current --json` reports `system_first` and another Node.js is on PATH, that other one runs. The scan marks the active installation as today, by what PATH resolves.

### The update check

For a `vite-plus` installation, the check reads the same `vp env list --json`:

- A version marked `"default": true` is an exact default the user set, such as `24.24.0`. The installation counts as held, like a uv tool installed with a version constraint: Toolup offers no update and says why.
- With no version marked, the default is an alias (`lts`, `latest`) or none, and Vite+ follows new releases itself. For Node.js, the latest version is the one `vp env current --json` names. For pnpm, it is the npm registry's, as `[latest]` in `pnpm.toml` says today. The installation is outdated when the latest version is newer than the installed one, and the update downloads it now instead of at the next run. Since the scan goes by `vp env current`, a new release of Node.js shows as a pending version of a tool that is not installed, and the install downloads it.

### The interface

The tool page and the install confirmation show the offered methods when there are two or more: each with its source and reason, the recommended one first and selected. The windowed app uses a radio group; the terminal app a list the arrow keys move through. With one method, both look as they do today.

A Node.js or pnpm that Vite+ provides shows "Vite+ manages this Node.js", an update when the check finds one, and no uninstall, with the two ways out of decision 6. A shim whose version Vite+ has not downloaded leaves the tool not installed, and its page says which version the shim would download and that the install downloads it now.

### Compatibility

- Toolup 0.4.0 and earlier keep their built-in `node.toml` and `pnpm.toml`, as "Compatibility" in the catalog's README describes for a higher `format`. The catalog can publish these files before 0.5.0 is out.
- A 0.5.0 app with a catalog from before this change sees Node.js as not supported, as today.

### Tests

In the core, with fake `vp`, `brew` and shims in a temporary home:

- Parsing and checking format 2: several recipes for a platform, `takes_over` first and with `requires`, `component` required for `vite-plus`.
- The methods on offer with and without Vite+, and with a withdrawn recipe.
- A plan for the Vite+ method without Vite+: Vite+'s install, then `vp env` by its full path.
- The scan of Vite+'s shims as source `vite-plus` without running them, and of a Homebrew Node.js beside them as not recommended.
- The update check with an alias default, with an exact default, and with `system_first`.
- `VP_ENV_FORBIDDEN=1`: Node.js offers Homebrew alone, and Windows offers none.

In CI, on macOS, Linux and Windows runners with a temporary home: install Vite+ and Node.js through a Toolup task, run `node --version`, then pnpm the same way, then the second method on a machine without Vite+.

## Steps

1. The catalog: format 2, `vite-plus` and `component`, `takes_over`, the checks, `catalog/README.md`.
2. The core: the methods on offer, the requested recipe, the Vite+ install queued before, the `vp env` commands.
3. The scan and the update check.
4. The interface, in the windowed app and the terminal app.
5. `node.toml` and `pnpm.toml`.
6. The product design: decision D18, and section 10's exception.

## Addendum: npm, Yarn and Bun (2026-12-13)

The catalog adds three tools on the same pattern. `component` also takes `npm`, `yarn` and `bun`, and an app that
meets a component it does not know marks the recipe as needing a newer app instead of refusing the file.

| Tool | Methods | Requires |
| --- | --- | --- |
| npm | Vite+ | `vite-plus`, `node` |
| Yarn | Vite+ | `vite-plus`, `node` |
| Bun | Vite+, then Bun's script (`curl -fsSL https://bun.com/install \| bash`, `irm https://bun.sh/install.ps1 \| iex`) | `vite-plus` |

npm and Yarn need a Node.js to run, and have no second method: each Node.js comes with an npm, and Yarn's
documentation installs Yarn per project through Corepack, which has no global install. The npm package `yarn` is
Yarn 1. Their latest versions come from the npm registry: `npm`, `@yarnpkg/cli-dist` and `bun`.

What Vite+ 1.10.0 did in a temporary home, with nothing configured:

- Its install script left Node.js 24.23.0 and pnpm 10.34.9 in `vp env list --json`: the installer used them to
  install Vite+'s own `vite-plus` package (its installation runtime, and the `packageManager` that
  `current/package.json` pins). `vp env current --json` named Node.js 26.15.0 as not installed, and the pnpm shim
  ran 12.29.0, which it downloaded at that run. The scan section first assumed empty lists on a fresh install, so
  with Vite+ alone Toolup 0.5.0 shows Node.js 24.23.0 and pnpm 10.34.9 through Vite+, each with an update.
  [voidzero-dev/vite-plus#3847](https://github.com/voidzero-dev/vite-plus/issues/3847) asked `vp env list` to leave
  them out or mark them. The pull request that answers it,
  [voidzero-dev/vite-plus#3848](https://github.com/voidzero-dev/vite-plus/pull/3848) (open on 2026-12-13), changes
  only the documentation: the list shows every version Vite+ keeps and does not record how each came, and
  `vp env current --json` says whether the selected version is installed. The scan has gone by `vp env current`
  since.
- `vp env current <manager> --json` answers under `package_manager` with `name`, `version`, `source`, `installed`
  and `mode`. On the fresh install it named pnpm 12.29.0, Yarn 4.19.0 and Bun 1.4.5 (`registry fallback`), none
  installed, and npm as `unknown`, with the source `Node.js bundled npm`.
- `vp env install npm` downloaded npm 12.2.3, and the `npm` shim still ran 11.21.3, the npm of Vite+'s Node.js.
  `vp env default npm@latest` made it run 12.2.3. So npm's install runs `vp env on npm`, `vp env install npm`, then
  `vp env default npm@latest`. A default that follows releases marks no version `default` in the list, so the
  installation is not held.
- `vp env install yarn` and `vp env install bun` downloaded Yarn 4.19.0 and Bun 1.4.5, and their shims ran those
  without a default.
- `vp env off npm` removed the `npm` shim from Vite+'s `bin`, and `vp env on npm` put it back.
- `vp env which <tool>` and `vp env default` print text only.

The scan gives the npm that comes with a Node.js, and Corepack's shims (`yarn`, `pnpm`), the source `manager`
named `Node.js`. They stay read-only: Homebrew's `node` copies its npm into Homebrew's `lib/node_modules`, and
Corepack, which Node.js 24 and earlier ship, lies inside the Node.js, so a switch would uninstall Node.js. Version
managers keep their own name (an nvm Node.js's npm stays nvm's). The scan
reads that npm's version from its `package.json`, and runs no Corepack shim, which may download a package manager
first. Vite+'s `npm` with no npm of Vite+'s own runs the npm of Vite+'s Node.js: the scan shows that one the same
way, once that Node.js is downloaded and the shims run it.

## Out of scope

- Choosing a Node.js version in Toolup. `vp env default` and `vp env pin` do that.
- Several methods for other tools. The format allows it; each tool needs its own decision.
