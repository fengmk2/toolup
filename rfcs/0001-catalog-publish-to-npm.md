# RFC 0001: Publishing the catalog to npm from a manually started GitHub Actions workflow

- Status: accepted, implemented, live (2026-12-11). The first catalog is `2026.1211.218`, and `catalog/catalog.toml` has `published = true`
- Date: 2026-12-11
- Related: [product-design.md](../product-design.md) section 7.5, decision D13, and the open items in section 11 on the delivery address, the root key and the catalog package id

## Summary

It works, and we hold no keys. A person starts a GitHub Actions workflow by hand, and the workflow publishes `catalog/tools/` as an npm package through npm trusted publishing. Merging into `main` does not publish. The app fetches the package from the official npm registry or from npmmirror and checks that the downloaded file matches the `integrity` the registry reports.

Three things to agree on before starting:

1. The root of trust moves from "our root key" to "this package on npm, plus the registry the app asks". Whoever can publish versions of this package can change the install commands users see. The package name takes the place of the old root public key: if we lose the package, the only way out is a new app release with a new package name.
2. A person decides when to publish and which batch of changes goes out. Anyone with write access to the repository can start a publish, and that gate does not help when a GitHub account gets stolen; see "Approval before publishing".
3. Drop the two levels of keys, the certificates, the revocation list and `catalog.nshpkg` from section 7.5 of the design document, along with the signature verification code already written.

## Why neither sign nor verify signatures

The catalog holds commands that run on users' machines, so we have to say whom the app trusts. We compared three approaches:

| Threat | Sign ourselves | Verify npm's registry signatures | Check only `integrity` (chosen) |
|---|---|---|---|
| Tampering between the official registry and the app | Stops it | Stops it | Stops it, through HTTPS |
| A mirror changes the content | Stops it | Stops it | Stops it when the official registry answers; not when the official registry is unreachable |
| The GitHub repository or workflow is compromised | Does not stop it: the publishing key lives in the workflow | Does not stop it | Does not stop it |
| The npm account is stolen, or npm itself fails | Stops it | Does not stop it | Does not stop it |

Signing ourselves costs a long-lived key in CI (the kind of key trusted publishing exists to remove), offline custody of a root key, regular certificate renewal, a revocation mechanism, and a dependency on the `nsh-package` format.

Verifying npm's signatures means the app embeds npm's public keys. After npm rotates them, older apps stop receiving new catalogs, and the app would reject self-hosted mirrors that do not pass the signatures through.

Why the third:

- When the app asks the official registry directly, HTTPS already proves the other end is npm.
- Only users who turned on the mirror switch fetch the catalog from a mirror. They already let that mirror install npm packages for them, so they already trust it to run code on their machines.
- `npm install` does not verify these signatures either; it only checks the tarball's `integrity`. npm's documentation describes verification as a separate command, `npm audit signatures`, run after installing. In the local npm 11.21.3, only that command's code turns the verification option on.
- With the mirror switch on, the app asks the official registry first. If it answers, its version and `integrity` win, and the mirror only serves the file. The app uses the mirror's answer only when the official registry gives none.

We give up one case: the official registry is unreachable while the mirror is compromised. Mirror users would then receive a forged catalog. The confirmation dialog still shows the full command about to run. Once the official registry answers again, the app compares the mirror's copy with the official version and `integrity`, and discards the copy if they differ.

2FA on the npm account and a ban on tokens guard the npm account row.

## Design

### Package name

The package name is `toolup-catalog`, without a scope (confirmed 2026-12-11).

What the official npm registry showed on 2026-12-11:

| Name | Status |
|---|---|
| `toolup-catalog` | Unused |
| `@toolup/catalog` | The package does not exist, but someone owns the `@toolup` scope: `@toolup/cli` 0.0.0, an empty package that the account `ax-at` published on 2026-07-06 |
| `toolup` | Someone published 6 versions in 2016 and unpublished all of them in 2019. The record remains, with no installable version |

Reasons:

- The package name is the root of trust and is built into the app; renaming it takes a new app release. We need a name we can get today and never have to touch again.
- `@toolup/catalog` reads best, but someone else holds the scope.
- Creating our own scope means choosing an organization name first, and the project has no GitHub organization or domain yet. Once it has one, new packages can go in its scope, and the catalog package does not have to move.
- The app trusts only its built-in package name, so a look-alike name nearby cannot fool it. A scope makes no difference here.

Other conventions for the package:

- Only the `latest` dist-tag.
- `package.json` has only `name`, `version`, `description`, `license`, `repository` and `files`: no `main`, `bin`, `scripts` or dependencies.
- It includes a `README.md` saying that the package holds data the Toolup app reads, not a library for people to install or import.
- If the format ever needs a large breaking change, it ships as a new package, `toolup-catalog-2`, and the old package keeps updating older apps.
- The `repository` field waited until the repository was public, so that it would not expose a private repository's address. The repository went public on 2026-12-11, and the publishing tool does not write the field yet.
- The license is MIT, the same for the whole repository. The repository root has `LICENSE`, and the `Cargo.toml` files of the core library and the bridge module have a `license` field.

### What goes in the npm package

| File | Contents |
|---|---|
| `package.json` | Name, version, license, repository. No scripts, no dependencies |
| `README.md` | One paragraph: this is data the Toolup app reads |
| `tools/*.toml` | The tool files, the same as in `catalog/tools/` |
| `CHANGELOG.md` | The catalog's change log, generated from the commit log at publish time |
| `LICENSE` | The MIT license, the same as in the repository root |

The npm version is the moment of publishing; see "Version numbers".

### How the app fetches and checks

1. Request `{registry}/{name}/latest` to get `name`, `version` and `dist.integrity`. `name` must equal the app's built-in package name.
2. The version must have the form `year.monthday.hourminute`, and the N it converts to must be higher than that of the catalog on hand. Otherwise stop: the daily check costs only this one small request. Two kinds of version count as a failed check: one dated more than a day after the current time, and one lower than the highest version the official registry has confirmed. Without the first rule, a version with a future date would block every real catalog after it.
3. Download `{registry}/{name}/-/{name}-{version}.tgz`. The app builds this URL itself and caps the file at 8 MiB and the unpacked contents at 32 MiB. It computes the sha512 and compares it with `integrity`, accepting only values that start with `sha512-`.
4. Unpack and read `package/tools/*.toml`. For a file the app cannot read, it uses the built-in file of the same name; if it can read none, it rejects the package.
5. Save the tarball, the version and the `integrity`, and record the highest accepted N. At each startup, check the saved tarball again; if it fails, use the built-in catalog.

`catalog/catalog.toml` has two entries: `package` is the package name, and `published` says whether the package is on npm yet. A build with `published = false` sends no requests. The switch turned on only after the first publish: an app that asks about an unclaimed package name would accept a catalog from whoever registers the name first.

Which registry to ask follows the existing npm mirror switch in settings:

- Switch off: ask only `registry.npmjs.org`. When it is unreachable, do not fall back to the mirror; the settings page shows the reason and suggests turning on the mirror.
- Switch on: ask the official registry's `latest` first. If it answers, its version and `integrity` win, and the mirror only serves the file: download from npmmirror first, and from the official registry when the mirror lacks this version or its file does not match. When the official registry gives no answer, ask npmmirror's `latest` and use that answer.

This order does two things: the app gets new catalogs even while the mirror lags on an old version, and the official `integrity` covers the files the mirror serves.

A catalog accepted on the mirror's answer counts as "unconfirmed" and does not raise the highest version used for rollback protection. The next time the official registry answers, one of three cases applies:

| The official `latest` compared with the copy on hand | Result |
|---|---|
| Same version and `integrity` | The copy becomes confirmed, with the official registry as its source |
| Different, and the copy on hand is not older than the official version | Discard the copy on hand. A mirror copies the official registry and should have no version the official registry lacks |
| The official version is higher | Keep using the copy on hand, then switch to the new official version as usual |

The setting `catalog.url` now means "the address of an npm registry", for people with a self-hosted mirror on an internal network. When it is set, the app asks only that registry and trusts what it returns.

Measured on 2026-12-11:

- Both registries return the same `integrity` for `@babel/core/latest`.
- The tarball URL the app builds returns 200 on the official registry and redirects once to the CDN on npmmirror.
- renovate's `latest` on npmmirror was 45.20.7, while the official registry had 45.28.0, published 3 hours earlier.

### Changes to the app's code

- Removed: the `nsh-package` verification and the revocation list in `delivery.rs`, `catalog/roots.txt`, and `toolup-core`'s dependency on `nsh-package`. The signing libraries it pulled in (`ed25519-dalek`, `curve25519-dalek` and others) left both lock files with it.
- Kept: the built-in catalog as a fallback, accepting only higher versions, the fallback for unreadable files, `withdrawn`, the checks at startup and once a day, and the switch and the manual check in settings.
- Added: sha512 (`sha2` was already a dependency), tarball unpacking (`tar` and `flate2` were too), and a new file, `stamp.rs`, that converts between version numbers and times. Reading `latest` is the same request as `npm_latest` in `latest.rs`. The base64 encoding that `integrity` uses takes a dozen lines in `delivery.rs`, with no new dependency.
- `pack` and `inspect` in `delivery.rs` stay. They now assemble the npm package and read it back the way the app does, for the publishing tool.
- `build.rs` reads `package` and `published` from `catalog.toml` and computes the built-in catalog's N by the rules in "Version numbers".
- The settings page shows the catalog's date (converted from the version), the registry, the last check and any failure reason. The "signed at" field is gone. With the mirror on, the page says which registry has the final say.
- `tests/delivery.rs` is rewritten: the official registry and the mirror are two in-memory tables, and the tests cover the two registries disagreeing, the mirror lagging, the mirror's file not matching, and the official registry being unreachable.

### Version numbers

Nobody writes the version by hand. At the moment of publishing, the publish job takes the UTC time and writes it as `year.monthday.hourminute`. For example:

```text
Published at  2026-12-11 09:30 UTC
npm version   2026.1211.930
N             202612110930
```

SemVer forbids leading zeros, so January 5 becomes `105`, 09:30 becomes `930` and 00:05 becomes `5`. The app converts the three parts into N (year×10^8 + monthday×10^4 + hourminute) to compare them, and the settings page shows N as a date and time.

The publish job's rules:

| Case | Result |
|---|---|
| The tool files match `latest` on npm | No publish; the run succeeds |
| They differ | Publish, with the current time as the version |
| The version from the current time is not higher than `latest` | The run fails: two publishes happened within one minute, or the runner's clock is off. Start it again |

The publish job always checks out the latest commit on `main`. Rerunning an old run from the Actions page still publishes the latest catalog, so old content never goes out under a new version number.

The app's built-in catalog has no moment of publishing to take, so it gets its N from git at build time:

| Case | The built-in catalog's N |
|---|---|
| Normal build | The commit time of the last change to the tool files: `git log -1 --format=%ct -- catalog/tools` |
| Uncommitted changes to the tool files | The build time |
| Source archive without git | 0: accept whatever the registry has |

For the same catalog, the commit comes before the publish, so the built-in N is a little lower than the version this catalog gets when published. As a result:

- When the registry's catalog is newer than the built-in one, or the same, the app accepts it. When it is the same, the app downloads it once more, a few dozen KB.
- When a registry or mirror is stuck on a catalog older than the built-in one, the app rejects it and never falls back past its factory state.
- A local build with uncommitted tool file changes treats its own catalog as the newest, so an older catalog on the registry cannot replace it.

Once the app has accepted a package, both sides of each comparison are publish times.

Three notes:

- In a shallow clone, this git command returns HEAD's commit time, which is later than the real value. On the main branch it still sorts before the next catalog change, which is fine for test builds. Release builds need the full history.
- Since a person starts each publish, `main` often has catalog changes that are not published yet. An app built with those changes has a built-in N higher than the published version, and uses its own catalog. Only one case goes the other way: a catalog change committed before the last publish but pushed to `main` after it. The app then uses the older catalog from the registry until the next publish. Publishing the catalog before each new app release avoids that.
- The built-in N depends on the committer's clock. A wrong clock affects only how this one build compares with the registry's catalog. The runner's clock sets the order of published versions, and the committer's clock does not touch it.

The `version` field in `catalog/catalog.toml` and the handwritten `catalog/CHANGELOG.md` both go away. The package's `CHANGELOG.md` comes from `git log -- catalog/tools`, one commit per line: the date and the commit title. The package is public, so those titles become public too.

Measured on 2026-12-11: npm's own semver 7.8.6 accepts these versions and rejects forms with leading zeros. Sorting every minute of the 400 days from 2026-12-01 in this format, version order matches time order, across the year boundary too. This repository's built-in catalog computes N as 202612091705 today, and a clone with depth 1 computes 202612101617 (HEAD's time).

### Workflow

A new file, `.github/workflows/catalog-publish.yml`. A person has to start it: click Run workflow on the repository's Actions page, or run `gh workflow run catalog-publish.yml`. The skeleton:

```yaml
name: Publish catalog
on:
  workflow_dispatch:
    inputs:
      dry-run:
        description: Build the package and list what changed. Publish nothing.
        type: boolean
        default: false

permissions:
  contents: read

concurrency:
  group: catalog-publish
  cancel-in-progress: false

jobs:
  publish:
    if: github.ref == 'refs/heads/main'
    runs-on: ubuntu-latest
    environment: catalog
    permissions:
      contents: read
      id-token: write
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7
        with:
          ref: main
          fetch-depth: 0
          persist-credentials: false
      - uses: actions/setup-node@8fccf151e3ba8038c300f83b40c8fd1e94f9c5ce # v7
        with:
          node-version: 24
          registry-url: https://registry.npmjs.org
          package-manager-cache: false
      # Fetch the published package, check, assemble, publish
```

The `publish` job's steps:

1. Ask npm with `npm view` whether the package exists. If it does, fetch `latest` with `npm pack` and unpack it to compare contents. While the package does not exist, only `dry-run` can go on: a person publishes the first version.
2. Run `publish_catalog`. It validates the catalog, confirms that the tool files are committed, compares them with the published content by the table in "Version numbers", takes the current time as the version, generates `CHANGELOG.md`, writes the npm package directory, and reads the package back with the app's code to check it. The run's summary lists which tool files were added, changed or removed since the published version.
3. Without `dry-run`, run `npm publish`. The npm CLI exchanges GitHub's OIDC token for a one-time credential. With `dry-run`, run `npm pack --dry-run` to list the files in the package.
4. Wait for npm to release the version: ask for `latest` every 20 seconds until it is the version just published, for at most 30 minutes.
5. Ask npmmirror to sync the package: `PUT https://registry-direct.npmmirror.com/-/package/toolup-catalog/syncs`, with no headers and no body. If step 4 waits the full 30 minutes without seeing the version, send the request anyway and log a warning. A failed request also only logs a warning and does not fail the publish.

Why the sync step: in a sample on 2026-12-11, npmmirror still lacked renovate's newest version 3 hours after its release, while it already had a version of `@types/node` published 6 hours earlier. The endpoint comes from the source of the sync button on npmmirror's web page (cnpmweb): the button sends this request anonymously and gets back 201 and a task id on success. cnpmcore's `syncMode` setting decides whether it accepts such requests; I could not find npmmirror's live value.

On 2026-12-11, at the first publish from the workflow, npmmirror accepted the request (it returned `{"ok":true,...,"state":"waiting"}`) and finished syncing within seconds, but it copied the previous version: npm released the new version about 2 minutes after accepting it, and until then `latest` still pointed at the old one. Step 4 exists for this.

Constraints:

- The workflow has no secrets.
- Merging into `main` does not publish. `ci.yml` still runs the core library's tests on every push and PR, and one of them checks the built-in catalog.
- Starting the workflow requires write access to the repository. The person starting it can pick a branch, so the job runs only on `main` and skips any other branch.
- It checks out the latest commit on `main` with the full history (`fetch-depth: 0`), which the change log needs.
- Trusted publishing requires npm 11.5.1 or later and Node 22.14.0 or later, and supports only GitHub-hosted runners.
- The publish job uses no cache (npm's documentation recommends this), pins actions by commit hash, and passes `--locked` to cargo.
- A trusted publisher's configuration names the repository, the workflow file name and the environment name, with no branch. Going by the documentation, without an environment a workflow of the same name on any branch could publish. Limiting the environment `catalog` to `main` ties publishing to `main`.
- Only one publish job runs at a time.
- The design document requires real runs of the recipes on all three platforms before publishing. That is separate work, and this RFC only leaves room for it: once it exists, the `publish` job `needs` it.

### Identity and trust

| | Where | What it can do | If it goes wrong |
|---|---|---|---|
| The package on npm | Your npm account, with 2FA | Publish versions, change the trusted publisher | Ask npm to recover the account. If that fails, change the package name and release a new app |
| The trusted publisher | The package's settings on npm: repository, workflow file name, environment name | Let that workflow publish | Delete it in the package settings |
| The registries the app asks | `registry.npmjs.org`, plus npmmirror when the user turns on the mirror switch | Tell the app the latest version and its `integrity`, serve files | If the mirror goes bad, the user turns off the mirror switch, and the app asks only the official registry. While the official registry is unreachable and the mirror is compromised, mirror users would receive a forged catalog |

The repository was private until 2026-12-11, with two consequences:

- The environment `catalog` exists from the start, and allows deployments only from `main`. According to GitHub's documentation, environments and branch limits in private repositories need a Pro or Team plan. In a public repository the Free plan has them.
- npm generates no provenance when publishing from a private repository, so `2026.1211.218` has none. From a public repository, trusted publishing adds it, and anyone can see on npmjs.com which commit each version came from. The first publication after the repository went public (2026-12-12) failed: npm checks that `package.json` names the repository in the provenance (`repository.url`), and the package named none. The package names `https://github.com/fengmk2/toolup` now.

### Approval before publishing

Decided: once a person starts the workflow, it runs `npm publish` directly, without npm's staged publishing (2026-12-11). npm limits a new trusted publisher to `npm stage publish` by default, so the configuration has to tick the option that allows `npm publish`.

All the gates are on GitHub: a stolen account with write access to the repository, or a compromised workflow, can ship a catalog to users. Three things guard it: 2FA on the GitHub account, the branch limit on the environment `catalog`, and 2FA on the npm account with tokens disallowed.

To add a gate outside GitHub later, change two places: replace the workflow's command with `npm stage publish`, and take away the trusted publisher's permission to run `npm publish`. After that, someone has to approve each publish on npm with 2FA.

Two rules on the app side stay fixed: the user starts every install, update and uninstall, and the confirmation dialog shows the full command about to run.

### First launch

These steps run once. All of them were done on 2026-12-11:

1. In the repository's GitHub settings, create the environment `catalog`, with deployments allowed only from `main`.
2. Publish a placeholder version by hand: only `package.json`, `README.md` and `LICENSE`, no tool files. It exists only to claim the package name.
3. Once the workflow is on `main`, add the trusted publisher: `npm trust github toolup-catalog --file catalog-publish.yml --repo fengmk2/toolup --env catalog --allow-publish`. npm does not validate these values when saving them.
4. `npm access set mfa=publish toolup-catalog`, the same as "Require two-factor authentication and disallow tokens" on the web page. Trusted publishing keeps working.
5. Within 2 days of step 3, start the workflow. It publishes the catalog on `main`, and this run also proves that npm accepts versions from the workflow.
6. Set `published` in `catalog/catalog.toml` to `true`. Only apps built after that fetch the catalog.

Basis: the help for `npm trust` says the package must already exist, and npm's documentation says a new configuration must see its first successful publish within 2 days, or it expires and can be neither used nor changed.

Step 2 publishes a placeholder instead of the current catalog because the workflow does not publish when the tool files match npm. If the first version were the current catalog, the workflow would have nothing to publish within the 2 days, and the configuration would expire. The placeholder has no tool files, so the app will not accept it, and the workflow's first run publishes all 14 tool files.

Steps 2 and 6 cannot swap places: an app with `published = true` asks about this package name, so the name has to be ours first.

What happened on 2026-12-11:

- After step 2's `npm publish`, npm first set a `0.0.0-stage` version as `latest`, described as a temporary placeholder for a staged publish. About a minute and a half later it released the placeholder version `2026.1211.209`, without anyone approving anything. `0.0.0-stage` stays in the version list.
- Step 5's workflow published `2026.1211.218`, with 14 tool files. npm recorded the publisher as "GitHub Actions", with the trusted publisher's configuration id, which shows the configuration took effect.

### When something fails

| Case | What to do |
|---|---|
| The publish job fails midway | Start it again. If npm already has the same content, it does not publish a second copy |
| The catalog changed, but nobody started a publish | The app keeps the old catalog. After merging the withdrawal of a broken recipe, start a publish right away |
| A published catalog has a problem | Publish a new version with the fix, or mark the recipe `withdrawn`. Old versions stay on npm, and the app only takes higher versions |
| The mirror's file does not match `integrity` | Download from the official registry instead. If that is unreachable too, reject the package, show the reason on the settings page, and keep the catalog on hand |
| The app accepted a mirror's catalog while the official registry was unreachable | It counts as unconfirmed. Once the official registry answers, the app compares once and discards it on a mismatch, then falls back to the built-in catalog or switches to the official version |
| Someone starts the workflow before the package exists on npm | The run fails and says why. With `dry-run` ticked, it builds the package and lists its contents as usual |
| The mirror lags on an old version | With the mirror switch on, the official registry's answer wins when there is one, so the app still gets the new catalog. When the official registry is unreachable, the app cannot tell |
| npm or the mirror is unavailable | The app keeps the catalog on hand, or the built-in one if it has none |

## What changed after acceptance

Finished on 2026-12-11, none of it committed yet:

- `product-design.md`: section 7.5 rewritten to match this RFC, D13 updated, section 11's three open items ("delivery address", "root key", "catalog package id") replaced by "the catalog's first publish", and two rows of the risk table changed to npm account 2FA, trusted publishing and the mirror.
- The versioning and publishing section of `catalog/README.md`, and the paragraphs on catalog delivery in `README.md`.
- Code: see "Changes to the app's code".
- Workflow: `.github/workflows/catalog-publish.yml`.
- `LICENSE` in the repository root.

The end of section 7.5 in `product-design.md` lists what has and has not been verified.

## Out of scope

- Real runs of the recipes on all three platforms.
- Shipping icons with the catalog.
- Republishing on a schedule to prove the catalog is still current.
- The app verifying npm provenance.

## Other approaches considered

| Approach | Why not |
|---|---|
| Sign ourselves (draft 1) | See "Why neither sign nor verify signatures" |
| Verify npm's registry signatures (drafts 2 and 3) | See "Why neither sign nor verify signatures" |
| The app verifies npm provenance | Private repositories get no provenance, and the app would have to carry Sigstore verification. Worth another look now that the repository is public: it would bind "which workflow in which repository" into the check and cover the stolen npm account row |
| GitHub release assets | Access from mainland China is unreliable, and the workflow would need `contents: write` |
| Publish on every merge into `main` (draft 2) | Every merge would publish a version, half-done work included, and no person would decide when to publish |
| npm staged publishing: approve each publish on npm with 2FA | Protects against a stolen GitHub account. We chose not to use it, to keep publishing a single step |
| Reviewers on a GitHub environment | On the Free, Pro and Team plans, only public repositories get them, and the gate stays on GitHub |
| Version numbers written by hand (draft 2) | One more manual step, and a forgotten bump needs a follow-up commit |
| Version from the commit time | The same catalog would get the same number in the app and on npm, and a rerun could never repeat a version. But the version would read as the commit date, which for a PR merged with a merge commit can be days before the publish, and publish order would depend on committers' clocks |
| CI computes the version and commits it back to `main` | The workflow would need write access to the repository, and every local push would need a pull first |

## Decided

Confirmed on 2026-12-11:

- No signing of our own, and no verification of npm's registry signatures. The app trusts the npm registry it asks, checks `integrity`, and lets the official registry's answer win when there is one.
- The package name is `toolup-catalog`.
- Version numbers come from the UTC time at the moment of publishing, in the form `year.monthday.hourminute`.
- A person starts the workflow by hand; merging into `main` does not publish.
- The workflow runs `npm publish` directly, without npm's staged publishing.
- The environment `catalog` exists from the start and allows only `main`.
- After publishing, the workflow asks npmmirror to sync; a failed sync does not fail the publish.
- With the mirror switch off and the official registry unreachable, the app does not fall back to npmmirror.
- MIT license.

Decided during implementation (2026-12-11), missing from draft 4 or worded differently there:

- `catalog/catalog.toml` uses the `published` switch to decide whether the app asks a registry. Draft 4 said to write the package name into the file after the first publish. The package name now stays in the file all along, because the publishing tool needs it.
- With the mirror on, the app asks the official registry first, and the mirror only when the official registry gives no answer. Draft 4 said to ask both. This saves a request and gives the same result.
- A catalog accepted on the mirror's answer counts as unconfirmed, and the app checks it once the official registry answers again.
- The app rejects versions dated more than a day after the current time.
- Unpacking stops at 32 MiB.
- The package includes `LICENSE`.
- While the package is not on npm, the workflow allows only `dry-run`.
- The first version on npm is a placeholder without tool files, and the workflow publishes the real catalog first. The publishing tool treats a published package without `tools/` as having no tool files.

## Left for you

- The copyright line in `LICENSE` reads "Toolup contributors", filled in during implementation. Please confirm it.
- The package's `CHANGELOG.md` makes public the titles of commits that changed tool files. `2026.1211.218` already has two.

## References

Read on 2026-12-11. This document's claims about npm and GitHub rest on these pages:

- npm trusted publishing: https://docs.npmjs.com/trusted-publishers
- npm staged publishing: https://docs.npmjs.com/staged-publishing
- npm registry signatures: https://docs.npmjs.com/about-registry-signatures
- Verifying npm registry signatures: https://docs.npmjs.com/verifying-registry-signatures
- npm provenance: https://docs.npmjs.com/generating-provenance-statements
- GitHub environments: https://docs.github.com/en/actions/reference/workflows-and-actions/deployments-and-environments
- GitHub workflow syntax (`permissions`): https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax
- Running a GitHub workflow by hand: https://docs.github.com/en/actions/how-tos/manage-workflow-runs/manually-run-a-workflow
- cnpmcore's sync API: https://github.com/cnpm/cnpmcore/blob/master/docs/internal-api.md
- Source of npmmirror's web page (the sync button): https://github.com/cnpm/cnpmweb
- GitHub concurrency control: https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-workflow-concurrency
