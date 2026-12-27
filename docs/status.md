# Status

What Toolup does today, what has been checked and where, and what is not built yet. A date says when a check
ran. [The README](../README.md) has the short version.

## What the app does

The app runs on macOS as a window and in a terminal.

- It scans the machine and lists every installation of each catalog tool with its source and path. It marks the
  ones that came from another source than the catalog's recipe.
- It checks for updates. Homebrew answers for its formulae. A package from npm, cargo or uv is compared with the
  registry its package manager installs from: the npm registry, crates.io, PyPI, or the mirror the settings turn
  on. For a tool an official script installed, the catalog names the page that publishes the latest version.
  Homebrew itself is one: you install it by hand, Toolup compares it with its latest GitHub release and updates it
  with `brew update`. A checkout past a release (`7.0.21-6-gd0bf59d`) counts as newer than that release.
  Homebrew 7 checks a formula from a third-party tap only when you trust the tap, and leaves the others out of
  `brew outdated` without a word. Toolup asks Homebrew again about each formula of such a tap by its full name, and
  shows Homebrew's refusal with the `brew trust` command instead of calling the formula up to date.
- It installs, updates and uninstalls through Homebrew, npm, cargo, uv and official install scripts. Before a task
  starts, the app shows every command the task runs and every path it deletes. Tasks of one source run one at a
  time, and a running task can be cancelled.
- On macOS the desktop app opens a tool from its page: the app its command lies in, or its command in a new terminal
  window. A command the catalog marks as a session (`terminal = true`) runs there. Any other waits at the prompt of
  zsh, bash or fish 4, not run. The core writes a `.command` file into `open/` of its data directory and hands it to
  `/usr/bin/open`. A test starts these shells on a pseudo terminal, those of them the machine has.
- It lists what the catalog does not have: the packages Homebrew, npm, cargo and uv installed, the newest first, with
  the same update check, tasks, rules and history as a catalog tool. A package has no install method and no switch.
  Homebrew's receipts give the install time and what each formula needs; for the others the time is the one of the
  package's files. A formula that another one needs has no uninstall. A crate builds again with the features cargo
  recorded, and a uv tool keeps its Python. A package from a Git repository or a linked folder gets no update. What
  the update check could not find out about such a package shows with the package, not on the Updates page.
- It lists commands of unknown origin: executables in the directories of the home directory, `/usr/local`, `/opt` and
  Homebrew's prefix that PATH has, and in `~/.local/bin`, `~/bin`, `~/go/bin`, `~/.bun/bin`, `~/.deno/bin`, cargo's
  `bin` and `/usr/local/bin` when PATH does not have them. A directory with more than 100 is one line. Toolup reads
  their names and dates, and runs none of them.
- It compares the machine with a list of the user's own ([list.md](list.md), RFC 0004): a TOML file at an `https://`
  link or on disk that names catalog tools by id, and packages of Homebrew, npm, crates.io and PyPI. The List view has
  what is missing, what is not on the list, what is on it, and the entries Toolup cannot use, with the reason. One
  question installs what can install now, without the entries the user unticks. A tool that others need goes first,
  and the list offers the others after the next scan. Homebrew says what an alias stands for. The Installed and
  Outside catalog views mark what is not on the list. A link is asked at start, once a day and by a button, and the
  last copy that read stands in while it does not answer. With neither, nothing is marked. The core installs a
  package outside the catalog when the list in force names it, and refuses any other. The settings write a first list
  from the machine, to the clipboard or a new file.
- It switches an installation from another source to the catalog's install method, one tool at a time. The task
  installs first, checks that the new installation prints its version, and only then uninstalls the old one through
  the source it came from. When the install fails, the old installation stays. An installation of unknown origin
  stays too, and the task says where it is. There is no switch for an installation a version manager keeps, and
  none when the old installation has its command in the directory the official script installs into (uninstall it,
  then install).
- It installs Node.js and pnpm through Vite+ (`vp env on`, then `vp env install`), and asks for the method when
  Vite+ is missing: Vite+, installed first by its own script, or Homebrew's `node` on macOS and Linux and pnpm's
  own script. Windows installs Node.js through Vite+ alone. With Vite+ installed, Vite+ is the only method, and the
  page of a Homebrew `node` offers the switch. Toolup never runs Vite+'s `node`, `npm` or `pnpm` shims to learn a
  version, because a shim downloads its version first when it is missing: it asks `vp env current` from the home
  directory, which names the version the shims run there and says whether Vite+ has downloaded it. Until Vite+ has,
  the tool is not installed, and its page names the version the shim would download. An update runs
  `vp env install`. There is no uninstall.
- npm and Yarn install through Vite+ alone, and Bun through Vite+ or its own script. npm's install also runs
  `vp env default npm@latest`: without a default, Vite+'s `npm` runs the npm of its Node.js. The npm that comes with
  a Node.js and Corepack's shims show with the source Node.js and stay read-only, and the scan does not run a
  Corepack shim.
- It installs official binaries itself where the catalog's recipe is `direct`: today ripgrep, fd, bat, jq and the
  GitHub CLI on Linux. The task reads the latest version from the tool's GitHub releases, downloads the release
  file and compares its SHA-256 with the one the release publishes: a file of sums beside the release file, or the
  digest GitHub keeps for it. The release file may be a `.tar.gz`, a `.zip` (since 0.6.0) or the executable itself.
  It unpacks the file into `~/.local/share/toolup/tools/<tool>/<version>` and links the command into `~/.local/bin`.
  A sum that differs stops the task before anything is installed, and so does an archive that holds a link or a
  path outside its own directory. An update unpacks the new version, moves the link
  and deletes the old directory. An uninstall deletes the link and the tool's directory. A file in `~/.local/bin`
  that Toolup did not put there is left alone: the app offers no install, and names the file.
- When PATH does not have `~/.local/bin`, the question before such a task shows the line that puts it there and the
  file it goes to: `.zshrc`, `.bashrc` (`.bash_profile` on macOS), or a file of its own in fish's `conf.d`. The box
  beside it is ticked. The task adds the line once, at the end of the file, under a comment that names Toolup. A
  user who unticks the box gets no line, and the box starts unticked from then on.
- On Windows the same box puts the bin directory first in the `Path` value of `HKEY_CURRENT_USER\Environment`, the
  PATH of the user's account, and tells running programs that the environment changed, so a new terminal has the
  directory. The settings page adds it and takes it out again, and takes out only an entry Toolup put there. Tests
  check the value's text on every system, and CI's Windows job runs one that writes a key of its own under
  `HKEY_CURRENT_USER`. Nobody has used it on a real Windows machine yet.
- It reads what Scoop installed for the user: an app in `scoop\apps`, or a command in `scoop\shims`, whose `.shim`
  file names the app's executable. The version comes from the app's directory, and the newest one from the app's
  bucket on disk, as of the last `scoop update`. It updates and uninstalls those apps with `scoop update` and
  `scoop uninstall`, and a recipe with the source `scoop` installs with `scoop install`, after `scoop bucket add` for
  a bucket Scoop does not have. Apps installed for all users (`scoop install -g`) stay unknown. No recipe in the
  catalog uses Scoop yet, and no task has run through it on Windows.
- It keeps a history. A task that ended is a file with its plan, its status and every line it printed, and the next
  run of the app lists it. The newest 200 stay. A failed task stays at the top of the list until a later task of the
  same tool succeeds or fails, and it can run once more: the app plans it again on the machine as it is now, and
  asks with the commands as it did the first time.
- A failed task has "Copy for an agent", which puts a report in English on the clipboard for a coding agent: what
  failed and where the recipe is in this repository, the commands, the last 200 lines of output, the app's version,
  the system, the catalog, the proxy and mirror settings, and the installations the last scan found. The home
  directory shows as `~`, and logins in addresses and npm tokens are left out.
- A tool's page links to the tool's file in the catalog on GitHub's `main`, which may be newer than the catalog the
  app holds.
- It holds an update back when the user says so, per installation. A pin keeps an installation at the version it
  has, for as long as it has that version. A skip leaves out one version, until its source offers a newer one.
  Neither shows among the updates, and "Update all" leaves both out.
- It says what the scan found wrong with the installations, in its Diagnostics view. A command that PATH resolves
  to an older version than another installation of the tool has comes first, with both versions and their sources.
  The other tools installed more than once follow, each with the installation its command runs. A row opens the
  tool's installations, where the user updates or uninstalls one through its source. An installation whose
  version the scan could not read is neither older nor newer than another. An older version a version manager
  keeps in front on purpose shows too: the view states what PATH resolves to, and changes nothing.
- Its settings switch the language (English or Chinese) and the appearance (light or dark). Both follow the system
  until the user picks one, and a change shows at once. The desktop app and the terminal app share the choice.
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
  app. A catalog travels as the npm package `toolup-catalog`: the tool files, with the minute of the publication
  as the version (`2026.1211.930`). The app asks npm's registry for the latest version and the SHA-512 of its
  file, and takes the download when the hash is that one and the version is higher than the one in use. With the
  npm mirror on, the file comes from the mirror first, and npm's registry still names the version and the hash.
  The mirror's own answer counts while npm's registry gives none, and the app drops a catalog it took that way
  when npm's registry later names another. It keeps the file and compares the hash again at every start. It
  refuses a version older than one it took before. It asks at start and once a day, through the proxy. The
  settings turn that off, have a button that asks now, and show the catalog's date, the registry it came from
  and the last look. A tool file in the format of a later app gives way to the file the app was built with, and
  the settings name it. Builds ask since 2026-12-11 (`published = true` in `catalog/catalog.toml`).
- It installs nothing by a recipe the catalog took back (`withdrawn`, with the reason in both languages): no
  install, no switch to it, and no update of an installation it made. The tool's page shows the reason.
  Uninstalling stays, and so does updating an installation from another source.

## The interface

In a window the views are a list down the left, the tools a table of name, version and source, and the selected
tool an inspector on the right with each installation's path and buttons. An update shows beside the installed
version (`15.1.0 → 16.0.0`), with the part that changes on the one accent color, the yellow of a tool's handle.
That color marks what the user can act on: the update button, the count of updates, the changed part of a version.
The theme (light and dark) is in `app/nsh.json`. A tool's own logo stands before its name, in the color of the
text: 17 of the catalog's 21 tools have one in `app/src/icons/tools`, whose README names each source and its
terms, and the others show the first letter of their name. The terminal app has the same views as a row of tabs,
and the selected tool under the table. It shows no logos. Screenshots of the window on one Mac in both appearances
were the check of the look (2026-12-10). The terminal app's screen was read as text there.

In the window, a newer Toolup shows as a card at the foot of the list of views, above Tasks: the version, What's new
and Update, then the download's bar with Cancel, then Restart to update. A downloaded update also installs when the
app quits. The settings show the same steps with the notes in full.

## What has been checked

The list (2026-12-23) ran with the real package managers on an Apple silicon Mac, in a temporary home with a Homebrew,
an npm prefix and a uv of its own. Without a list the core refused to install `semver` from npm. With one it installed
`tree`, `semver`, `diffr` and `pycowsay`, one from each source, found them all installed, wrote them into an export and
uninstalled them. A test then drove a window with the real core there: it typed an `https://` link into the settings,
which gave a list of six entries, pressed "Install missing", unticked ripgrep and pressed "Run". The four packages
installed in 4 s and moved to "On the list", ripgrep stayed under "Missing", and `semver` went back there after its
uninstall from the same page. The link was one at httpbin.org that answers with the text in its address. From GitHub,
Toolup read a file that is no list, a page that does not exist, and the page of a repository, and no valid list.
On Linux and Windows a script installed what a list missed on 2026-12-24 (see 0.9.0 below).

The tests install official binaries from release files they make themselves, with a network that answers from a
table. The core has also installed from GitHub once, through a small driver program in a Debian 12 container on
arm64 (2026-12-10): ripgrep 16.0.0, jq 1.8.2 and fd 10.5.2, with the PATH line in `.bashrc`, then one update and
the three uninstalls. The app itself installed bat from GitHub on arm64 and x64 on 2026-12-24 (see 0.9.0
below). The recipe of the GitHub CLI matches what GitHub publishes (tags, file names, sums), and
the app has not installed it.

The tests of the settings run `brew`, `npm`, `cargo` and `uv` as shell scripts, and the proxy is a listener on the
test's machine. Two mirror arguments met the real tools, with nothing installed (2026-12-10): cargo resolved a
dependency through the RsProxy index with the two `--config` arguments and wrote crates.io as its source into the
lock file, and `npm view --registry=` answered from npmmirror. How uv records an index was read off uv 0.13.13,
with a wheel made by hand. No task has installed through a mirror or a proxy on a real machine.

The Diagnostics view has run on one Mac, in a window and in a terminal, and listed three tools installed more
than once. CI's Windows runner has Git three times, and the view opens on that one finding there, headless and
in the terminal app. A command that runs an older version has shown up only on the machines the tests build.

The tests of Vite+ run `vp` as a shell script. The core's `scan` example met the real Vite+ 1.10.0 in a temporary
home on a Mac (2026-12-13). Right after its install script it listed neither Node.js nor pnpm, and named Node.js
26.15.0, pnpm 12.29.0, Yarn 4.19.0 and Bun 1.4.5 as versions the shims would download. After `vp env install lts` and
`vp env install pnpm` it listed Node.js 26.15.0 and pnpm 12.29.0 through Vite+, and npm 11.21.3 as Node.js's. In a
macOS window, with that fresh install and in English and Chinese, the app put Node.js under "Not installed" and its
page named 26.15.0 as the version the `node` shim would download, above the Install button.

The tests of the catalog's delivery publish packages on two registries that are tables in memory, npm's and a
mirror. One test fetches from a listener on its own machine with the app's HTTPS client. `npm pack` made the
file of a package the publish tool wrote, and the app's code read its 14 tool files (2026-12-11). One rehearsal
ran the app with its real core on a Mac that day, with `catalog.url` naming a registry on the same machine. At
its first start the app asked once for the version and once for the file, and listed a tool only that catalog
had. At the next start it read the kept file and asked for the version alone. It went on with the kept catalog
when the registry stopped answering, and went back to the built-in one when the kept file was changed.

The publish workflow published the first catalog on 2026-12-11: `toolup-catalog` 2026.1211.218, through trusted
publishing. npmmirror took the run's request to copy the package, but copied the version before: the request came
before npm handed the new version out. The workflow now waits for npm first, and has not run since. The same day,
with `published = true`, the app with its real core took 2026.1211.218 from npm's registry on a Mac, in a temporary
data directory: the hash matched, and the next start read the kept file and asked for the version alone. That
rehearsal found that an open settings page kept the state from before a look the app made on its own. The page now
takes the result of every look, and a test moves the app's clock an hour to check it with the daily look.

CI has run the checks on GitHub's runners since 2026-12-10 (see [CI](../README.md#ci)). The core's 115 tests pass
on Linux (x64 and arm64) as on macOS. On Windows (Server 2025, x64) cargo runs 60 of them, the unit tests and the
tests of the catalog's delivery: the others build a machine out of shell scripts. The app's 40 headless tests pass
on the three systems (pull request 2, 2026-12-11). On Linux and Windows the terminal app also scans the runner and
shows a tool's installations, the settings and the Diagnostics view. The scan of the Windows runner finds Git, the
GitHub CLI, jq, Node.js and rustup and names no source for any of them, where the Linux scan credits rustup to its
official script. The first scan on a Windows runner takes 13 to 15 s and later ones 1 to 2.4 s, and the `scan`
example, a first scan, did not read the GitHub CLI's version. Nobody has looked into why. No task had run on
Windows then, and nobody has looked at the terminal app's screen on either system: tests pressed its tabs and read its
text.

`recipes.yml` (2026-12-14) runs each recipe of the catalog for real on a runner of its own: 80 runs across macOS,
Linux on x64 and arm64, and Windows. Before its first run, its driver ran six recipes on an Apple silicon Mac, each
in an empty home directory with the system's PATH. uv, pnpm and Bun installed by their scripts, updated and
uninstalled. Node.js installed through Vite+ and updated, and Toolup offers no uninstall for it, by design. Two
failed. gemini-cli installed through the npm of that Node.js, and the scan did not find it: the scan asks the `npm`
on PATH for global packages, and Vite+'s directory was not on PATH. pre-commit installed through uv as 4.3.0, the
last version for macOS's own Python 3.9: the update check offers 4.7.0, and `uv tool upgrade` has nothing to
upgrade. The scan also lists that pre-commit without its executable, which uv put in `~/.local/bin`, off PATH.

The first run on the runners (run 49333267925, 2026-12-14) passed 65 of the 80 and found four bugs. Each now has a
test that reproduces it, and a fix (2026-12-15):

- On Windows, ten recipes that run `powershell` failed. The step inherited PowerShell 7's `PSModulePath` from the
  runner's `pwsh`, and Windows PowerShell 5.1 could not load its own modules: `Get-ExecutionPolicy` and
  `Get-FileHash` were missing. Toolup started from a PowerShell 7 terminal fails the same way. A step that runs
  `powershell` now gets the path without PowerShell 7's directories.
- On macOS, gemini-cli found no `npm` and bacon no `cargo`. Homebrew's `node@22` and `rustup` were off PATH, and
  the scan gave a formula it found in Homebrew's records no executable. The scan now takes the command from the
  prefix's `bin`, or from `opt/<formula>/bin` for a formula Homebrew does not link, such as `rustup`.
- On Linux, the scan did not find gemini-cli after it installed through the npm of the Node.js that Vite+ keeps.
  With no `npm` on PATH, the scan now asks the `npm` in Vite+'s `bin` and the one in Homebrew's prefix.
- On macOS, pre-commit stopped at 4.3.0, as on the Mac above. uv now installs a tool with `--managed-python`, and an
  update adds `--python 3`, which moves a tool built on the system's Python to a Python uv manages. uv downloads
  that Python from GitHub, about 70 MB on an Apple silicon Mac, and the mirror preset has no mirror for it.

Two smaller findings came out of that run. The scan listed a uv tool off PATH without its executable, which it now
finds (2026-12-22). On Windows it listed gemini-cli twice: once as the `gemini.cmd` that npm put in its prefix, from an
unknown source, and once from npm. npm writes a script there where it makes a link on the other systems, and a script
does not lead to its package. The runner's Yarn showed twice for the same reason, and so would a uv tool whose
directory is on PATH. The scan now gives the file to the package that npm's or uv's record puts there (2026-12-23).
A run on Windows then listed `gemini.cmd` and `yarn.cmd` once each, from npm and on PATH (run 51116240159, 2026-12-22).

That run shows one more thing. The first scan on the Windows runner took 15 s, the time the scan gives npm to answer. It
went on without npm's packages, said nothing about it, and named no source for the runner's `yarn.cmd`. The next scan
had them. The scan now gives npm 60 s (2026-12-23). When npm still gives no list, because it hangs, fails or prints
something else, the report says so, and each list of tools shows a line that npm's packages may be missing. A switch to
npm that cannot confirm the new installation for that reason says that too, where it said the tool was not there.

The run with that fix passed all 83 recipes (run 51221550264, 2026-12-23). Its 19 first scans on Windows took 16.5 to
25.8 s, 20 s in the median, and npm answered in each of them: the scan before the Yarn recipe names npm as the source of
the runner's `yarn.cmd`. The logs give the time of the whole scan, not npm's share.

A first scan on Windows could still miss a version. It showed the runner's npm without one in that run and the two
before it that ran the recipe, and Node.js in that run; the next scan had both. The scan gave a tool 5 s to print its
version, once, while npm started. It now asks a tool that did not answer once more, after npm has (2026-12-23). A tool
that hangs holds each scan for up to 10 s, where it held it for 5 s.

The run with that change passed all 84 recipes (run 51253795996, 2026-12-23), and its first scans on Windows show npm
10.9.9 and Node.js 22.24.0. The nightly run a few hours before, on the old code, showed npm without a version again (run
51236927623). The first scan got slower: 25.6 s in the median of 19, where the two runs on the old code took 19.9 and
21.8 s. The second question can add up to 5 s, which fits. The logs do not split a scan's time, so the difference may
also come from the runners: single scans took up to 35.7 s here and up to 38.6 s on the old code.

Codiff is the first cask in the catalog (2026-12-23). Its recipe ran on an Apple silicon Mac against a separate
Homebrew 7 in a temporary directory, with the app in a temporary directory too: install, update check, update and
uninstall passed. There Toolup also offered 2.0.0 for an installed 1.25.0, and `brew upgrade --cask codiff`, the
command of its plan, installed it. The scan of that Mac finds the Codiff its user had installed. The recipe then passed
on a macOS runner, with the app in `/Applications` (run 51253795996, the same day). Nobody has tried it on an Intel
Mac, where the cask does not install: the app offers it there, and Homebrew's error is what the user sees. The recipe
that installs a cask needs a Toolup newer than 0.7.0.

The run after the four fixes of 2026-12-15 (run 49496183415, the same day) passed 77 of the 80. Three failed on macOS,
and each now has a fix:

- gemini-cli ran `/opt/homebrew/bin/npm`, whose first line is `#!/usr/bin/env node`, and PATH had no `node`. A step
  that runs a package manager found off PATH now gets that command's directory first in its PATH.
- The runner's Homebrew links `rustup` alone into `/opt/homebrew/bin`, and `cargo` stays in the keg. When no
  installation has the command beside its path, a task now looks beside the resolved path too.
- `bun upgrade` asks GitHub's API, which refused the shared runner's address (HTTP 403). The recipe runs now get the
  job's read-only token in `GITHUB_TOKEN`, which Bun reads.

The next run (run 49568026591, 2026-12-15) passed 79 of the 80. gemini-cli installed through
`/opt/homebrew/bin/npm`, but the scan asked that npm for its global packages with the same PATH and listed none. The
scan now runs an npm it finds off PATH with that npm's directory first in PATH. A run of gemini-cli@npm alone (run
49571855741, 2026-12-15) then passed on all four runners, so each of the 80 recipes has passed in one of the last two runs.

That run added a third finding. On macOS the scan listed gemini-cli from npm without its executable: npm linked
`gemini` into `/opt/homebrew/bin`, which is off PATH there. The scan now looks in the directory where that npm links
commands (2026-12-22).

The nightly runs of 2026-12-17 to 2026-12-20 failed npm@vite-plus on all four runners. Vite+ 1.11.1 installed npm
12.2.3, and the update refused it as held. Since Vite+ 1.11 (voidzero-dev/vite-plus#3806), `vp env list` also marks
as the default the version that a default following releases selects (`npm@latest`, `lts`), and the scan took that
mark for an exact version the user set. For a component the list marks, the scan now reads the setting from
`vp env default <component>` and holds the installation only when the setting is that version. The recipe then
passed with the real Vite+ 1.11.1 in an empty home on an Apple silicon Mac, and on all four runners (run
50591519356, 2026-12-20).

The run of 2026-12-18 also failed fd@direct on Linux x64, which passed on the other three nights. GitHub's API
answered the request for the release file's SHA-256 with HTTP 403: it takes 60 requests an hour from an address
without a token, the runners share addresses, and the request carried no token. A request to `https://api.github.com`
now carries `GH_TOKEN`, else `GITHUB_TOKEN`, the order the GitHub CLI reads them in, and no other host gets the token.
The recipe runs already pass the job's token in `GITHUB_TOKEN`. fd@direct then passed on both Linux runners (run
50630153205, 2026-12-20), and GitHub accepted that token. One run cannot show the 403 is gone, since it came on one
night of four. A token GitHub refuses now fails that request with HTTP 401, where the request without a token might
have passed.

The run of 2026-12-22 (run 51101672058) passed all 83 recipe runs, the first with Go: Homebrew installed Go 1.27.5 on macOS
and on both Linux runners, and Toolup uninstalled it. The update had nothing newer to install.

The Package workflow packages the windowed app on the three systems and opens each package once (pull request 3,
2026-12-11). macOS gets one universal app, x86_64 and arm64, 22 MB as a zip, with an ad hoc signature and nothing
more. With NSH 0.10.1 and the redesigned window (2026-12-20) the zip is 37 MB. Built on Ubuntu 24.04 with GTK
4.14.5, the Linux app opens a 1200 by 800 window on x64 and on arm64, on a virtual display. On Windows (Server 2025,
x64) NSH also compiles an Inno Setup installer: it puts the app in `%LOCALAPPDATA%\Programs\Toolup` without
administrator rights, and the installed app opens its window. The macOS and Windows runners' screens are 1024 wide,
and the window fills that width. Before nsh.json set a size, the Linux window opened 390 wide.

Toolup 0.1.0 is the first release (2026-12-11). Merging the release PR started the Release workflow, which packaged
the app on the three systems and created a draft with five files, `SHA256SUMS` and a build attestation for each file.
A maintainer published it. A later push that changed `app/nsh.json` but kept the version started the workflow too,
and it packaged nothing.

Toolup 0.2.0 came out on 2026-12-12, with WinGet tasks on Windows and the app's icon. The release commit went
straight to `main`, and the push started the Release workflow, which drafted the release as it did for 0.1.0.
The same day the catalog went to npm as `toolup-catalog` 2026.1212.51, the first version with provenance. The
first try failed: npm refused a package whose `package.json` named no repository.

Toolup 0.4.0 came out on 2026-12-12 with the terminal app for macOS and Linux and the Homebrew tap. After publishing
installed it through Homebrew on all four runners and committed `Formula/toolup.rb` and `Casks/toolup.rb` to `main`,
so `brew tap fengmk2/toolup https://github.com/fengmk2/toolup`, `brew trust fengmk2/toolup` and `brew install toolup`
(or `--cask`) install 0.4.0. Homebrew 7 refused the tap's formula until `brew trust`.

Toolup 0.5.2 came out on 2026-12-14 with the app's own update steps, after 0.5.1 fixed the scan with Vite+ on
2026-12-13. The Release workflow drafted 15 files, After publishing installed 0.5.2 through Homebrew on all four
runners and committed the tap's files to `main`, and the manifest at `releases/latest/download/latest.json` names
0.5.2. No installed app has taken 0.5.2 from GitHub yet.

Toolup 0.6.0 came out on 2026-12-14 with the install scripts, the musl build and the Scoop bucket. `install.sh` passed
its tests against stand-in releases on macOS, Debian and Alpine, first locally and then in CI
([run 49259741767](https://github.com/fengmk2/toolup/actions/runs/49259741767)). The same run passed the tests of
`install.ps1` on Windows in PowerShell 7 and in Windows PowerShell 5.1: the directory first in the account's Path, the
kind of value kept, an upgrade, and a refused sum. `package-tui.yml` built the whole terminal app with musl for x86_64
and aarch64, statically linked, and started each build on the runner and in Alpine 3.21, where the first screen showed
Installed and the app quit on SIGTERM ([run 49259741764](https://github.com/fengmk2/toolup/actions/runs/49259741764)).

The first Release run for 0.6.0 failed on both Linux runners, in Alpine: `install.sh` runs under `set -u` and read
`SHELL`, which `docker run` leaves unset
([run 49263781528](https://github.com/fengmk2/toolup/actions/runs/49263781528)). After the fix, a run by hand drafted 19
files, 0.5.2's 15 with the two musl archives and the two scripts
([run 49274382058](https://github.com/fengmk2/toolup/actions/runs/49274382058)). Each of the five runners installed the
terminal app from a script and showed its first screen: Linux took the musl build in Alpine as well, and Windows found
`toolup.exe` on the account's Path after `install.ps1`. A maintainer published the draft. After publishing installed
0.6.0 through Homebrew on all four runners, but Scoop refused the release's bucket: Scoop 0.6.0 takes a Git URL, turned
down the runner's Windows path and kept exit code 0
([run 49277834175](https://github.com/fengmk2/toolup/actions/runs/49277834175)). With the bucket added by its `file:///`
URL, the next run installed `toolup` and `toolup-app` 0.6.0 through Scoop, saw the terminal app's first screen and the
desktop app's window, and committed the tap and `bucket/` to `main`
([run 49305262955](https://github.com/fengmk2/toolup/actions/runs/49305262955)). The manifest at
`releases/latest/download/latest.json` names 0.6.0, and the one-line installs from the published release put 0.6.0 on an
Apple silicon Mac and in Alpine on x86_64. No installed app has taken 0.6.0 from GitHub yet.

Toolup 0.7.0 came out on 2026-12-22 with the redesigned window and the fixes the recipe runs found. It is the first
release built with NSH 0.10.1. The Package workflow packaged the redesigned window on the four platforms with that
NSH, the macOS icon included ([run 50591514218](https://github.com/fengmk2/toolup/actions/runs/50591514218)). An
installed app up to 0.6.0 updates itself with NSH 0.9.0's updater. In the source of the two `nsh-updater` crates, the
manifest's fields and the signature check are the same. From 0.7.0 on, an update on macOS keeps the `.app` directory
and swaps its `Contents`, as NSH 0.10.1 does.

The Release run for 0.7.0 drafted the same 19 files as 0.6.0, and each of the five runners installed the terminal app
from a script ([run 50840608355](https://github.com/fengmk2/toolup/actions/runs/50840608355)). A maintainer
published the draft. After publishing installed 0.7.0 through Homebrew on four runners and through Scoop on Windows,
and committed the tap and `bucket/` to `main`
([run 50948030322](https://github.com/fengmk2/toolup/actions/runs/50948030322)).

The published 0.6.0 updated itself to 0.7.0 from GitHub on 2026-12-22, on macOS (aarch64), Linux x86_64 and aarch64,
and Windows (installer and zip) ([run 50995899878](https://github.com/fengmk2/toolup/actions/runs/50995899878)).
On all five, the Update rehearsal workflow pressed Update on the card, waited for Restart to update and quit the app.
0.6.0 installed 0.7.0 as it quit, and 0.7.0 ran for 20 seconds. On macOS, `codesign` accepted the updated app. The
workflow did not press Restart to update. Its first run that day failed on all five
([run 50948078690](https://github.com/fengmk2/toolup/actions/runs/50948078690)): it waited for NSH's automatic
updates, which the app stopped using in 0.5.2.

Toolup 0.8.0 came out on 2026-12-23 with updates and uninstalls for packages outside the catalog, Go and Codiff, and
the Windows scan fixes. Before the version changed, its code passed CI, both Package workflows and all 84 recipes
(commit 07d2491). An installed 0.7.0 may hold a catalog from npm, the newest from 2026-12-13. The catalog built into
0.8.0 is newer: the released terminal app, in an empty home on an Apple silicon Mac, asked npm, kept its own catalog and
listed Codiff and Go.

The Release run for 0.8.0 drafted the same 19 files as 0.7.0, and each of the five runners installed the terminal app
from a script ([run 51260896128](https://github.com/fengmk2/toolup/actions/runs/51260896128)). Before publishing,
NSH's updater crate 0.10.1, given the configuration inside the 0.7.0 app, offered 0.8.0 on all five platform keys,
refused a changed manifest and an unsigned one, and installed the macOS archive over a copy of 0.7.0, which `codesign`
accepted. `gh release edit` published the draft after these checks, with no click on GitHub. After publishing
installed 0.8.0 through Homebrew on four runners and through Scoop on Windows, and committed the tap and
`bucket/` to `main` ([run 51268900214](https://github.com/fengmk2/toolup/actions/runs/51268900214)). The Update
rehearsal from 0.7.0 to 0.8.0 has not run, so no running 0.7.0 has updated itself on any system.

Toolup 0.9.0 came out later that day with the list of your own. Before the version changed, its code passed CI, both
Package workflows and all 84 recipes (commit ab66dfe, run 51316758149). The catalog is the one of 0.8.0.

The Release run for 0.9.0 drafted the same 19 files as 0.8.0, and each of the five runners installed the terminal app
from a script ([run 51320746985](https://github.com/fengmk2/toolup/actions/runs/51320746985)). The checks on the draft
were those of 0.8.0, with the configuration inside the 0.8.0 app and a copy of it. The draft's terminal app also started
in an empty home on an Apple silicon Mac, read a list from a file there and marked what was not on it. After publishing
installed 0.9.0 through Homebrew on four runners and through Scoop on Windows, and committed the tap and `bucket/` to
`main` ([run 51324817928](https://github.com/fengmk2/toolup/actions/runs/51324817928)). The Update rehearsal from 0.8.0
to 0.9.0 has not run.

The released 0.9.0 ran its first tasks on Linux on 2026-12-24, in an Ubuntu 24.04 container on arm64. A script pressed
what a user presses, in the window and in a terminal of 140 by 45 and of 120 by 42 (`.github/app-tasks`). Toolup installed
bat from its release and json5, the npm package a list was missing, updated semver 7.6.0 to 7.8.6, and uninstalled all
three. The script checked each step on disk. The same day app-tasks.yml ran the same steps on GitHub's runners, in the
window and in a terminal on Linux x86_64, Linux aarch64 and Windows x86_64, and all six jobs passed on their first run
([run 51385686621](https://github.com/fengmk2/toolup/actions/runs/51385686621)). On Windows bat came from WinGet. That
runner has Windows Server and an administrator's account, so Windows 11 and an account without those rights remain
unchecked. Since 0.9.1 the Release workflow runs these steps on a release's files before it drafts the release.

0.9.1 (2026-12-24) quits the terminal app on Ctrl+C after a row is selected, and is the first version built with NSH
0.11.0. The catalog is the one of 0.8.0. On an Apple silicon Mac the app's tests passed with NSH 0.11.0, in the headless
runner and in a terminal, and fifteen pictures of the window, light and dark, showed the pages 0.10.1 draws. One thing
differs: a menu opened with the mouse no longer highlights its first item. An installed 0.9.0 updates itself with NSH
0.10.1's updater. The crate `nsh-updater` 0.10.1, run on a copy of the released 0.9.0 app, took a manifest NSH 0.11.0
wrote for a package of its own, signed with a throwaway key, and installed that package. `codesign` accepted the updated
app. Linux and Windows packages of NSH 0.11.0 have not gone through an update. The packaged terminal app of 0.9.1, in
tmux on that Mac, ended with exit code 0 on Ctrl+C with a row selected, where the released 0.9.0 still ran six seconds
later. With a path selected by the mouse, both copied the path and ran on.

GitHub's runners built commit e180e15 with NSH 0.11.0 the same day. The 91 headless tests and the 4 terminal tests
passed on Ubuntu and on Windows Server ([run 51544909594](https://github.com/fengmk2/toolup/actions/runs/51544909594)).
Both Package workflows built and started the apps for macOS, Linux and Windows, and TUI on Linux passed with its
glibc 2.17 and musl builds.

The first Release run for 0.9.1 drafted nothing (commit 33ab8ad,
[run 51564066344](https://github.com/fengmk2/toolup/actions/runs/51564066344)). Its `tasks` job, there for the first
time, installed, updated and uninstalled the tools in both apps on Linux and in the window on Windows. In the Windows
terminal the script pressed the ⋯ menu of a package and found no Uninstall. On a Mac, 0.9.0 and 0.9.1 both closed an
open menu when a scan ended: the app built the details again. They now keep their views, and two tests in `App.test.tsx`
hold a menu open while a scan and an update check end.

The second run drafted nothing either (commit de75686,
[run 51572945945](https://github.com/fengmk2/toolup/actions/runs/51572945945)). The Windows terminal passed. In the
terminal on Linux x86_64 the script pressed Install 1 missing, and no question came. Each result of an update check
built the text in that button again, and other controls with it. A terminal follows a press on the text under the mouse,
so a press whose button was down at that moment did nothing: a Mac showed the same with 0.9.0. The layout's conditions
now change with their answer alone, a button keeps its text, and four tests in `App.test.tsx` hold seven controls down
while a check ends and look that each view in them stays.

The third run passed and drafted the same 19 files as 0.9.0 (commit e39cec4,
[run 51580987469](https://github.com/fengmk2/toolup/actions/runs/51580987469)). Its `tasks` job installed, updated and
uninstalled the tools in the window and in the terminal on Linux x86_64, Linux aarch64 and Windows x86_64, with apps
built with NSH 0.11.0. The draft's sums and attestations matched. The crate `nsh-updater` 0.10.1, with the configuration
inside the 0.9.0 app, accepted the manifest for the five platforms, refused a changed or unsigned one, and installed
0.9.1 over a copy of the 0.9.0 app on an Apple silicon Mac. The draft's terminal app quit on Ctrl+C there with a row
selected, kept its menu open, and took each press held over the end of a check. 0.9.1 came out on 2026-12-24. After
publishing installed it through Homebrew on four runners and through Scoop on Windows, and committed the tap and
`bucket/` to `main` ([run 51586060134](https://github.com/fengmk2/toolup/actions/runs/51586060134)). The Update
rehearsal from 0.9.0 to 0.9.1 has not run.

0.10.0 (2026-12-27) opens an installed tool from its page in the desktop app on macOS: a tool's app, or its command in a
new terminal window. Tests of the core cover which tools open and as what, the script it writes and the error macOS
gives, on a machine they build. Three tests in `App.test.tsx` press the button over a stand-in for the core. All
100 interface tests passed on GitHub's runners for macOS, Linux and Windows (pull request 7). No check of the button
with the real `open` on a Mac is on record. The code of 0.9.1 reads the two catalog files with the new field,
`terminal`, and keeps their recipes.

The Release run for 0.10.0 passed and drafted the same 19 files as 0.9.1 (commit b49f471,
[run 52078306182](https://github.com/fengmk2/toolup/actions/runs/52078306182)). Its `tasks` job ran the tools' tasks in
the window and in the terminal on Linux and Windows. The draft's sums matched the files, and GitHub had an attestation
for each of the four files looked up. The macOS app in the draft carried the new field of the two catalog files. 0.10.0
came out on 2026-12-27. After publishing installed it through Homebrew on four runners and through Scoop on Windows, and
committed the tap and `bucket/` to `main`
([run 52085147223](https://github.com/fengmk2/toolup/actions/runs/52085147223)). The Update rehearsal from 0.9.1 to
0.10.0 has not run.

0.10.1 (2026-12-27) scrolls Installed with the pointer over a row of a group. NSH 0.11.0's table takes the wheel there and
has nothing to scroll itself, so the page stood still since 0.7.0 ([ui-design.md](ui-design.md) has the way around it). A
test in `App.test.tsx` turns the wheel over the rows as on a Mac, and the interface tests passed on GitHub's runners for
macOS, Linux and Windows (pull request 10). In a window on Linux, on a virtual display, the same clicks of the wheel left
the page of 0.10.0 where it was and scrolled the new one. Nobody has turned a wheel in the new version on a Mac or on
Windows yet.

The Release run for 0.10.1 passed and drafted the same 19 files as 0.10.0 (commit 1dee37d,
[run 52104191074](https://github.com/fengmk2/toolup/actions/runs/52104191074)). The draft's sums matched the files,
`latest.json` named 0.10.1 for the five systems, and GitHub had an attestation for each of the four files looked up.
0.10.1 came out on 2026-12-27, a few hours after 0.10.0: `gh release edit` published the draft. After publishing installed
it through Homebrew on four runners and through Scoop on Windows, and committed the tap and `bucket/` to `main`
([run 52107142651](https://github.com/fengmk2/toolup/actions/runs/52107142651)). The Update rehearsal from 0.10.0 to
0.10.1 has not run.

0.11.0 (2026-12-27) opens any installed command in a terminal on macOS: a session runs, and any other command waits at
the prompt, not run. A test of the core starts the shells of the machine on a pseudo terminal, with files of the user's
that set the prompt, finds the command at the prompt, and runs it with arguments typed after it. It passed with macOS's
zsh and bash on GitHub's runner (pull request 13), and with zsh 5.9, bash 5.2 and fish 4.2.1 on Linux. MK pressed the
button in the pull request's package on a Mac, and it worked. fish on a Mac and other terminals than the one used
there are unchecked.

The Release run for 0.11.0 passed and drafted the same 19 files as 0.10.1 (commit f642697,
[run 52118703706](https://github.com/fengmk2/toolup/actions/runs/52118703706)). The draft's sums matched the files,
`latest.json` named 0.11.0 for the five systems with the sums of their files, and GitHub had an attestation for each of
the four files looked up. 0.11.0 came out on 2026-12-27: `gh release edit` published the draft. After publishing
installed it through Homebrew on four runners and through Scoop on Windows, and committed the tap and `bucket/` to
`main` ([run 52124905213](https://github.com/fengmk2/toolup/actions/runs/52124905213)). The Update rehearsal from 0.10.1
to 0.11.0 has not run.

Toolup 0.5.0 came out on 2026-12-13. It installs Node.js, pnpm, npm, Yarn and Bun through Vite+, switches the
language and the appearance in the settings, and adds the terminal app for Windows x86_64,
`toolup-tui-0.5.0-windows-x86_64.zip`. The Release workflow started each terminal package once, the Windows one in a
console of its own, and drafted 15 files. After publishing installed 0.5.0 through Homebrew on all four runners and
committed the tap's files to `main`. The catalog went to npm the same day as `toolup-catalog` 2026.1213.1150, with
`npm.toml`, `yarn.toml` and `bun.toml`, and npmmirror copied it during the run. 0.4.0 lists npm and Yarn as needing a
newer Toolup, since it does not know the source `vite-plus`. It leaves Bun out, and since the files of Node.js and
pnpm now have format 2, it keeps the ones built into it.

0.4.0-rc.3, a prerelease on 2026-12-12, is the first release with the terminal app: `toolup-tui-<version>-<system>-<arch>.tar.gz`
for macOS (aarch64, x86_64) and Linux (x86_64, aarch64, linked against glibc 2.17). Publishing it started the new
After publishing workflow, which wrote the Homebrew formula and cask, installed both through Homebrew on macOS and
Linux, and started what Homebrew installed. Every install passed, and the cask's app had no quarantine attribute. The
tap's files reach `main` with 0.4.0, the first regular release after the prereleases. The terminal app does not update
itself, and Windows has no terminal package yet.

The app's own update steps came after 0.5.1 (2026-12-13). In a TSX app, NSH 0.9.0 shows an update in a system
alert, with the notes as raw Markdown and nothing on screen while the archive downloads, so Toolup draws the steps
itself. On an Apple silicon Mac, in Chinese, a packaged 0.5.1 with a test key read the manifest of a local 0.5.2
served at 800 KB/s. The card showed the notes, the bar counted up to 16.0 MB, Cancel stopped the download, a second
download finished, and Restart to update started 0.5.2 (build 11). The same run found that a start in a saved
language built the window twice, with two scans and two update checks, and NSH turned one check away as already in
progress. The rehearsal from 0.6.0 to 0.7.0 was the first update through the card on Linux and Windows.

The self-update rehearsal ran on 2026-12-12 with two prereleases. 0.4.0-rc.1 read rc.2's manifest, and the Update
rehearsal workflow installed it on macOS, Linux x86_64 and aarch64, and Windows (installer and zip), turned on
NSH's automatic updates, and started it. On all five, rc.1 downloaded rc.2, installed it as the app quit, and rc.2
started. Nobody clicked through an update prompt there. The rehearsal also found that NSH refused to package a
prerelease version until `nsh.json` named the version it requires of the native module.

Toolup 0.3.0 came out on 2026-12-12 with self-update. The Release workflow signed `latest.json` with `UPDATE_KEY`,
the secret of the `release` environment, which only `main` can use. Before publishing, NSH's updater crate took the
draft the way an installed app would: given the configuration inside the 0.3.0 app, it refused a changed manifest
and an unsigned one, offered 0.3.0 to a 0.2.0 configuration on all five platform keys, matched each archive's
SHA-256, and installed the macOS archive over the app from the downloadable zip, which `codesign --verify --deep`
then accepted. After publishing it passed again with the manifest from `releases/latest/download/` and the
archives from the manifest's addresses. The catalog went to npm the same day as `toolup-catalog` 2026.1212.435,
with provenance, the first with the source `unavailable` (Homebrew on Windows). 0.2.0 and earlier read that recipe
as needing a newer Toolup.

Self-update came after 0.2.0 (2026-12-12). `nsh.json` names the repository and the public key, the app checks at
start and once a day, and the settings show its version with a button that checks by hand. On an Apple silicon Mac
a 0.2.0 build pointed at a local server with a test key asked for the manifest and its signature at start, and NSH's
updater crate, given that build's configuration, refused a changed manifest and an unsigned one, took the signed
0.2.1, checked the archive's SHA-256 and installed it. It refused the `ditto` zip that people download, whose
unpacked bundle fails `codesign --verify`, so the release signs NSH's own `.tar.gz` update archives. Nobody has
seen the update prompt, and no update has run on Linux or Windows.

The app's icon came after 0.1.0, which shows the system's generic icon. All three systems take `app/icon.png`, a
tile with a transparent margin on the grid of macOS app icons. On macOS 27, Finder draws a bundle with that icon at the
size of the system's own apps, with no gray tile, and the Dock of `nsh run` matches them. macOS 26 is not checked.

On macOS 26 and later the package shows `app/icon.icon` instead, compiled into `Assets.car` by
`scripts/macos-icon.sh` after `nsh package`, which signs the bundle again and writes its update archive again. On
macOS 27.4 with Xcode 27.3, an arm64 package signed ad hoc came out with the icon of the document in the light
and dark looks, as `NSWorkspace` draws it; the bundle and the unpacked update archive pass
`codesign --verify --deep --strict`. Nobody has updated an installed app from such an archive, the clear and tinted
looks were seen only in Icon Composer's renders. The Package workflow ran the script with Xcode 26 on the
`macos-latest` runner (run 50591514218, 2026-12-20): the universal app got the icon, and both update archives were
written again. NSH 0.10 signs a macOS package, and writes its update archives, only with `--sign`, so the workflow
passes `--sign -`, the ad hoc signature NSH 0.9 gave by itself.

## Not built yet

The setting of the design that picks the sources to scan, archives other than `.tar.gz` and `.zip` for official
binaries, and a catalog publish that waits for every recipe to pass: `recipes.yml` runs them every day and on
changes to the catalog, and publishing does not look at its result.

Outside catalog leaves out what Scoop and WinGet installed, Homebrew's casks, and the dependencies inside a project.
It reads the global packages of one npm, the first on PATH. A Mac with nvm, Volta and Homebrew's prefix beside it has
more: a command another npm linked into a directory on PATH shows under Unknown origin, with the package's directory as
its link's target, and the rest does not show.

The core has updated and uninstalled packages outside the catalog on one Apple silicon Mac (2026-12-23), each in a
temporary Homebrew, Node.js, cargo or uv directory: tree 2.0.0 to 2.3.2 through Homebrew, semver 7.6.0 to 7.8.6 through
npm, diffr 0.1.4 to 0.1.5 through cargo and pycowsay 0.0.0.1 to 0.0.0.2 through uv. The tree 2.0.0 was a renamed 2.3.2.
A uv tool installed with an exact version gets no update, as designed. The app
updated one npm package and uninstalled two in its window and in a terminal on Linux and Windows runners on 2026-12-24.
It has not done so there with a package of another source.

Git needs a run on a Windows account without administrator rights. Its WinGet manifest
(`Git.Git`) offers an install for the current user, and the Git for Windows installer asks for no elevation
(`PrivilegesRequired=none`) and falls back to `%LOCALAPPDATA%\Programs\Git` when it cannot write to Program Files.
WinGet's documentation warns that an installer in the user scope may still ask for elevation, and a silent install
may keep the Program Files default. GitHub's Windows runners run as an administrator, so CI cannot check this.

WinGet tasks run through the `winget` command: `install --scope user`, `upgrade` and `uninstall`, each with
`--id <id> --exact --source winget --silent --disable-interactivity`. Toolup accepts no agreement for the user.
CI's Windows job installs, updates and uninstalls jq that way (`crates/toolup-core/tests/winget.rs`). The scan knows
a portable package by WinGet's `Packages` and `Links` directories, and reads the rest through WinGet's COM interface:
the installed packages from the catalog, their versions, where their installers put them, and their updates. The core
carries `Microsoft.Management.Deployment.winmd` and writes it beside the program before the first read, where COM
looks for it. A real Windows 11 machine with UAC has not run the app's WinGet tasks yet.
