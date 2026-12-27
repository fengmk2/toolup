// What the core hands over as JSON (`crates/toolup-core`: `catalog.rs`, `delivery.rs`, `scan.rs`,
// `outside.rs`, `tasks.rs`, `diagnose.rs`, `history.rs`, `rules.rs`, `manifest.rs`, `settings.rs`,
// `shell.rs`), and the calls into it.
import { setColorScheme } from "nsh";
import { setLocale } from "nsh/i18n";
import { Toolup } from "toolup-native";

export type Platform = "macos" | "linux" | "windows";

export type Source =
  | "script"
  | "direct"
  | "homebrew"
  | "winget"
  | "scoop"
  | "npm"
  | "cargo"
  | "uv"
  /** Vite+ keeps this Node.js or package manager, through `vp env`. */
  | "vite-plus"
  | "manager"
  | "system"
  | "unknown";

export type Standing = "recommended" | "other-source" | "read-only";

/** The user's rule about the updates of one installation: stay at `version`, or leave `version` out. */
export type Rule = { kind: "pin" | "skip"; version: string };

/** What the user asks about the updates of one installation. `clear`: no rule. */
export type Choice = "pin" | "skip" | "clear";

/** A text of the catalog, in the app's two languages. */
export type Text2 = { en: string; zh: string };

export type Recipe = {
  platforms: Platform[];
  reason: Text2;
  docs: string;
  requires: string[];
  /** Why the catalog took the method back: Toolup installs and updates nothing with it. */
  withdrawn?: Text2 | null;
  /** Once the tools of `requires` are installed, the core offers this method and no other. */
  takes_over?: boolean;
  /**
   * `source` is "unsupported", "unavailable" or "needsnewerapp" when the recipe installs nothing
   * here: "unavailable" when the tool does not run here. A "script" with `install` null: you install
   * the tool by hand, and Toolup updates it. A "vite-plus" one names what `vp env` installs in
   * `component`.
   */
  method: { source: string; package?: string; install?: string[][] | null; component?: "node" | "npm" | "pnpm" | "yarn" | "bun" };
};

export type Tool = {
  id: string;
  name: string;
  description: Text2;
  homepage: string;
  category: string;
  bins: string[];
  recipes: Recipe[];
};

export type Instance = {
  source: Source;
  /** The version manager's name when `source` is "manager". */
  manager: string | null;
  package: string | null;
  version: string | null;
  bin: string;
  /** Where the executable is. `null` for a package whose executable the scan did not find. */
  path: string | null;
  real_path: string | null;
  /** PATH has the executable. */
  on_path?: boolean;
  /** PATH resolves the tool's name to this installation. */
  active: boolean;
  standing: Standing;
  /** The newest version the installation's source offers, once the update check ran. */
  latest?: string | null;
  outdated?: boolean;
  /**
   * Its source keeps it where it is (a crate from a Git repository, a uv tool with a version
   * constraint, an exact default version set in Vite+): no update is offered.
   */
  held?: boolean;
  /** The user's rule, while it is in force: no update is offered, also when `outdated`. */
  rule?: Rule | null;
  /** What opening it does: its app, or its command in a new terminal window, running or at the prompt. `null`: Toolup does not open it. */
  opens?: { with: "app"; path: string } | { with: "terminal" } | null;
};

export type ToolReport = {
  id: string;
  name: string;
  category: string;
  /** The source of the catalog's recipe on this platform, `null` without one. */
  recipe_source: Source | null;
  instances: Instance[];
};

/**
 * A package the catalog does not list, by its source and name: `homebrew:wget`. `dependency`: it came in with
 * a package that needs it. `needed_by`: the installed packages that need it. `installed_at`: seconds since 1970.
 * `page`: its page at the registry. `problem`: what the update check could not find out about it.
 */
export type OtherPackage = {
  id: string;
  name: string;
  bins: string[];
  dependency?: boolean;
  needed_by?: string[];
  installed_at?: number | null;
  page?: string | null;
  problem?: string | null;
  instances: Instance[];
};

/**
 * A command no package manager Toolup reads put there. `real_path`: where the link at `path` leads. With
 * `commands`, `path` is a directory with that many of them.
 */
export type Stray = { name: string; path: string; real_path: string | null; on_path: boolean; changed_at: number | null; commands: number | null };

/** A version that Vite+'s shim runs from the home directory and that Vite+ has not downloaded yet. */
export type Pending = { tool: string; version: string };

export type Report = {
  platform: Platform;
  /** The user's home directory. */
  home: string;
  tools: ToolReport[];
  others: OtherPackage[];
  /** Commands of unknown origin, the ones that changed last first. */
  strays?: Stray[];
  elapsed_ms: number;
  /** The update check ran on this report. */
  checked?: boolean;
  /** What the update check could not find out. */
  problems?: string[];
  /** What is wrong with the installations. The commands PATH resolves to an older version come first. */
  findings?: Finding[];
  /** The tools whose Vite+ shim would download a version at its next run. Such a shim is no installation. */
  pending?: Pending[];
  /** The sources that did not say what they installed. Their packages are missing here. */
  unanswered?: Source[];
};

/**
 * `shadowed`: PATH resolves the tool's command to one installation, and another has a newer version.
 * `duplicate`: the tool is installed more than once. `active`: the installation PATH resolves to, by its place
 * among the tool's installations, `null` when PATH has none. `newer`: the ones with a newer version, newest first.
 */
export type Finding = { kind: "shadowed" | "duplicate"; tool: string; active: number | null; newer: number[] };

/** `migrate`: install the catalog's way, then uninstall one installation from another source. */
export type Action = "install" | "update" | "uninstall" | "migrate";

/** What the user asks for. `instance` is the installation's place in `ToolReport.instances`. `tool` may be the id of an `OtherPackage`. */
/** `path`: the answer to the plan's offer to put the bin directory on PATH. Left out: as the user answered last. */
/** `recipe`: the install method the user picked, as its place in `Tool.recipes`. Left out: the recommended one. */
export type Request = { action: Action; tool: string; instance?: number | null; path?: boolean | null; recipe?: number | null };

/** A command in the bin directory, and the executable of the release it links to. */
export type Link = { at: string; file: string };

/**
 * `run`: a command. `env` has the variables that point a package manager at a mirror.
 * `verify`: a check that the catalog's installation is there and runs. The task stops when it is not.
 * `direct`: an official binary that Toolup downloads, verifies, unpacks and links itself. `{version}` in
 * its names stands for the latest version, which the task finds when it runs.
 * `path`: a line the task adds to the configuration of the user's shell.
 * `account_path`: on Windows, the directory the task puts first in the PATH of the user's account.
 */
export type Step =
  | { kind: "run"; program: string; args: string[]; env?: [string, string][] }
  | { kind: "remove"; path: string }
  | { kind: "verify"; last: boolean }
  | { kind: "direct"; repo: string; tag: string; asset: string; checksum: string | null; dir: string; links: Link[] }
  | { kind: "path"; file: string; line: string }
  | { kind: "account_path"; dir: string };

/**
 * PATH does not have `dir`. `line` in `file` puts it there, and `add` says whether the plan adds it. On Windows
 * `file` and `line` are `null`: the directory goes into the PATH of the user's account.
 */
export type PathLine = { dir: string; file: string | null; line: string | null; add: boolean };

export type Plan = {
  tool: string;
  name: string;
  action: Action;
  source: Source;
  /** The install method an install or a switch uses, as its place in `Tool.recipes`. */
  recipe?: number | null;
  steps: Step[];
  /** Paths the plan's commands delete themselves, as the catalog says. */
  also_deletes?: string[];
  /** The installation a migration replaces. Not `removed`: Toolup cannot uninstall it, and it stays. */
  replaces?: { source: Source; path: string | null; removed: boolean } | null;
  /** The plan links a command into a directory that PATH does not have. */
  path?: PathLine | null;
  /** The proxy the user set, without its login: the plan's commands and downloads go through it. */
  proxy?: string | null;
};

/**
 * Why Toolup does not offer an action. `kept-by-vite-plus`: Vite+ keeps the installation, and Toolup
 * does not uninstall it. `not-offered`: the request's `recipe` is not among the methods offered now.
 * `not-on-list`: the catalog does not have the package, and the user's list does not name it.
 */
export type Refusal =
  | {
      reason: "unknown-tool" | "no-recipe" | "needs-newer-app" | "already-installed" | "no-instance" | "read-only" | "held" | "same-place" | "by-rule" | "kept-by-vite-plus" | "not-offered" | "not-on-list";
    }
  | { reason: "requires"; tools: string[] }
  | { reason: "withdrawn"; why: Text2 }
  | { reason: "source-not-ready"; source: Source }
  /** These installed packages need the package, so it stays. */
  | { reason: "needed-by"; packages: string[] }
  | { reason: "in-the-way"; path: string };

/**
 * A plan with its steps as text (a command line, or the path to delete), or the refusal. An install
 * also has `methods`: the install methods the core offers on this machine, as places in
 * `Tool.recipes`, the recommended one first. Empty: none here. Without it, the method is the
 * tool's first recipe for the report's platform, as before a platform had several.
 */
export type Planned = ({ plan: Plan; lines: string[]; refusal?: undefined } | { refusal: Refusal; plan?: undefined }) & { methods?: number[] };

/** A request the core gave a plan for. */
export type Offer = { request: Request; plan: Plan; lines: string[] };

export type Status = "queued" | "running" | "succeeded" | "failed" | "cancelled";

/** `at`: seconds since 1970. `file`: the task's record in the history, once it is over. */
export type TaskEvent =
  | { event: "task"; id: number; plan: Plan; lines: string[] }
  | { event: "status"; id: number; status: Status; message: string | null; at: number; file?: string | null }
  | { event: "line"; id: number; text: string };

/** A task that ended, from the history: the end of its output, and how many lines came before. */
export type Past = {
  file: string;
  earlier: number;
  record: { plan: Plan; steps: string[]; status: Status; message: string | null; output: string[]; added: number; ended: number };
};

export type Scan = { report: Report; catalog: Map<string, Tool> };

/** Scans this machine and reads the catalog. */
export async function scan(): Promise<Scan> {
  const report: Report = JSON.parse(await Toolup.scan());
  const tools: Tool[] = JSON.parse(await Toolup.catalog());
  return { report, catalog: new Map(tools.map((tool) => [tool.id, tool])) };
}

/** Asks each source for its latest versions. Resolves to the report with them filled in. */
export async function check(report: Report): Promise<Report> {
  return JSON.parse(await Toolup.check(JSON.stringify(report)));
}

// The same report goes to the core with every request.
const reportJson = new WeakMap<Report, string>();

function json(report: Report): string {
  let text = reportJson.get(report);
  if (text === undefined) reportJson.set(report, (text = JSON.stringify(report)));
  return text;
}

/** What `request` would run, without running it. */
export async function plan(report: Report, request: Request): Promise<Planned> {
  const answer = JSON.parse(await Toolup.plan(json(report), JSON.stringify(request)));
  if (answer.error) throw new Error(answer.error);
  return answer;
}

/** `request` with its plan, or `null` when Toolup does not offer it. */
export async function offer(report: Report, request: Request): Promise<Offer | null> {
  const planned = await plan(report, request);
  return planned.plan ? { request, plan: planned.plan, lines: planned.lines } : null;
}

/** Starts the task of `request` and resolves to its id. */
export async function start(report: Report, request: Request): Promise<number> {
  const answer = JSON.parse(await Toolup.start(json(report), JSON.stringify(request)));
  if (typeof answer.id !== "number") throw new Error(answer.error ?? `refused: ${answer.refusal?.reason}`);
  return answer.id;
}

/** Opens the installation at `instance` of a tool, as its `opens` says. Throws what the system said against it. */
export async function openInstance(report: Report, tool: string, instance: number): Promise<void> {
  await Toolup.open(json(report), JSON.stringify({ tool, instance }));
}

/** The task events after the first `cursor` ones. Waits a moment for one when there is none. */
export async function events(cursor: number): Promise<{ cursor: number; events: TaskEvent[] }> {
  return JSON.parse(await Toolup.events(cursor));
}

export async function cancel(id: number): Promise<void> {
  await Toolup.cancel(id);
}

/** The tasks that ended, oldest first. */
export async function history(): Promise<Past[]> {
  return JSON.parse(await Toolup.history());
}

/** What asking once more for the task of `plan` would run now, or `null` when Toolup does not offer it. */
export async function again(report: Report, plan: Plan): Promise<Offer | null> {
  const answer = JSON.parse(await Toolup.again(json(report), JSON.stringify(plan)));
  if (answer.error) throw new Error(answer.error);
  return answer.plan ? { request: answer.request, plan: answer.plan, lines: answer.lines } : null;
}

/** Sets the rule of one installation and resolves to the report with the rules applied. */
export async function setRule(report: Report, tool: string, instance: number, rule: Choice): Promise<Report> {
  const answer = JSON.parse(await Toolup.rule(json(report), JSON.stringify({ tool, instance, rule })));
  if (!answer.report) throw new Error(answer.error ?? "the core gave no report");
  return answer.report;
}

/** The mirror preset: `on` for all registries, and one switch per registry to leave it out. `asked`: the user answered the question about mirrors. */
export type Mirrors = { on: boolean; asked: boolean; npm: boolean; homebrew: boolean; cargo: boolean; uv: boolean };

/** The language the app shows. `system`: the system's. */
export type Language = "system" | "en" | "zh";

/** The appearance the app shows. `system`: the system's, following a change there. */
export type Appearance = "system" | "light" | "dark";

/**
 * `proxy`: `http://host:port`, or empty for none of Toolup's own. `catalog.auto`: the app looks for a newer catalog
 * at start and once a day. `list.source`: a link or a path, empty for no list; `list.auto`: the app asks a link at
 * start and once a day.
 */
export type Settings = {
  path_declined: boolean;
  /** Toolup put the bin directory in the PATH of the user's account, on Windows. */
  path_account: boolean;
  proxy: string;
  mirrors: Mirrors;
  catalog: { auto: boolean; url: string };
  list: { source: string; auto: boolean };
  language: Language;
  appearance: Appearance;
};

/**
 * The catalog the app works with, and its last look for a newer one. Times are seconds since 1970.
 * `at`: when the catalog was published, and for the one built into the app when its tool files last
 * changed; `null` for a build that does not know. `source`: the npm registry the catalog came from,
 * `null` for the built-in one. `unread`: its files that need a newer app. `address`: the registry the app
 * asks, `null` when this build takes no other catalog. `mirror`: the mirror it downloads from first, with
 * the npm mirror of the settings on. `checked.error`: why the last look gave nothing.
 */
export type CatalogStatus = {
  info: { version: number; builtin: number; at: number | null; source: string | null; unread: string[] };
  address: string | null;
  mirror: string | null;
  checked: { at: number | null; error: string | null; fetched: number | null };
};

/** The mirror of one registry in the preset, and who runs it. */
export type Mirror = { source: "npm" | "homebrew" | "cargo" | "uv"; by: string; url: string };

/**
 * Where the bin directory of official binaries stands with PATH. `file` and `line`: the configuration file of
 * the user's shell and the line for it, `null` for a shell Toolup does not know and on Windows. `account`: on
 * Windows, the directory goes into the PATH of the user's account. `added`: the file has the line, or the PATH
 * of the account has the directory. `ours`: Toolup put it there, so Toolup can take it out.
 */
export type PathState = {
  dir: string;
  on_path: boolean;
  file: string | null;
  line: string | null;
  account: boolean;
  added: boolean;
  ours: boolean;
};

/** The settings and what the settings page shows beside them. `inherited_proxy`: the proxy this program started with. */
export type Preferences = {
  settings: Settings;
  file: string;
  mirrors: Mirror[];
  inherited_proxy: string | null;
  path: PathState;
  catalog: CatalogStatus;
  /** How this program was installed, which says how the terminal app updates. `null`: from a release. */
  installed_by: Source | null;
};

function preferencesOf(text: string): Preferences {
  const answer = JSON.parse(text);
  if (answer.error) throw new Error(answer.error);
  return answer;
}

/** How this program was installed, which says how it updates. `null`: a copy from a release. */
export async function installedBy(): Promise<Source | null> {
  return JSON.parse(await Toolup.installedBy());
}

export async function preferences(): Promise<Preferences> {
  return preferencesOf(await Toolup.settings());
}

/** Keeps the proxy and the mirrors, and with `catalog` whether the app looks for a newer catalog by itself. Rejects with what is wrong with the proxy. */
export async function configure(proxy: string, mirrors: Mirrors, catalog?: { auto: boolean }): Promise<Preferences> {
  return preferencesOf(await Toolup.configure(JSON.stringify({ proxy, mirrors, catalog })));
}

// Who wants the preferences each look ends with.
const lookers = new Set<(preferences: Preferences) => void>();

/** Calls `fn` with the preferences of every look for a newer catalog that ends from now on. The function it returns stops that. */
export function onLook(fn: (preferences: Preferences) => void): () => void {
  lookers.add(fn);
  return () => void lookers.delete(fn);
}

/**
 * Asks for a newer catalog: at the app's start, once a day while it runs, or because the user asked.
 * `updated`: the app works with another catalog now, so the last scan is out of date.
 */
export async function lookForCatalog(ask: "start" | "daily" | "manual"): Promise<{ updated: boolean; preferences: Preferences }> {
  const looked = JSON.parse(await Toolup.refresh(ask));
  for (const fn of lookers) fn(looked.preferences);
  return looked;
}

/**
 * Why a link or a file gives no list. `detail`: what the network, the system or the TOML parser said.
 * `needs-newer-app`: the list has a higher `format` than this version reads.
 */
export type Unreadable = { kind: "no-answer" | "not-toml"; detail: string } | { kind: "too-large" | "too-many" | "web-page" | "no-format" | "needs-newer-app" };

/**
 * The user's list. `source`: the link or the path as the settings have it, empty for none; `shown`: the same without
 * what may be secret in a link. `in_force`: there is a list to work with, which may be the copy kept from `fetched`
 * while the last answer was a `problem`. `checked`: when the app asked the link last. Times are seconds since 1970.
 */
export type ListStatus = {
  source: string;
  shown: string;
  link: boolean;
  auto: boolean;
  name: string | null;
  in_force: boolean;
  entries: number;
  checked: number | null;
  fetched: number | null;
  problem: Unreadable | null;
};

/**
 * An entry of the list on this machine. `id`: what a request and the report call it. `source` and `page` (at the
 * registry): of a package, `null` for a tool of the catalog. `added`: when the entry came into the list after the user
 * gave its link. `missing`: Toolup can install it, once the tools of `after` (ids) are there. `by-hand`: Toolup has no
 * way to. `not-here`: not for this platform. `unknown`: its package manager did not say what it installed.
 */
export type ListRow = { id: string; name: string; source: Source | null; page: string | null; added: number | null } & (
  | { state: "installed" | "not-here" | "unknown" }
  | { state: "missing"; after: string[] }
  | { state: "by-hand"; why: Refusal }
);

/** An entry this version of the app does not understand. */
export type ListFault = { entry: string; why: "bad-name" | "unknown-source" | "unknown-tool" | "unknown-formula" | "unknown-key" | "not-a-name" };

/** A tool the list does not name and something on it needs. `installs`: Toolup can install it now. `by`: names. */
export type Needed = { id: string; name: string; installed: boolean; installs: boolean; by: string[] };

/** `extra`: the ids of what the user installed and the list does not name. */
export type Compared = { rows: ListRow[]; faults: ListFault[]; extra: string[]; needed: Needed[] };

/** `compared`: `null` without a list, without one that reads, and before the first scan. */
export type Listing = { status: ListStatus; compared: Compared | null };

/** Why an address, or a path to write to, is of no use. `not-a-path`: not from the root or from `~`. */
export type RefusedPath = { kind: "not-https" | "not-a-path" | "exists" } | { kind: "not-written"; detail: string };

/** The user's list beside what `report` has. `null`: its status alone. */
export async function listing(report: Report | null): Promise<Listing> {
  return JSON.parse(await Toolup.listing(report ? json(report) : ""));
}

/** Asks the link of the list for it. What came of it is in the next `listing`. */
export async function refreshList(ask: "start" | "daily" | "manual"): Promise<void> {
  await Toolup.refreshList(ask);
}

/** Keeps where the list is, or says why the address is of no use. */
export async function setList(source: string, auto: boolean): Promise<{ preferences: Preferences } | { refused: RefusedPath }> {
  const text = await Toolup.setList(source, auto);
  const refused: RefusedPath | undefined = JSON.parse(text).refused;
  return refused ? { refused } : { preferences: preferencesOf(text) };
}

/** A list of what the user put on this machine, as the text of a file. */
export async function exportList(report: Report): Promise<string> {
  return await Toolup.exportList(json(report));
}

/** Writes `text` into a new file, and gives its path or why there is none. */
export async function saveList(path: string, text: string): Promise<{ file: string } | { refused: RefusedPath }> {
  return JSON.parse(await Toolup.saveList(path, text));
}

/** The locale tag the app shows for each language. */
const LOCALES: Record<Exclude<Language, "system">, string> = { en: "en-US", zh: "zh-CN" };

/** Shows the app in the language and the appearance of `settings`. */
export function show(settings: Pick<Settings, "language" | "appearance">) {
  setLocale(settings.language === "system" ? null : LOCALES[settings.language]);
  setColorScheme(settings.appearance);
}

/** Keeps the language and the appearance, and shows the app in them. */
export async function display(language: Language, appearance: Appearance): Promise<Preferences> {
  const kept = preferencesOf(await Toolup.display(language, appearance));
  show(kept.settings);
  return kept;
}

/** Adds the line that puts the bin directory on PATH to the configuration of the user's shell, or takes it out. */
export async function setPath(add: boolean): Promise<Preferences> {
  return preferencesOf(await Toolup.path(add));
}

/** Toolup's repository, which has the catalog's source. */
export const REPOSITORY = "https://github.com/fengmk2/toolup";

/** The tool's file in the catalog's source, as the repository has it now: its recipes, its update check. */
export function catalogFile(id: string): string {
  return `${REPOSITORY}/blob/main/catalog/tools/${id}.toml`;
}

/** You install the tool by hand, and Toolup only updates it: Homebrew, whose installer asks for a password. */
export function byHand(recipe: Recipe | undefined): boolean {
  return recipe?.method.source === "script" && recipe.method.install === null;
}

/** The package in the shape of a tool, without an install method: its updates, rules and tasks work as a tool's. */
export function packageAsTool(other: OtherPackage): ToolReport {
  return { id: other.id, name: other.name, category: "", recipe_source: null, instances: other.instances };
}

/** An update Toolup offers: a newer version that no rule of the user holds back. */
export function updatable(instance: Instance): boolean {
  return instance.outdated === true && !instance.rule;
}

/** The installation that stands for the tool in the table: the one PATH resolves to, else the first. */
export function leading(tool: ToolReport): Instance {
  return tool.instances.find((instance) => instance.active) ?? tool.instances[0];
}

/**
 * An installation from a source Toolup manages that is not the recipe's. A tool without a recipe
 * on this platform has no recommended source to differ from.
 */
export function fromOtherSource(tool: ToolReport, instance: Instance): boolean {
  return instance.standing === "other-source" && tool.recipe_source !== null;
}
