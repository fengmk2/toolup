// `nsh test` runs the app headless. Stand-ins take the place of the core: the scan is a fixed
// report, the update check a fixed answer, a task "runs" by adding its events to a list, and the
// history, the rules about updates, the settings and the address of a newer catalog live in the
// test. So these tests do not depend on what this machine has installed, and they change nothing
// on it.
// Stand-ins work in headless runs only: `machine.test.tsx` is the file to run on a platform
// (`--target`).
import { expect, open, test } from "nsh/test";
import { fitColumns } from "./src/Installed";
import { updateCommand } from "./src/selfUpdate";
import type { Appearance, CatalogStatus, Compared, Finding, Instance, ListStatus, Mirror, Mirrors, OtherPackage, Past, PathLine, PathState, Plan, Preferences, Recipe, Report, Language, Request, Rule, Settings, Source, Status, Step, TaskEvent, Tool } from "./src/core";

const text = (en: string, zh: string) => ({ en, zh });

const catalog: Tool[] = [
  {
    id: "uv",
    name: "uv",
    description: text("A Python package and project manager.", "Python 的包和项目管理器。"),
    homepage: "https://docs.astral.sh/uv/",
    category: "package-managers",
    bins: ["uv", "uvx"],
    recipes: [
      {
        platforms: ["macos", "linux"],
        reason: text("The official documentation lists this script first.", "官方文档把这个脚本列在第一位。"),
        docs: "https://docs.astral.sh/uv/getting-started/installation/",
        requires: [],
        method: { source: "script" },
      },
    ],
  },
  {
    id: "node",
    name: "Node.js",
    description: text("A JavaScript runtime.", "JavaScript 运行时。"),
    homepage: "https://nodejs.org/",
    category: "runtimes",
    bins: ["node"],
    recipes: [
      {
        platforms: ["macos", "linux", "windows"],
        reason: text("The install method is not decided yet.", "装法还没有确定。"),
        docs: "https://nodejs.org/en/download",
        requires: [],
        method: { source: "unsupported" },
      },
    ],
  },
  {
    id: "ripgrep",
    name: "ripgrep",
    description: text("A fast search tool.", "快速的搜索工具。"),
    homepage: "https://github.com/BurntSushi/ripgrep",
    category: "modern-unix",
    bins: ["rg"],
    recipes: [
      {
        platforms: ["macos"],
        reason: text("The official documentation lists Homebrew for macOS.", "官方文档把 Homebrew 列为 macOS 上的安装方式。"),
        docs: "https://github.com/BurntSushi/ripgrep#installation",
        requires: [],
        method: { source: "homebrew", package: "ripgrep" },
      },
    ],
  },
];

const homebrew = (id: string, name: string, description: string): Tool => ({
  id,
  name,
  description: text(description, description),
  homepage: `https://example.com/${id}`,
  category: "modern-unix",
  bins: [id],
  recipes: [
    {
      platforms: ["macos"],
      reason: text("The official documentation lists Homebrew for macOS.", "官方文档把 Homebrew 列为 macOS 上的安装方式。"),
      docs: `https://example.com/${id}/install`,
      requires: [],
      method: { source: "homebrew", package: id },
    },
  ],
});
catalog.push(homebrew("fd", "fd", "A fast alternative to find."));
catalog.push({
  ...homebrew("bacon", "bacon", "A background code checker for Rust."),
  recipes: [{ ...homebrew("bacon", "bacon", "").recipes[0], requires: ["rustup"], method: { source: "cargo", package: "bacon" } }],
});
catalog.push({
  ...homebrew("pnpm", "pnpm", "A fast package manager."),
  recipes: [{ ...homebrew("pnpm", "pnpm", "").recipes[0], method: { source: "script" } }],
});

/** Vite+, and Node.js as RFC 0003 has it: through Vite+, the only method once Vite+ is installed, or through Homebrew. */
const vitePlus: Tool = {
  id: "vite-plus",
  name: "Vite+",
  description: text("The unified toolchain for the web.", "面向 Web 的统一工具链。"),
  homepage: "https://viteplus.dev/",
  category: "build",
  bins: ["vp"],
  recipes: [
    {
      platforms: ["macos", "linux"],
      reason: text("The official documentation lists this script.", "官方文档列出了这个脚本。"),
      docs: "https://viteplus.dev/guide/",
      requires: [],
      method: { source: "script" },
    },
  ],
};
const nodeTwoWays: Tool = {
  ...catalog.find((tool) => tool.id === "node")!,
  recipes: [
    {
      platforms: ["macos", "linux", "windows"],
      reason: text(
        "Vite+ installs Node.js without administrator rights, keeps it on the newest LTS, and switches versions per project.",
        "Vite+ 不需要管理员权限就能安装 Node.js，让它保持在最新 LTS，并按项目切换版本。",
      ),
      docs: "https://viteplus.dev/guide/env",
      requires: ["vite-plus"],
      takes_over: true,
      method: { source: "vite-plus", component: "node" },
    },
    {
      platforms: ["macos", "linux"],
      reason: text(
        "Node.js's download page lists Homebrew among the package managers. Homebrew's `node` follows the newest release.",
        "Node.js 的下载页把 Homebrew 列为包管理器之一。Homebrew 的 `node` 跟着最新版本走。",
      ),
      docs: "https://nodejs.org/en/download",
      requires: ["homebrew"],
      method: { source: "homebrew", package: "node" },
    },
  ],
};
const withVitePlus = [...catalog.filter((tool) => tool.id !== "node"), nodeTwoWays, vitePlus];

const instance = { manager: null, package: null, active: true, on_path: true };

/** When the stand-in says a task changed, in seconds since 1970. */
const NOW = 1796911380;
const DAY = 86400;

/** A package the catalog does not list, as the scan finds it: with a command of its own name, else a library in its keg. */
function outside(source: Source, name: string, version: string, more: Partial<OtherPackage>): OtherPackage {
  const command = more.bins?.length !== 0;
  const path = command ? (source === "cargo" ? `/Users/dev/.cargo/bin/${name}` : `/opt/homebrew/bin/${name}`) : null;
  return {
    id: `${source}:${name}`,
    name,
    bins: [name],
    instances: [
      {
        source,
        manager: null,
        package: name,
        version,
        bin: name,
        path,
        real_path: path ?? `/opt/homebrew/Cellar/${name}/${version}`,
        on_path: command,
        active: command,
        standing: "other-source",
      },
    ],
    ...more,
  };
}

const report: Report = {
  platform: "macos",
  home: "/Users/dev",
  elapsed_ms: 712,
  tools: [
    {
      id: "node",
      name: "Node.js",
      category: "runtimes",
      recipe_source: null,
      instances: [
        {
          ...instance,
          source: "manager",
          manager: "vp",
          version: "26.15.0",
          bin: "node",
          path: "/Users/dev/.local/share/vite-plus/bin/node",
          real_path: "/opt/homebrew/bin/vp",
          standing: "read-only",
        },
        {
          ...instance,
          source: "homebrew",
          package: "node@24",
          version: "24.13.0",
          bin: "node",
          path: null,
          real_path: null,
          active: false,
          on_path: false,
          standing: "other-source",
        },
      ],
    },
    {
      id: "pnpm",
      name: "pnpm",
      category: "package-managers",
      recipe_source: "script",
      instances: [
        {
          ...instance,
          source: "script",
          version: "10.27.0",
          bin: "pnpm",
          path: "/Users/dev/Library/pnpm/pnpm",
          real_path: "/Users/dev/Library/pnpm/pnpm",
          standing: "recommended",
        },
      ],
    },
    {
      id: "ripgrep",
      name: "ripgrep",
      category: "modern-unix",
      recipe_source: "homebrew",
      instances: [
        {
          ...instance,
          source: "homebrew",
          package: "ripgrep",
          version: "15.1.0",
          bin: "rg",
          path: "/opt/homebrew/bin/rg",
          real_path: "/opt/homebrew/Cellar/ripgrep/15.1.0/bin/rg",
          standing: "recommended",
        },
      ],
    },
    {
      id: "uv",
      name: "uv",
      category: "package-managers",
      recipe_source: "script",
      instances: [
        {
          ...instance,
          source: "homebrew",
          package: "uv",
          version: "0.9.8",
          bin: "uv",
          path: "/opt/homebrew/bin/uv",
          real_path: "/opt/homebrew/Cellar/uv/0.9.8/bin/uv",
          standing: "other-source",
        },
      ],
    },
  ],
  // Like the core: what the user asked for first, by source and name, then the dependencies.
  others: [
    outside("homebrew", "wget", "1.25.0", { installed_at: NOW - 40 * DAY, page: "https://formulae.brew.sh/formula/wget" }),
    outside("cargo", "cargo-deny", "0.19.0", { installed_at: NOW - DAY }),
    outside("homebrew", "libidn2", "2.3.8", { bins: [], dependency: true, needed_by: ["wget"], installed_at: NOW - 40 * DAY }),
    outside("homebrew", "left-over", "1.0", { bins: [], dependency: true, installed_at: NOW - 90 * DAY }),
  ],
  strays: [
    { name: "deploy", path: "/Users/dev/.local/bin/deploy", real_path: "/Users/dev/work/deploy.sh", on_path: true, changed_at: NOW - 2 * DAY, commands: null },
    { name: "bin", path: "/Users/dev/miniconda3/bin", real_path: null, on_path: false, changed_at: NOW - 300 * DAY, commands: 412 },
  ],
  // Like the core: Node.js is there twice, and PATH resolves to the newer one.
  findings: [{ kind: "duplicate", tool: "node", active: 0, newer: [] }],
};

/** The report after the update check: ripgrep, uv and pnpm have a newer version, and outside the catalog wget and what it needs. */
function checked(from: Report): Report {
  const latest: Record<string, string> = { ripgrep: "16.0.0", uv: "0.13.13", pnpm: "12.28.0", "node@24": "24.13.0", wget: "1.26.0", libidn2: "2.4.0" };
  const ask = (id: string, instances: Instance[]) =>
    instances.map((found) => {
      const newest = found.source === "manager" ? undefined : latest[found.package ?? id];
      return { ...found, latest: newest ?? null, outdated: newest !== undefined && newest !== found.version };
    });
  return {
    ...from,
    checked: true,
    problems: [],
    tools: from.tools.map((tool) => ({ ...tool, instances: ask(tool.id, tool.instances) })),
    others: from.others.map((other) => ({ ...other, instances: ask(other.id, other.instances) })),
  };
}

/** The installations of what a request calls `id`: a tool, or a package the catalog does not list. */
function instancesOf(from: Report, id: string): Instance[] {
  return [...from.tools, ...from.others].find((found) => found.id === id)?.instances ?? [];
}

/** The core's planner, as far as these tests go. */
const BREW_MIRROR = "https://mirrors.tuna.tsinghua.edu.cn/homebrew-bottles";
/** Where the commands of official binaries go on Windows. */
const WINDOWS_BIN = "C:\\Users\\dev\\AppData\\Local\\toolup\\bin";
const mirrors: Mirror[] = [
  { source: "npm", by: "npmmirror", url: "https://registry.npmmirror.com" },
  { source: "homebrew", by: "TUNA", url: BREW_MIRROR },
  { source: "cargo", by: "RsProxy", url: "https://rsproxy.cn/index" },
  { source: "uv", by: "TUNA", url: "https://pypi.tuna.tsinghua.edu.cn" },
];
/** The settings of a user who answered the question about mirrors with a no. */
const noMirrors: Mirrors = { on: false, asked: true, npm: true, homebrew: true, cargo: true, uv: true };

/**
 * Like the core: Homebrew installs from the mirror the settings turn on, and a plan that downloads names the proxy.
 * `chosen`: the recipe an install goes by, and its place in the tool's recipes.
 */
function plan(reportJson: string, requestJson: string, settings?: Settings, chosen?: { at: number; recipe: Recipe }): string {
  const from: Report = JSON.parse(reportJson);
  const request: Request = JSON.parse(requestJson);
  const mirrored = settings?.mirrors.on && settings.mirrors.homebrew;
  const run = (program: string, ...args: string[]): Step => {
    if (!mirrored || program !== "brew" || args[0] === "uninstall") return { kind: "run", program, args };
    return { kind: "run", program, args, env: [["HOMEBREW_API_DOMAIN", `${BREW_MIRROR}/api`], ["HOMEBREW_BOTTLE_DOMAIN", BREW_MIRROR]] };
  };
  const line = (step: Step) => {
    if (step.kind === "verify") return "check the new installation";
    if (step.kind === "direct") return `https://github.com/${step.repo}/releases/download/${step.tag}/${step.asset}`;
    if (step.kind === "path") return `${step.line} >> ${step.file}`;
    if (step.kind === "account_path") return `${step.dir} first in Path of HKEY_CURRENT_USER\\Environment`;
    if (step.kind !== "run") return step.path;
    return [...(step.env ?? []).map(([name, value]) => `${name}=${value}`), step.program, ...step.args].join(" ");
  };
  const planned = (source: string, steps: Step[], also_deletes: string[] = [], replaces: object | null = null, path: PathLine | null = null) => {
    const name = [...catalog, ...from.others].find((tool) => tool.id === request.tool)?.name ?? request.tool;
    const proxy = settings?.proxy ? settings.proxy.replace(/\/\/[^@/]*@/, "//") : null;
    const plan = { tool: request.tool, name, action: request.action, source, recipe: chosen?.at ?? null, steps, also_deletes, replaces, path, proxy };
    return JSON.stringify({ plan, lines: steps.map(line) });
  };
  const refused = (refusal: object) => JSON.stringify({ refusal });
  const uvScript = run("sh", "-c", "'curl -LsSf https://astral.sh/uv/install.sh | sh'");

  if (request.action === "install") {
    if (request.tool === "fd") return planned("homebrew", [run("brew", "install", "fd")]);
    if (request.tool === "bacon") return refused({ reason: "requires", tools: ["rustup"] });
    // Packages the user's list names.
    if (request.tool === "npm:serve") return planned("npm", [run("npm", "install", "-g", "serve")]);
    if (request.tool === "cargo:cargo-nextest") return refused({ reason: "requires", tools: ["rustup"] });
    // Node.js of RFC 0003, by the method the request names. The machine of these tests has Homebrew.
    const method = chosen?.recipe.method;
    if (method?.source === "vite-plus" || method?.source === "homebrew") {
      const installed = (id: string, source?: string) =>
        from.tools.some((tool) => tool.id === id && tool.instances.some((found) => source === undefined || found.source === source));
      if (installed(request.tool, method.source)) return refused({ reason: "already-installed" });
      if (method.source === "homebrew") return planned("homebrew", [run("brew", "install", method.package!)]);
      // Like the core: `vp env` through PATH, or Vite+ first when it is missing and `vp env` by its full path.
      const vp = installed("vite-plus") ? "vp" : "/Users/dev/.local/share/vite-plus/bin/vp";
      const before = installed("vite-plus") ? [] : [run("sh", "-c", "'curl -fsSL https://vite.plus | bash'")];
      const component = method.component!;
      return planned("vite-plus", [...before, run(vp, "env", "on", component), run(vp, "env", "install", component === "node" ? "lts" : "pnpm")]);
    }
    if (request.tool === "node" || request.tool === "homebrew") return refused({ reason: "no-recipe" });
    if (request.tool === "uv") return planned("script", [uvScript]);
    if (request.tool === "bat") return refused({ reason: "in-the-way", path: "/Users/dev/.local/bin/bat" });
    if (request.tool === "jq") {
      // An official binary, on a machine whose PATH does not have the bin directory. Like the
      // core: the line is added unless the request says no.
      // On Windows the directory goes into the PATH of the user's account.
      const offer =
        from.platform === "windows"
          ? { dir: WINDOWS_BIN, file: null, line: null, add: request.path ?? true }
          : { dir: "/Users/dev/.local/bin", file: "/Users/dev/.zshrc", line: 'export PATH="$HOME/.local/bin:$PATH"', add: request.path ?? true };
      const links = [{ at: "/Users/dev/.local/bin/jq", file: "jq" }];
      const download: Step = { kind: "direct", repo: "jqlang/jq", tag: "jq-{version}", asset: "jq-macos-arm64", checksum: "sha256sum.txt", dir: "/Users/dev/.local/share/toolup/tools/jq", links };
      const addsPath: Step = offer.file && offer.line ? { kind: "path", file: offer.file, line: offer.line } : { kind: "account_path", dir: offer.dir };
      const steps: Step[] = offer.add ? [download, addsPath] : [download];
      return planned("direct", steps, [], null, offer);
    }
    return refused({ reason: "already-installed" });
  }
  const other = from.others.find((other) => other.id === request.tool);
  const found = instancesOf(from, request.tool)[request.instance ?? -1];
  if (!found) return refused({ reason: "no-instance" });
  // Like the core: a package the catalog does not list has no install method, and one that another needs stays.
  if (other && request.action === "migrate") return refused({ reason: "no-recipe" });
  if (other?.needed_by?.length && request.action === "uninstall") return refused({ reason: "needed-by", packages: other.needed_by });
  if (found.source === "cargo") return planned("cargo", [run("cargo", request.action === "update" ? "install" : "uninstall", found.package!)]);
  // Vite+ downloads a version again on the next run: Toolup uninstalls none.
  if (found.source === "vite-plus" && request.action === "uninstall") return refused({ reason: "kept-by-vite-plus" });
  if (request.action === "migrate") {
    // uv from Homebrew: the script installs, a check, Homebrew uninstalls, a last check.
    if (request.tool !== "uv") return refused({ reason: "already-installed" });
    const check = (last: boolean): Step => ({ kind: "verify", last });
    if (found.source === "unknown") {
      return planned("script", [uvScript, check(true)], [], { source: "unknown", path: found.path, removed: false });
    }
    const steps = [uvScript, check(false), run("brew", "uninstall", found.package!), check(true)];
    return planned("script", steps, [], { source: found.source, path: found.path, removed: true });
  }
  if (found.source === "homebrew") {
    return planned("homebrew", [run("brew", request.action === "update" ? "upgrade" : "uninstall", found.package!)]);
  }
  if (found.source === "script") {
    if (request.action === "update") return planned("script", [run(found.path!, "self-update")]);
    const steps = [run(found.path!, "self-uninstall"), { kind: "remove" as const, path: "/Users/dev/Library/pnpm" }];
    return planned("script", steps, ["/Users/dev/.cache/pnpm"]);
  }
  return refused({ reason: "read-only" });
}

type Stub = string | ((...args: any[]) => unknown);

/** A moment as the app writes it, in the time zone the tests run in. */
function when(seconds: number): string {
  const date = new Date(seconds * 1000);
  const two = (value: number) => `${value}`.padStart(2, "0");
  return `${date.getFullYear()}-${two(date.getMonth() + 1)}-${two(date.getDate())} ${two(date.getHours())}:${two(date.getMinutes())}`;
}

/** A `brew upgrade` of an earlier run, as the history has it. */
function past(number: number, tool: string, status: Status, ended: number): Past {
  const plan: Plan = { tool, name: tool, action: "update", source: "homebrew", steps: [{ kind: "run", program: "brew", args: ["upgrade", tool] }] };
  const message = status === "failed" ? `\`brew upgrade ${tool}\` ended with exit status: 1` : null;
  const output = [`$ brew upgrade ${tool}`, `==> Upgrading ${tool} into /Users/dev/Library/Caches`];
  return {
    file: `/Users/dev/.local/share/toolup/history/${number}.json`,
    earlier: 0,
    record: { plan, steps: [`brew upgrade ${tool}`], status, message, output, added: ended - 4, ended },
  };
}

const NPM = "https://registry.npmjs.org";
/** The catalog built into the app of a test, and one published later: the minutes 2026-12-01 00:00 and 2026-12-09 09:00 in UTC. */
const BUILT = 202612010000;
const NEWER = 202612090900;
/** The moment a catalog's version names, in seconds since 1970. */
function minute(version: number): number {
  const part = (from: number, digits: number) => Math.floor(version / 10 ** from) % 10 ** digits;
  return Date.UTC(part(8, 4), part(6, 2) - 1, part(4, 2), part(2, 2), part(0, 2)) / 1000;
}

/** A catalog at the registry the app asks. `tools`: what it has, when that differs from the catalog in use. */
type Newer = { version: number; tools?: Tool[]; unread?: string[] };

const LIST = "https://github.com/dev/dotfiles/blob/main/tools.toml";
const nothing: Compared = { rows: [], faults: [], extra: [], needed: [] };
const noList: ListStatus = { source: "", shown: "", link: false, auto: true, name: null, in_force: false, entries: 0, checked: null, fetched: null, problem: null };

/** The app over stand-ins for the core, and what the app asked the core to do. */
/** The id of the view named `name` (its accessible name): what the selector `view:<id>` takes. */
function viewNamed(app: App, name: string): number {
  for (let id = 1; id < 2000; id += 1) {
    if (app.count(`view:${id}`) > 0 && app.accessibility(`view:${id}`)?.name === name) return id;
  }
  throw new Error(`no view is named ${name}`);
}

function launch(
  options: {
    /** A build that takes a newer catalog. `auto`: the setting at the start. Without it, the build has no registry to ask. */
    delivery?: { newer?: Newer; auto?: boolean };
    /** The app's clock moves only as the test moves it (`app.clock`). */
    clock?: boolean;
    locale?: string;
    scan?: Stub;
    check?: Stub;
    /** Gives the app each plan the core made, at once or later. Without it, at once. */
    planned?: (answer: string) => string | Promise<string>;
    slow?: boolean;
    lines?: number;
    history?: Past[];
    catalog?: Tool[];
    mirrors?: Partial<Mirrors>;
    shell?: Partial<PathState>;
    inheritedProxy?: string;
    /** The user's list, and how it stands to a scan. Without it, the user has none. */
    list?: { status?: Partial<ListStatus>; compared: Compared | null };
    /** The language and the appearance the settings file has at the start. */
    display?: { language: Language; appearance: Appearance };
    /** Stand-ins for NSH's updater (`packaged`): a packaged app. Without them, a development run. */
    updater?: Record<string, {} | null | ((...args: any[]) => unknown)>;
    /** How the app was installed: "homebrew", "scoop", "script", or a copy from a release (the default). */
    installedBy?: Source;
    /** What the app kept from an earlier launch: by default, the tools in one table, not grouped. */
    storage?: Record<string, string>;
    /** The app as it is in a terminal on Linux. Without it, in a window. */
    terminal?: boolean;
    /** The window as it is on a Mac: with a mouse, whose wheel a table hears. */
    mac?: boolean;
    /** What the system says when the app opens a tool: an error, or nothing. */
    refusesToOpen?: string;
  } = {},
) {
  // The settings, and what the app asked to keep.
  const settings: Settings = {
    path_declined: false,
    path_account: false,
    proxy: "",
    mirrors: { ...noMirrors, ...options.mirrors },
    catalog: { auto: options.delivery?.auto ?? true, url: "" },
    list: { source: options.list ? (options.list.status?.source ?? LIST) : "", auto: true },
    language: options.display?.language ?? "system",
    appearance: options.display?.appearance ?? "system",
  };
  const displayed: string[] = [];
  // The list as the core has it, what the app asked of its link, and what it wrote.
  const list = { ...options.list };
  const listLooks: string[] = [];
  const written: { path: string; text: string }[] = [];
  // The catalog the app works with, what its registry has, and why the registry gives nothing.
  let tools = options.catalog ?? catalog;
  const address: { newer: Newer | null; error: string | null } = { newer: options.delivery?.newer ?? null, error: null };
  const delivered: CatalogStatus = {
    info: { version: BUILT, builtin: BUILT, at: minute(BUILT), source: null, unread: [] },
    address: options.delivery ? NPM : null,
    mirror: null,
    checked: { at: null, error: null, fetched: null },
  };
  const looks: string[] = [];
  const autoSet: boolean[] = [];
  const shell: PathState = {
    dir: "/Users/dev/.local/bin",
    on_path: true,
    file: "/Users/dev/.zshrc",
    line: 'export PATH="$HOME/.local/bin:$PATH"',
    account: false,
    added: false,
    ours: false,
    ...options.shell,
  };
  const kept: { proxy: string; mirrors: Mirrors }[] = [];
  const pathSet: boolean[] = [];
  const preferences = (): string => {
    const answer: Preferences = {
      settings,
      file: "/Users/dev/.local/share/toolup/settings.json",
      mirrors,
      inherited_proxy: options.inheritedProxy ?? null,
      path: shell,
      // Like the core: with the npm mirror on, the app downloads from it first.
      catalog: { ...delivered, mirror: delivered.address !== null && settings.mirrors.on && settings.mirrors.npm ? "https://registry.npmmirror.com" : null },
      installed_by: options.installedBy ?? null,
    };
    return JSON.stringify(answer);
  };
  // Like the core: an install goes by the method the request names, else by the recommended one,
  // and a tool with several methods here says which ones it offers. A method that takes over is the
  // only one once the tools it requires are installed, and a request for another one is refused. A
  // method the catalog took back installs nothing, and updates nothing it installed.
  const planNow = (reportJson: string, requestJson: string) => {
    const from: Report = JSON.parse(reportJson);
    const request: Request = JSON.parse(requestJson);
    const entry = tools.find((tool) => tool.id === request.tool);
    const here = (entry?.recipes ?? []).flatMap((recipe, at) => (recipe.platforms.includes(from.platform) ? [at] : []));
    const lead = entry?.recipes[here[0]];
    const installed = (id: string) => from.tools.some((tool) => tool.id === id);
    const offered = lead?.takes_over && lead.requires.every(installed) ? here.slice(0, 1) : here;
    const install = request.action === "install";
    const at = install ? (request.recipe ?? offered[0]) : here[0];
    const recipe = at === undefined ? undefined : entry?.recipes[at];
    const methods = install && here.length > 1 ? { methods: offered } : {};
    if (install && request.recipe != null && !offered.includes(request.recipe)) return JSON.stringify({ refusal: { reason: "not-offered" }, ...methods });
    const found = from.tools.find((tool) => tool.id === request.tool)?.instances[request.instance ?? -1];
    const byMethod = install || request.action === "migrate" || (request.action === "update" && found?.standing === "recommended");
    if (recipe?.withdrawn && byMethod) return JSON.stringify({ refusal: { reason: "withdrawn", why: recipe.withdrawn }, ...methods });
    const answer = plan(reportJson, requestJson, settings, install && recipe && at !== undefined ? { at, recipe } : undefined);
    return JSON.stringify({ ...JSON.parse(answer), ...methods });
  };
  const log: TaskEvent[] = [];
  const started: Request[] = [];
  const cancelled: number[] = [];
  const openings: { tool: string; instance: number }[] = [];
  const ruled: { tool: string; instance: number; rule: string }[] = [];
  // By the tool's id and the installation's place in the report.
  const rules = new Map<string, Rule>();
  let scans = 0;
  // Like the core: an installation has its rule while the rule is in force.
  const withRules = (from: Report): Report => {
    const ruled = <T extends { id: string; instances: Instance[] }>(tool: T): T => ({
      ...tool,
      instances: tool.instances.map((found, index) => {
        const rule = rules.get(`${tool.id}:${index}`);
        const inForce = rule?.kind === "pin" ? found.version === rule.version : found.outdated && found.latest === rule?.version;
        return { ...found, rule: rule && inForce ? rule : null };
      }),
    });
    return { ...from, tools: from.tools.map(ruled), others: from.others.map(ruled) };
  };
  const core = {
    "Toolup.catalog": () => JSON.stringify(tools),
    // Like the core: a build without a registry asks nobody, the app's own looks follow the
    // setting, and a look takes a catalog that is newer than the one in use.
    "Toolup.refresh": (ask: string) => {
      looks.push(ask);
      let updated = false;
      if (delivered.address !== null && (ask === "manual" || settings.catalog.auto)) {
        const newer = address.error === null && address.newer && address.newer.version > delivered.info.version ? address.newer : null;
        delivered.checked = { at: NOW, error: address.error, fetched: newer ? NOW : delivered.checked.fetched };
        if (newer) {
          delivered.info = { version: newer.version, builtin: BUILT, at: minute(newer.version), source: NPM, unread: newer.unread ?? [] };
          tools = newer.tools ?? tools;
          updated = true;
        }
      }
      return JSON.stringify({ updated, preferences: JSON.parse(preferences()) });
    },
    "Toolup.scan":
      options.scan ??
      (() => {
        scans += 1;
        return JSON.stringify(withRules(report));
      }),
    "Toolup.check": options.check ?? ((json: string) => JSON.stringify(withRules(checked(JSON.parse(json))))),
    "Toolup.plan": (reportJson: string, requestJson: string) => (options.planned ?? ((answer: string) => answer))(planNow(reportJson, requestJson)),
    "Toolup.history": JSON.stringify(options.history ?? []),
    // The request of a plan: the stand-in's plans work on the first installation from their source.
    "Toolup.again": (reportJson: string, planJson: string) => {
      const from: Report = JSON.parse(reportJson);
      const old: Plan = JSON.parse(planJson);
      const instances = instancesOf(from, old.tool);
      const index = instances.findIndex((found) => found.source === (old.replaces?.source ?? old.source));
      if (old.action !== "install" && index < 0) return JSON.stringify({ refusal: { reason: "no-instance" } });
      // An install asks again by the method it went by.
      const install: Request = { action: "install", tool: old.tool, ...(old.recipe == null ? {} : { recipe: old.recipe }) };
      const request: Request = old.action === "install" ? install : { action: old.action, tool: old.tool, instance: index };
      return JSON.stringify({ request, ...JSON.parse(planNow(reportJson, JSON.stringify(request))) });
    },
    "Toolup.rule": (reportJson: string, requestJson: string) => {
      const from: Report = JSON.parse(reportJson);
      const request: { tool: string; instance: number; rule: "pin" | "skip" | "clear" } = JSON.parse(requestJson);
      ruled.push(request);
      const found = instancesOf(from, request.tool)[request.instance];
      const key = `${request.tool}:${request.instance}`;
      if (request.rule === "clear") rules.delete(key);
      else rules.set(key, { kind: request.rule, version: (request.rule === "pin" ? found.version : found.latest)! });
      return JSON.stringify({ report: withRules(from) });
    },
    "Toolup.start": (reportJson: string, requestJson: string) => {
      const answer = JSON.parse(planNow(reportJson, requestJson));
      const id = started.push(JSON.parse(requestJson));
      log.push({ event: "task", id, plan: answer.plan, lines: answer.lines });
      log.push({ event: "status", id, status: "queued", message: null, at: NOW });
      log.push({ event: "status", id, status: "running", message: null, at: NOW });
      log.push({ event: "line", id, text: `$ ${answer.lines[0]}` });
      log.push({ event: "line", id, text: "==> Pouring from /Users/dev/Library/Caches" });
      for (let line = 1; line <= (options.lines ?? 0); line += 1) log.push({ event: "line", id, text: `line ${line}` });
      // A slow task stays running until the test cancels it. A task with many lines ends a
      // moment after its last line, as a real one does.
      const file = `/Users/dev/.local/share/toolup/history/task-${id}.json`;
      const end = () => log.push({ event: "status", id, status: "succeeded", message: null, at: NOW, file });
      if (options.lines) setTimeout(end, 60);
      else if (!options.slow) end();
      return JSON.stringify({ id });
    },
    // Like the core, this waits a moment when nothing happened.
    "Toolup.events": (cursor: number) =>
      new Promise((resolve) => {
        const answer = () => resolve(JSON.stringify({ cursor: log.length, events: log.slice(cursor) }));
        if (log.length > cursor) answer();
        else setTimeout(answer, 20);
      }),
    "Toolup.open": async (_report: string, request: string) => {
      openings.push(JSON.parse(request));
      if (options.refusesToOpen) throw new Error(options.refusesToOpen);
    },
    "Toolup.cancel": (id: number) => {
      cancelled.push(id);
      log.push({ event: "status", id, status: "cancelled", message: null, at: NOW });
    },
    "Toolup.settings": preferences,
    "Toolup.installedBy": () => JSON.stringify(options.installedBy ?? null),
    // Like the core: an address without a scheme is an HTTP proxy, and a scheme that is no proxy's is refused.
    "Toolup.configure": (wanted: string) => {
      const asked: { proxy: string; mirrors: Mirrors; catalog?: { auto: boolean } } = JSON.parse(wanted);
      const typed = asked.proxy.trim();
      const scheme = /^([a-z0-9]+):\/\//.exec(typed)?.[1];
      if (scheme && !["http", "https", "socks5", "socks5h"].includes(scheme)) {
        return JSON.stringify({ error: `\`${scheme}://\` is not a proxy Toolup can use: it takes http://, https://, socks5:// and socks5h://` });
      }
      settings.proxy = typed === "" || scheme ? typed : `http://${typed}`;
      settings.mirrors = asked.mirrors;
      if (asked.catalog) {
        settings.catalog.auto = asked.catalog.auto;
        autoSet.push(asked.catalog.auto);
      } else {
        kept.push({ proxy: settings.proxy, mirrors: asked.mirrors });
      }
      return preferences();
    },
    "Toolup.display": (language: Language, appearance: Appearance) => {
      displayed.push(`${language} ${appearance}`);
      settings.language = language;
      settings.appearance = appearance;
      return preferences();
    },
    "Toolup.refreshList": (ask: string) => {
      if (settings.list.source.startsWith("https://") && (ask === "manual" || settings.list.auto)) listLooks.push(ask);
    },
    // Like the core: no list without an address, and no comparison without a scan.
    "Toolup.listing": (reportJson: string) => {
      const { source, auto } = settings.list;
      if (source === "") return JSON.stringify({ status: { ...noList, auto }, compared: null });
      const status: ListStatus = { ...noList, shown: source, link: source.startsWith("https://"), in_force: true, entries: 4, checked: NOW, fetched: NOW, ...list.status, source, auto };
      return JSON.stringify({ status, compared: reportJson === "" || !status.in_force ? null : (list.compared ?? nothing) });
    },
    "Toolup.setList": (source: string, auto: boolean) => {
      const typed = source.trim();
      if (typed.startsWith("http://")) return JSON.stringify({ refused: { kind: "not-https" } });
      if (typed !== "" && !typed.startsWith("https://") && !/^[~/]/.test(typed)) return JSON.stringify({ refused: { kind: "not-a-path" } });
      settings.list = { source: typed, auto };
      return preferences();
    },
    "Toolup.exportList": (reportJson: string) => `format = 1\ntools = [${(JSON.parse(reportJson) as Report).tools.map((tool) => `"${tool.id}"`).join(", ")}]\n`,
    "Toolup.saveList": (path: string, text: string) => {
      if (written.some((file) => file.path === path)) return JSON.stringify({ refused: { kind: "exists" } });
      written.push({ path, text });
      return JSON.stringify({ file: path.replace("~", "/Users/dev") });
    },
    "Toolup.path": (add: boolean) => {
      pathSet.push(add);
      shell.added = add;
      shell.ours = add;
      settings.path_declined = !add;
      return preferences();
    },
  };
  const app = open("./App.tsx", { locale: options.locale ?? "en-US", width: 1280, height: 720, modules: { "toolup-native": core, ...(options.updater ? { "nsh/updater": options.updater } : {}), ...(options.terminal ? { nsh: { platform: { os: "linux", idiom: "terminal" } } } : {}) }, ...(options.terminal ? { platform: "linux" } : options.mac ? { platform: "macos" } : {}), ...(options.clock ? { clock: {} } : {}), storage: options.storage ?? { "group-by": "none" } });
  return { app, started, cancelled, openings, ruled, kept, pathSet, scans: () => scans, looks, autoSet, address, displayed, list, listLooks, written, settings };
}

type App = Awaited<ReturnType<typeof launch>["app"]>;

/** The rows of a table, each as its cells joined by a space. The header comes last, and is left out. */
function rows(app: App, table: string): string[] {
  // A row's name joins its texts with spaces, and in a window the changed part of a version is a
  // text of its own (`10.27.0 → `, `12`, `.28.0`): join a version's parts again.
  const version = (name: string) => name.replace(/(\d)\. (\d)/g, "$1.$2").replace(/(\d) \.(\d)/g, "$1.$2");
  return app.accessibility(`id:${table}`)!.children!.map((row) => version(row.name ?? "")).slice(0, -1);
}

/** The open task under its row in the Tasks list, as it reads to a screen reader: `Update uv: Succeeded`. */
function opened(app: App): string | undefined {
  return app.shows("id:task-detail") ? (app.accessibility("id:task-detail")?.label ?? undefined) : undefined;
}

/** The rows of the Tasks list, as each reads to a screen reader: its texts in a line. */
function taskRows(app: App): string[] {
  const found: string[] = [];
  while (app.shows(`id:task-${found.length}`)) found.push(app.accessibility(`id:task-${found.length}`)!.name ?? "");
  return found;
}

/** The line under `version` in the inspector: whose installation it is, and how it stands. */
/** How the installation at `index` stands, as its row of badges reads to a screen reader: `Homebrew, on PATH, pinned`. */
function standing(app: App, index: number): string {
  return app.accessibility(`id:standing-${index}`)?.label ?? "";
}

/**
 * Whether the ⋯ menu of the installation at `index` offers the item `id`; the menu closes again.
 * With `wait`, looks again until it does: the core plans the offers a moment after the page shows.
 */
async function offers(app: App, index: number, id: string, wait = false): Promise<boolean> {
  for (let tries = 0; ; tries++) {
    let has = false;
    if (app.shows(`id:more-${index}`)) {
      await app.press(`id:more-${index}`);
      has = app.shows(`id:${id}`);
      await app.keyboard.press("escape");
    }
    if (has || !wait || tries >= 50) return has;
    await app.wait(100);
  }
}

/** The texts of the ⋯ menu of the installation at `index`, with the rest of the screen; the menu closes again. */
async function menuTexts(app: App, index: number): Promise<string[]> {
  await app.press(`id:more-${index}`);
  const texts = app.texts();
  await app.keyboard.press("escape");
  return texts;
}

/** Chooses the item `id` of the ⋯ menu of the installation at `index`. */
async function choose(app: App, index: number, id: string): Promise<void> {
  await offers(app, index, id, true);
  await app.press(`id:more-${index}`);
  await app.press(`id:${id}`);
}

test("lists one row per tool, with the installation PATH resolves to", async () => {
  const app = await launch().app;
  await app.waitUntil(() => app.shows("Updates 3"));
  expect(app.texts().some((text) => text.includes("0.7 s"))).toBe(false);
  expect(app.accessibility("id:stat-tools")!.name).toBe("Tools 4");
  const table = rows(app, "tools");
  expect(table).toContain("Node.js 2 copies 26.15.0 vp, read-only");
  expect(table).toContain("pnpm 10.27.0 → 12.28.0 Official script");
  expect(table).toContain("ripgrep 15.1.0 → 16.0.0 Homebrew");
  expect(table).toContain("uv 0.9.8 → 0.13.13 Homebrew, other source");
});

test("a list opens with its first row selected, and keeps the row the user selects", async () => {
  const app = await launch().app;
  await app.waitUntil(() => app.shows("Updates 3"));
  // Installed: Node.js leads the table, and the inspector shows it.
  expect(app.shows("A JavaScript runtime.")).toBe(true);
  await app.press("text:ripgrep");
  expect(app.shows("A fast search tool.")).toBe(true);
  // ripgrep is among the updates too: it stays selected there.
  await app.press("Updates 3");
  expect(app.shows("A fast search tool.")).toBe(true);
  // Not installed: the first tool to install, bacon, which needs rustup first.
  await app.press("Not installed 2");
  expect(app.texts()).toContain("Install first: rustup");
});

test("narrows the table by view and by name", async () => {
  const app = await launch().app;
  await app.press("Other source 1");
  expect(app.shows("text:uv")).toBe(true);
  expect(app.shows("text:ripgrep")).toBe(false);

  await app.press("Installed 4");
  await app.press("id:search");
  await app.type("text:Search by name", "RIP");
  expect(app.shows("text:ripgrep")).toBe(true);
  expect(app.shows("text:Node.js")).toBe(false);
  await app.clear("text:RIP");
  await app.type("text:Search by name", "nothing-like-this");
  expect(app.texts()).toContain("No tools match.");
});

/** The page of what the catalog does not list, once the update check ran. */
async function openOutside(options: Parameters<typeof launch>[0] = {}) {
  const launched = launch(options);
  const app = await launched.app;
  await app.waitUntil(() => app.shows("Updates 3"));
  await app.press("Outside the catalog 2");
  return { ...launched, app };
}

test("lists what package managers installed outside the catalog, the newest first", async () => {
  const { app } = await openOutside();
  expect(["packages", "dependencies", "strays"].map((list) => app.accessibility(`id:outside-${list}`)!.name)).toEqual([
    "Packages 2",
    "Dependencies 2",
    "Unknown origin 2",
  ]);
  // The day in this year, the month in another.
  const day = (ago: number) => {
    const date = when(NOW - ago * DAY);
    return date.startsWith(`${new Date().getFullYear()}-`) ? date.slice(5, 10) : date.slice(0, 7);
  };
  expect(rows(app, "others")).toEqual([`cargo-deny 0.19.0 cargo ${day(1)}`, `wget 1.25.0 → 1.26.0 Homebrew ${day(40)}`]);
  // The first one is selected, as in the other lists: its command and when it came.
  expect(standing(app, 0)).toBe("cargo, on PATH");
  expect(app.texts()).toContain("~/.cargo/bin/cargo-deny");
  expect(app.texts()).toContain(when(NOW - DAY));
  // The catalog has no install method for it, and the page does not speak of one.
  expect(app.shows("Install method")).toBe(false);
  expect(app.shows("id:homepage")).toBe(false);
  await app.press("text:wget");
  expect(app.accessibility("id:homepage")!.name).toBe("Package page");

  // A search also finds a package by its command.
  await app.press("id:search");
  await app.type("text:Search by name", "WGE");
  expect(rows(app, "others")[0]).toContain("wget");
  expect(app.shows("text:cargo-deny")).toBe(false);
});

test("a package outside the catalog updates, stays at a version, and uninstalls through its source", async () => {
  const { app, started, ruled } = await openOutside();
  await app.press("text:wget");
  await app.waitUntil(() => app.shows("id:update-0"));
  await choose(app, 0, "pin-0");
  expect(ruled).toEqual([{ tool: "homebrew:wget", instance: 0, rule: "pin" }]);
  await app.waitUntil(() => rows(app, "others")[1].includes("1.25.0 pinned"));
  expect(app.shows("id:update-all")).toBe(false);
  await choose(app, 0, "unpin-0");
  await app.waitUntil(() => app.shows("id:update-0"));
  await app.press("id:update-0");
  expect(app.texts()).toContain("Update wget?");
  expect(app.texts()).toContain("$ brew upgrade wget");
  await app.press("id:confirm-cancel");

  await choose(app, 0, "uninstall-0");
  expect(app.texts()).toContain("$ brew uninstall wget");
  expect(app.texts()).toContain("Homebrew then also removes the dependencies that no installed package needs any more.");
  await app.press("id:confirm-run");
  expect(started).toEqual([{ action: "uninstall", tool: "homebrew:wget", instance: 0 }]);
  await app.waitUntil(() => taskRows(app).length === 1);
  expect(taskRows(app)[0]).toContain("wget");
});

test("Update all outside the catalog runs the updates of what the user asked for", async () => {
  const { app, started } = await openOutside();
  await app.press("id:update-all");
  // Not libidn2: a dependency moves with what needs it.
  expect(app.texts().filter((text) => text.startsWith("$ "))).toEqual(["$ brew upgrade wget"]);
  await app.press("id:confirm-run");
  expect(started).toEqual([{ action: "update", tool: "homebrew:wget", instance: 0 }]);
  // The Updates page keeps to the catalog's tools.
  await app.press("id:view-outside");
  await app.press("id:outside-dependencies");
  expect(app.shows("id:update-all")).toBe(false);
});

test("a dependency says what needs it, and only one that nothing needs can go", async () => {
  const { app } = await openOutside();
  await app.press("id:outside-dependencies");
  expect(rows(app, "others").map((row) => row.replace(/ \S+$/, ""))).toEqual(["libidn2 2.3.8 → 2.4.0 wget", "left-over 1.0 nothing"]);
  // A library: no command, so nothing about PATH, and its directory stands for it.
  await app.waitUntil(() => app.shows("id:update-0"));
  expect(standing(app, 0)).toBe("Homebrew");
  expect(app.texts()).toContain("/opt/homebrew/Cellar/libidn2/2.3.8");
  expect(app.texts()).toContain("Toolup does not uninstall a package that others need.");
  expect(await offers(app, 0, "uninstall-0")).toBe(false);
  await app.press("text:left-over");
  expect(await offers(app, 0, "uninstall-0", true)).toBe(true);
  expect(app.shows("Toolup does not uninstall a package that others need.")).toBe(false);
});

test("a command of unknown origin is shown with its place, and Toolup offers nothing for it", async () => {
  const { app, started } = await openOutside();
  await app.press("id:outside-strays");
  expect(rows(app, "others").map((row) => row.replace(/ \S+$/, ""))).toEqual(["deploy ~/.local/bin", "412 commands ~/miniconda3/bin"]);
  let texts = app.texts();
  expect(texts).toContain("~/.local/bin/deploy");
  expect(texts).toContain("~/work/deploy.sh");
  expect(texts).toContain("No package manager that Toolup reads put this command here. Toolup does not run, update or delete it.");
  expect(app.shows("id:more-0") || app.shows("id:update-0") || app.shows("id:install")).toBe(false);
  await app.press("text:412 commands");
  texts = app.texts();
  expect(texts).toContain("~/miniconda3/bin");
  expect(texts).toContain("not on PATH");
  expect(started).toEqual([]);
});

test("says what the update check could not find out about a package outside the catalog", async () => {
  const problem = "Refusing to load formula friend/tap/wget from untrusted tap friend/tap.";
  const { app } = await openOutside({
    check: (json: string) => {
      const answer = checked(JSON.parse(json));
      return JSON.stringify({ ...answer, others: answer.others.map((other) => (other.name === "wget" ? { ...other, problem } : other)) });
    },
  });
  await app.press("text:wget");
  expect(app.texts()).toContain(`Could not check: ${problem}`);
  await app.press("Updates 3");
  expect(app.texts().some((text) => text.includes("friend/tap"))).toBe(false);
});

test("shows every installation of the selected tool and the catalog's install method", async () => {
  const app = await launch().app;
  await app.press("text:Node.js");
  let texts = app.texts();
  expect(texts).toContain("A JavaScript runtime.");
  expect(standing(app, 0)).toBe("vp, on PATH, read-only");
  expect(texts).toContain("~/.local/share/vite-plus/bin/node");
  // No "other source" mark: the catalog has no install method for Node.js to differ from.
  expect(standing(app, 1)).toBe("Homebrew, not on PATH, up to date");
  expect(texts).toContain("node@24");
  expect(texts).toContain("Toolup has no install method for this tool on this platform yet.");

  await app.press("text:uv");
  texts = app.texts();
  expect(standing(app, 0)).toBe("Homebrew, on PATH, other source");
  expect(texts).toContain("/opt/homebrew/bin/uv");
  expect(texts[texts.indexOf("Method") + 1]).toBe("Official script");
  expect(texts).toContain("The official documentation lists this script first.");
});

test("shows Chinese to a user whose language is Chinese", async () => {
  const app = await launch({ locale: "zh-Hans-CN" }).app;
  await app.waitUntil(() => app.shows("可更新 3"));
  const texts = app.texts();
  expect(app.shows("已安装 4")).toBe(true);
  expect(app.accessibility("id:stat-installations")!.name).toBe("安装实例 5");
  expect(app.shows("非推荐渠道 1")).toBe(true);
  expect(texts).toContain("Homebrew，非推荐渠道");
  expect(rows(app, "tools")).toContain("Node.js 2 份 26.15.0 vp，只读");
  await app.press("text:uv");
  const zh = app.texts();
  expect(zh[zh.indexOf("装法") + 1]).toBe("官方脚本");
  expect(app.texts()).toContain("官方文档把这个脚本列在第一位。");
  await app.waitUntil(() => app.shows("id:update-0"));
  await app.press("id:update-0");
  expect(app.texts()).toContain("更新 uv？");
  expect(app.texts()).toContain("$ brew upgrade uv");
  await app.press("取消");
});

test("says so when the scan fails", async () => {
  const { app: opening } = launch({
    scan: () => {
      throw new Error("no PATH");
    },
  });
  const app = await opening;
  expect(app.texts().some((text) => text.startsWith("The scan failed:") && text.includes("no PATH"))).toBe(true);
});

test("says when a source did not say what it installed, until a scan has its answer", async () => {
  let scans = 0;
  const app = await launch({ scan: () => JSON.stringify((scans += 1) === 1 ? { ...report, unanswered: ["npm"] } : report) }).app;
  const said = "npm did not say what it installed, so its packages may be missing here. Rescan to ask again.";
  // A tool of npm's may be missing from each of these lists, or stand in the wrong one.
  for (const view of ["all", "updates", "other_source", "diagnostics", "available", "outside"]) {
    await app.press(`id:view-${view}`);
    expect([view, app.texts().includes(said)]).toEqual([view, true]);
  }
  for (const view of ["tasks", "settings"]) {
    await app.press(`id:view-${view}`);
    expect([view, app.texts().includes(said)]).toEqual([view, false]);
  }
  await app.press("id:view-all");
  await app.press("id:rescan");
  await app.waitUntil(() => scans === 2 && app.accessibility("id:rescan")!.disabled === false);
  expect(app.texts()).not.toContain(said);
});

test("the Updates view lists what each source has newer, and says what it could not check", async () => {
  const app = await launch().app;
  await app.press("Updates 3");
  expect(rows(app, "tools")).toEqual([
    "pnpm 10.27.0 → 12.28.0 Official script",
    "ripgrep 15.1.0 → 16.0.0 Homebrew",
    "uv 0.9.8 → 0.13.13 Homebrew, other source",
  ]);

  const failing = await launch({
    check: (json: string) => JSON.stringify({ ...JSON.parse(json), checked: true, problems: ["Homebrew: the `brew` command was not found"] }),
  }).app;
  await failing.press("Updates 0");
  expect(failing.texts()).toContain("Could not check: Homebrew: the `brew` command was not found");
  // The scan's own result stays: Installed's figures, not the line of every page.
  expect(failing.texts().some((text) => text.includes("scanned in"))).toBe(false);
  await failing.press("id:view-all");
  expect(failing.accessibility("id:stat-tools")!.name).toBe("Tools 4");
});

test("offers the actions the core plans, per installation", async () => {
  const app = await launch().app;
  await app.press("text:ripgrep");
  await app.waitUntil(() => app.shows("id:update-0"));
  expect(await offers(app, 0, "uninstall-0")).toBe(true);

  // A version manager's node: nothing to press. Homebrew's node@24 is current: uninstall only.
  await app.press("text:Node.js");
  expect(await offers(app, 1, "uninstall-1", true)).toBe(true);
  expect(await offers(app, 0, "uninstall-0")).toBe(false);
  expect(app.shows("id:update-0")).toBe(false);
  expect(app.shows("id:update-1")).toBe(false);

  // uv is installed from another source. It updates and uninstalls through that source, and a
  // switch to the catalog's own method is one press away. A switch takes the old installation
  // away, so there is no plain install beside it.
  await app.press("text:uv");
  await app.waitUntil(() => app.shows("Switch to the recommended method"));
  expect(app.shows("id:update-0")).toBe(true);
  expect(await offers(app, 0, "uninstall-0")).toBe(true);
  expect(app.shows("Install this way")).toBe(false);
});

test("asks with the exact commands before a task starts, then shows the task", async () => {
  const { app: opening, started, scans } = launch();
  const app = await opening;
  await app.press("text:ripgrep");
  await app.waitUntil(() => app.shows("id:update-0"));

  await app.press("id:update-0");
  let texts = app.texts();
  expect(texts).toContain("Update ripgrep?");
  expect(texts).toContain("Toolup will run these commands, one source after another:");
  expect(texts).toContain("$ brew upgrade ripgrep");
  await app.press("Cancel");
  expect(app.shows("Update ripgrep?")).toBe(false);
  expect(started).toEqual([]);

  await app.press("id:update-0");
  await app.press("Run");
  await app.waitUntil(() => opened(app) === "Update ripgrep: Succeeded");
  expect(started).toEqual([{ action: "update", tool: "ripgrep", instance: 0 }]);
  expect(taskRows(app)).toEqual([`ripgrep Update Homebrew Succeeded ${when(NOW)}`]);
  expect(app.texts()).toContain("All of the output: ~/.local/share/toolup/history/task-1.json");
  // The output, with the home directory written short.
  expect(app.accessibility("id:task-output")!.name).toBe("$ brew upgrade ripgrep\n==> Pouring from ~/Library/Caches");
  // The machine is scanned again once the task is over.
  await app.waitUntil(() => scans() === 2);
});

test("updates everything in one question, grouped by source", async () => {
  const { app: opening, started } = launch();
  const app = await opening;
  await app.press("Updates 3");
  await app.press("Update all");
  await app.waitUntil(() => app.shows("Run 3 updates?"));
  const texts = app.texts();
  expect(texts).toContain("$ ~/Library/pnpm/pnpm self-update");
  expect(texts).toContain("$ brew upgrade ripgrep");
  expect(texts).toContain("$ brew upgrade uv");
  await app.press("Run");
  await app.waitUntil(() => taskRows(app).length === 3);
  expect(started.map((request) => request.tool)).toEqual(["pnpm", "ripgrep", "uv"]);
});

test("uninstalling names the paths it deletes", async () => {
  const { app: opening, started } = launch();
  const app = await opening;
  await app.press("text:pnpm");
  await choose(app, 0, "uninstall-0");
  const texts = app.texts();
  expect(texts).toContain("Uninstall pnpm?");
  expect(texts).toContain("Toolup will run these commands and delete these paths:");
  expect(texts).toContain("$ ~/Library/pnpm/pnpm self-uninstall");
  expect(texts).toContain("delete ~/Library/pnpm");
  expect(texts).toContain("this command also deletes ~/.cache/pnpm");
  await app.press("Run");
  await app.waitUntil(() => opened(app) === "Uninstall pnpm: Succeeded");
  expect(started).toEqual([{ action: "uninstall", tool: "pnpm", instance: 0 }]);
});

test("lists the catalog's tools that are not installed, and installs one", async () => {
  const { app: opening, started } = launch();
  const app = await opening;
  await app.press("Not installed 2");
  expect(rows(app, "available")).toEqual([
    "bacon cargo A background code checker for Rust.",
    "fd Homebrew A fast alternative to find.",
  ]);

  await app.press("text:bacon");
  await app.waitUntil(() => app.shows("Install first: rustup"));
  expect(app.shows("id:install")).toBe(false);

  await app.press("text:fd");
  await app.waitUntil(() => app.shows("id:install"));
  await app.press("id:install");
  expect(app.texts()).toContain("Install fd?");
  expect(app.texts()).toContain("$ brew install fd");
  await app.press("Run");
  await app.waitUntil(() => opened(app) === "Install fd: Succeeded");
  expect(started).toEqual([{ action: "install", tool: "fd" }]);
});

test("a tool with two install methods lets the user pick one, the recommended one checked", async () => {
  // Node.js on a Mac without Vite+: through Vite+, which Toolup installs first, or through Homebrew.
  const tools = report.tools.filter((tool) => tool.id !== "node");
  const { app: opening, started } = launch({ catalog: withVitePlus, scan: () => JSON.stringify({ ...report, tools, findings: [] }) });
  const app = await opening;
  await app.press("Not installed 4");
  expect(rows(app, "available")).toContain("Node.js Vite+ A JavaScript runtime.");
  await app.press("text:Node.js");
  await app.waitUntil(() => app.shows("id:method-1"));
  let texts = app.texts();
  // The table's header says "Install method" too.
  const from = texts.lastIndexOf("Install method");
  expect(texts.slice(from, from + 3)).toEqual(["Install method", "Vite+ (recommended)", "Homebrew"]);
  expect(String(app.accessibility("id:method-0")!.checked)).toBe("true");
  expect(String(app.accessibility("id:method-1")!.checked)).toBe("false");
  // The note under the radios is the checked method's, and the radio names it.
  expect(texts).toContain("Vite+ installs Node.js without administrator rights, keeps it on the newest LTS, and switches versions per project.");
  expect(texts).not.toContain("Method");

  await app.press("id:install");
  texts = app.texts();
  expect(texts).toContain("Install Node.js?");
  const commands = texts.indexOf("$ sh -c 'curl -fsSL https://vite.plus | bash'");
  expect(texts.slice(commands, commands + 3)).toEqual([
    "$ sh -c 'curl -fsSL https://vite.plus | bash'",
    "$ ~/.local/share/vite-plus/bin/vp env on node",
    "$ ~/.local/share/vite-plus/bin/vp env install lts",
  ]);
  await app.press("Cancel");

  const checked = (radio: string) => String(app.accessibility(`id:${radio}`)?.checked) === "true";
  await app.press("id:method-1");
  await app.waitUntil(() => checked("method-1"));
  expect(checked("method-0")).toBe(false);
  expect(app.texts()).toContain("Node.js's download page lists Homebrew among the package managers. Homebrew's `node` follows the newest release.");
  // A new report starts from the recommended method again.
  await app.press("id:rescan");
  await app.waitUntil(() => app.accessibility("id:rescan")!.disabled === false && checked("method-0"));
  expect(checked("method-1")).toBe(false);

  await app.press("id:method-1");
  await app.waitUntil(() => checked("method-1"));
  await app.press("id:install");
  expect(app.texts()).toContain("$ brew install node");
  expect(app.texts()).not.toContain("$ ~/.local/share/vite-plus/bin/vp env on node");
  await app.press("Run");
  await app.waitUntil(() => opened(app) === "Install Node.js: Succeeded");
  expect(started).toEqual([{ action: "install", tool: "node", recipe: 1 }]);
});

test("an npm that came with Node.js says so, and Toolup leaves it to that Node.js", async () => {
  const npmTool: Tool = {
    id: "npm",
    name: "npm",
    description: text("The package manager that comes with Node.js", "Node.js 自带的包管理器"),
    homepage: "https://www.npmjs.com/",
    category: "package-managers",
    bins: ["npm", "npx"],
    recipes: [
      {
        platforms: ["macos", "linux", "windows"],
        reason: text("Vite+ installs the newest npm.", "Vite+ 装上最新的 npm。"),
        docs: "https://viteplus.dev/guide/env",
        requires: ["vite-plus", "node"],
        method: { source: "vite-plus", component: "npm" },
      },
    ],
  };
  // Homebrew's node links its npm into Homebrew's bin.
  const withNode = {
    ...instance,
    source: "manager" as const,
    manager: "Node.js",
    version: "11.21.3",
    bin: "npm",
    path: "/opt/homebrew/bin/npm",
    real_path: "/opt/homebrew/lib/node_modules/npm/bin/npm-cli.js",
    standing: "read-only" as const,
  };
  const tools = [...report.tools, { id: "npm", name: "npm", category: "package-managers", recipe_source: "vite-plus" as const, instances: [withNode] }];
  const scan = () => JSON.stringify({ ...report, tools, findings: [] });
  const app = await launch({ catalog: [...withVitePlus, npmTool], scan }).app;
  await app.press("text:npm");
  await app.waitUntil(() => app.shows("This npm came with Node.js. It updates and goes away with that Node.js."));
  expect(standing(app, 0)).toBe("Node.js, on PATH, read-only");
  expect(await offers(app, 0, "uninstall-0")).toBe(false);
});

test("a Node.js that Vite+ provides says how to use another one, and offers no uninstall", async () => {
  // Vite+ is installed, so its method is the only one. The user set an exact default version in Vite+.
  const vp = "/Users/dev/.local/share/vite-plus/bin/vp";
  const fromVitePlus = {
    ...instance,
    source: "vite-plus" as const,
    version: "24.24.0",
    bin: "node",
    path: "/Users/dev/.local/share/vite-plus/bin/node",
    real_path: vp,
    standing: "recommended" as const,
    held: true,
  };
  const vitePlusItself = { ...instance, source: "script" as const, version: "1.10.0", bin: "vp", path: vp, real_path: vp, standing: "recommended" as const };
  const homebrewNode = { ...report.tools[0].instances[1], package: "node", standing: "other-source" as const };
  const tools = [
    { id: "node", name: "Node.js", category: "runtimes", recipe_source: "vite-plus" as const, instances: [fromVitePlus, homebrewNode] },
    { id: "vite-plus", name: "Vite+", category: "build", recipe_source: "script" as const, instances: [vitePlusItself] },
    ...report.tools.filter((tool) => tool.id !== "node"),
  ];
  const scan = () => JSON.stringify({ ...report, tools, findings: [] });
  const app = await launch({ catalog: withVitePlus, scan }).app;
  await app.press("text:Node.js");
  // Homebrew's node goes through Homebrew. Vite+'s stays.
  expect(await offers(app, 1, "uninstall-1", true)).toBe(true);
  expect(await offers(app, 0, "uninstall-0")).toBe(false);
  expect(app.shows("id:update-0")).toBe(false);
  const texts = app.texts();
  expect(standing(app, 0)).toBe("Vite+, on PATH, held");
  expect(texts).toContain("Vite+ provides this Node.js. To use another one, run `vp env off node`. Uninstalling Vite+ removes it.");
  // One method: the page names it, as it does for any tool.
  expect(app.shows("id:methods")).toBe(false);
  expect(texts[texts.indexOf("Method") + 1]).toBe("Vite+");

  const chinese = await launch({ catalog: withVitePlus, scan, locale: "zh-CN" }).app;
  await chinese.press("text:Node.js");
  expect(await offers(chinese, 1, "uninstall-1", true)).toBe(true);
  const zh = chinese.texts();
  expect(zh).toContain("这个 Node.js 由 Vite+ 提供。要改用别的，运行 `vp env off node`；卸载 Vite+ 会一并删除它。");
  expect(zh[zh.indexOf("装法") + 1]).toBe("Vite+");
});

test("a Node.js that Vite+ has not downloaded is not installed, and its page says what the shim would download", async () => {
  // Vite+ follows the newest LTS, and one came out after the user's last download.
  const vp = "/Users/dev/.local/share/vite-plus/bin/vp";
  const vitePlusItself = { ...instance, source: "script" as const, version: "1.10.0", bin: "vp", path: vp, real_path: vp, standing: "recommended" as const };
  const tools = [
    { id: "vite-plus", name: "Vite+", category: "build", recipe_source: "script" as const, instances: [vitePlusItself] },
    ...report.tools.filter((tool) => tool.id !== "node"),
  ];
  const pending = [{ tool: "node", version: "26.16.0" }];
  const scan = () => JSON.stringify({ ...report, tools, findings: [], pending });
  const app = await launch({ catalog: withVitePlus, scan }).app;
  await app.press("Not installed 3");
  await app.press("text:Node.js");
  await app.waitUntil(() => app.shows("id:pending") && app.shows("id:install"));
  expect(app.texts()).toContain("Vite+ manages Node.js and has not downloaded 26.16.0 yet. Running `node` downloads it first, or install it now.");

  const chinese = await launch({ catalog: withVitePlus, scan, locale: "zh-CN" }).app;
  await chinese.press("未安装 3");
  await chinese.press("text:Node.js");
  await chinese.waitUntil(() => chinese.shows("id:pending"));
  expect(chinese.texts()).toContain("Node.js 由 Vite+ 管理，26.16.0 还没下载。第一次运行 `node` 时会先下载，也可以现在安装。");
});

test("cancels a running task", async () => {
  const { app: opening, cancelled } = launch({ slow: true });
  const app = await opening;
  await app.press("text:ripgrep");
  await app.waitUntil(() => app.shows("id:update-0"));
  await app.press("id:update-0");
  await app.press("Run");
  await app.waitUntil(() => opened(app) === "Update ripgrep: Running");
  expect(app.shows("Tasks 1")).toBe(true);

  await app.press("Cancel task");
  await app.waitUntil(() => opened(app) === "Update ripgrep: Cancelled");
  expect(cancelled).toEqual([1]);
  expect(app.shows("Cancel task")).toBe(false);
  expect(app.shows("Tasks 1")).toBe(false);
});

test("the output of a task stays at its end when the task is over", async () => {
  const app = await launch({ lines: 200 }).app;
  await app.press("text:ripgrep");
  await app.waitUntil(() => app.shows("id:update-0"));
  await app.press("id:update-0");
  await app.press("Run");
  // The end of the output is inside the window: the text is far taller than the panel.
  const end = () => {
    const output = app.layout("id:task-output")!;
    expect(output.height).toBeGreaterThan(720);
    return output.y + output.height;
  };
  await app.waitUntil(() => opened(app) === "Update ripgrep: Succeeded");
  expect(end()).toBeLessThan(720);
});

test("an installation its source holds in place says so, and is not among the updates", async () => {
  // bacon built from a Git repository: crates.io's latest version is not its next one.
  const bacon = {
    id: "bacon",
    name: "bacon",
    category: "modern-unix",
    recipe_source: "cargo" as const,
    instances: [
      {
        ...instance,
        source: "cargo" as const,
        package: "bacon",
        version: "3.20.1",
        bin: "bacon",
        path: "/Users/dev/.cargo/bin/bacon",
        real_path: "/Users/dev/.cargo/bin/bacon",
        standing: "recommended" as const,
        held: true,
      },
    ],
  };
  const app = await launch({ scan: () => JSON.stringify({ ...report, tools: [bacon, ...report.tools] }) }).app;
  await app.waitUntil(() => app.shows("Updates 3"));
  expect(rows(app, "tools")[0]).toBe("bacon 3.20.1 held cargo");
  await app.press("Updates 3");
  expect(rows(app, "tools").map((row) => row.split(" ")[0])).toEqual(["pnpm", "ripgrep", "uv"]);
});

test("a switch to the recommended method says what it installs, what it uninstalls and what stays", async () => {
  const { app: opening, started } = launch();
  const app = await opening;
  await app.press("text:uv");
  await app.waitUntil(() => app.shows("id:migrate-0"));
  await app.press("id:migrate-0");
  await app.waitUntil(() => app.shows("id:confirm-run"));
  const shown = app.texts();
  expect(shown).toContain("Switch uv to the recommended method?");
  expect(shown).toContain("Toolup installs first. It uninstalls the old installation only after the new one runs.");
  // The install, then the installation that goes, each with its commands. The checks are no commands.
  const from = shown.indexOf("Install: Official script");
  expect(shown.slice(from, from + 5)).toEqual([
    "Install: Official script",
    "$ sh -c 'curl -LsSf https://astral.sh/uv/install.sh | sh'",
    "Then uninstall: Homebrew, /opt/homebrew/bin/uv",
    "$ brew uninstall uv",
    "Toolup does not move the tool's own configuration and data.",
  ]);

  await app.press("id:confirm-run");
  await app.waitUntil(() => opened(app) === "Switch uv: Succeeded");
  expect(started).toEqual([{ action: "migrate", tool: "uv", instance: 0 }]);
  expect(taskRows(app)).toEqual([`uv Switch Official script Succeeded ${when(NOW)}`]);
});

test("a switch names the installation Toolup cannot remove", async () => {
  // uv from nobody knows where: Toolup installs its own and leaves this one to the user.
  const unknown = report.tools.map((tool) =>
    tool.id !== "uv"
      ? tool
      : { ...tool, instances: [{ ...tool.instances[0], source: "unknown" as const, package: null, path: "/Users/dev/tools/uv", standing: "read-only" as const }] },
  );
  const app = await launch({ scan: () => JSON.stringify({ ...report, tools: unknown }), locale: "zh-CN" }).app;
  await app.press("text:uv");
  await app.waitUntil(() => app.shows("id:migrate-0"));
  expect(await offers(app, 0, "uninstall-0")).toBe(false);
  await app.press("id:migrate-0");
  await app.waitUntil(() => app.shows("id:confirm-run"));
  const shown = app.texts();
  expect(shown).toContain("把 uv 改用推荐方式？");
  const from = shown.indexOf("安装：官方脚本");
  expect(shown.slice(from, from + 5)).toEqual([
    "安装：官方脚本",
    "$ sh -c 'curl -LsSf https://astral.sh/uv/install.sh | sh'",
    "保留：~/tools/uv",
    "Toolup 不知道这一份是怎么装的，所以无法卸载。之后请你自己移除。",
    "工具自己的配置和数据不会迁移。",
  ]);
  await app.press("id:confirm-cancel");
});

/** uv failed and then succeeded. ripgrep failed, and nothing came after. */
const earlier: Past[] = [
  past(1, "uv", "failed", NOW - 3 * DAY),
  past(2, "ripgrep", "failed", NOW - 2 * DAY),
  { ...past(3, "uv", "succeeded", NOW - DAY), earlier: 120 },
];

test("lists the tasks of earlier runs, keeps an unanswered failure at the top, and runs it once more", async () => {
  const { app: opening, started } = launch({ history: earlier });
  const app = await opening;
  await app.waitUntil(() => app.shows("Updates 3"));
  await app.press("Tasks");
  // A later task of uv succeeded. Only the failure of ripgrep still waits for an answer.
  const before = [
    `ripgrep Update Homebrew Failed ${when(NOW - 2 * DAY)}`,
    `uv Update Homebrew Succeeded ${when(NOW - DAY)}`,
    `uv Update Homebrew Failed ${when(NOW - 3 * DAY)}`,
  ];
  expect(taskRows(app)).toEqual(before);
  // The newest task shows: the end of what it printed, and the file with all of it.
  let texts = app.texts();
  expect(opened(app)).toBe("Update uv: Succeeded");
  expect(texts).toContain("All of the output: ~/.local/share/toolup/history/3.json");
  expect(app.accessibility("id:task-output")!.name).toBe(
    "(120 earlier lines are not shown)\n$ brew upgrade uv\n==> Upgrading uv into ~/Library/Caches",
  );
  // A task that succeeded has nothing to run once more.
  expect(app.shows("id:task-retry")).toBe(false);

  await app.press("text:ripgrep");
  await app.waitUntil(() => app.shows("id:task-retry"));
  texts = app.texts();
  expect(opened(app)).toBe("Update ripgrep: Failed");
  expect(texts).toContain("`brew upgrade ripgrep` ended with exit status: 1");

  // Once more goes through the same question as the first time.
  await app.press("id:task-retry");
  await app.waitUntil(() => app.shows("id:confirm-run"));
  texts = app.texts();
  expect(texts).toContain("Update ripgrep?");
  expect(texts).toContain("$ brew upgrade ripgrep");
  expect(started).toEqual([]);
  await app.press("id:confirm-run");
  await app.waitUntil(() => opened(app) === "Update ripgrep: Succeeded");
  expect(started).toEqual([{ action: "update", tool: "ripgrep", instance: 0 }]);
  // The new task answers the failure, which goes back to its place in time.
  expect(taskRows(app)).toEqual([`ripgrep Update Homebrew Succeeded ${when(NOW)}`, before[1], before[0], before[2]]);
});

test("the tasks are one list: a row opens under itself to what its task printed, and closes again", async () => {
  const app = await launch({ history: earlier }).app;
  await app.waitUntil(() => app.shows("Updates 3"));
  await app.press("Tasks");
  // The newest task is open, under its own row and over the next one.
  const at = (id: string) => app.layout(`id:${id}`)!;
  expect(opened(app) === "Update uv: Succeeded").toBe(true);
  expect(at("task-detail").y).toBeGreaterThan(at("task-1").y);
  expect(at("task-2").y).toBeGreaterThan(at("task-detail").y + at("task-detail").height - 1);
  // A press on the open row closes it; on another row, opens that one alone.
  await app.press("id:task-1");
  await app.waitUntil(() => !app.shows("id:task-detail"));
  await app.press("id:task-0");
  await app.waitUntil(() => opened(app) === "Update ripgrep: Failed");
  expect(opened(app) === "Update uv: Succeeded").toBe(false);
  expect(at("task-detail").y).toBeGreaterThan(at("task-0").y);
  expect(at("task-1").y).toBeGreaterThan(at("task-detail").y);
});

test("a failed task copies a report for a coding agent, without logins", async () => {
  const failed = past(4, "ripgrep", "failed", NOW - DAY);
  failed.record.output = [
    "$ brew upgrade ripgrep",
    "curl: (22) https://ada:hunter2@mirror.example/ripgrep.tar.gz returned 403",
    "//registry.npmjs.org/:_authToken=npm_secret",
    "Error: ``` in the output",
  ];
  const { app: opening } = launch({ history: [failed], inheritedProxy: "http://ada:secret@proxy.corp.example:3128" });
  const app = await opening;
  await app.waitUntil(() => app.shows("Updates 3"));
  await app.press("Tasks");
  await app.waitUntil(() => app.shows("id:task-copy"));
  expect(app.clipboard()).toBe(null);
  await app.press("id:task-copy");
  await app.waitUntil(() => app.shows("Copied"));

  const copied = app.clipboard()!;
  expect(copied).toContain("Toolup could not update ripgrep. Find the cause and fix it in https://github.com/fengmk2/toolup");
  expect(copied).toContain("catalog/tools/ripgrep.toml");
  expect(copied).toContain("- Error: `brew upgrade ripgrep` ended with exit status: 1");
  expect(copied).toContain("- All of the output: ~/.local/share/toolup/history/4.json");
  expect(copied).toContain("```sh\nbrew upgrade ripgrep\n```");
  // The output keeps its lines in a fence longer than the backticks it holds.
  expect(copied).toContain("````text\n$ brew upgrade ripgrep\ncurl: (22) https://mirror.example/ripgrep.tar.gz returned 403\n");
  expect(copied).toContain("//registry.npmjs.org/:_authToken=<removed>");
  expect(copied).toContain("- Proxy from the environment: http://proxy.corp.example:3128");
  expect(copied).toContain("- Mirrors: off");
  expect(copied).toContain("## Installations of ripgrep the last scan found");
  expect(copied).toContain("- Catalog 2026.1201.0, built into the app");
  for (const secret of ["hunter2", "secret", "npm_secret", "/Users/dev"]) expect(copied).not.toContain(secret);
});

test("the detail of a tool lists its latest tasks, and one opens in the Tasks view", async () => {
  const more = [past(0, "uv", "succeeded", NOW - 5 * DAY), past(9, "uv", "cancelled", NOW - 4 * DAY), ...earlier];
  const app = await launch({ history: more }).app;
  await app.press("text:uv");
  await app.waitUntil(() => app.shows("id:recent-0"));
  const texts = app.texts();
  const from = texts.indexOf("Latest tasks");
  // The newest three of uv's four.
  expect(texts.slice(from, from + 7)).toEqual([
    "Latest tasks",
    "Update: Succeeded",
    when(NOW - DAY),
    "Update: Failed",
    when(NOW - 3 * DAY),
    "Update: Cancelled",
    when(NOW - 4 * DAY),
  ]);
  expect(app.shows("id:recent-3")).toBe(false);

  await app.press("id:recent-1");
  await app.waitUntil(() => opened(app) === "Update uv: Failed");
  expect(app.texts()).toContain("All of the output: ~/.local/share/toolup/history/1.json");

  // A tool without tasks has no such list.
  const fresh = await launch().app;
  await fresh.press("text:uv");
  expect(await offers(fresh, 0, "uninstall-0", true)).toBe(true);
  expect(fresh.shows("Latest tasks")).toBe(false);
});

test("a skipped version and a pinned installation are not among the updates", async () => {
  const { app: opening, ruled, started } = launch();
  const app = await opening;
  await app.waitUntil(() => app.shows("Updates 3"));
  await app.press("text:ripgrep");
  expect(await offers(app, 0, "skip-0", true)).toBe(true);
  let menu = await menuTexts(app, 0);
  expect(menu).toContain("Skip 16.0.0");
  expect(menu).toContain("Pin at 15.1.0");

  // Skip the version Homebrew offers.
  await choose(app, 0, "skip-0");
  await app.waitUntil(() => app.shows("Updates 2"));
  expect(rows(app, "tools")).toContain("ripgrep 15.1.0 16.0.0 skipped Homebrew");
  expect(standing(app, 0)).toBe("Homebrew, on PATH, skipping 16.0.0");
  expect(app.shows("id:update-0")).toBe(false);
  expect(await offers(app, 0, "uninstall-0", true)).toBe(true);
  // One rule at a time: the pin comes back when the skip is gone.
  expect(await offers(app, 0, "pin-0")).toBe(false);
  menu = await menuTexts(app, 0);
  expect(menu).toContain("Stop skipping 16.0.0");

  // The rule is the core's to keep: another scan has it.
  await app.press("id:rescan");
  await app.waitUntil(() => app.shows("Updates 2"));
  expect(await offers(app, 0, "unskip-0", true)).toBe(true);

  await choose(app, 0, "unskip-0");
  await app.waitUntil(() => app.shows("Updates 3"));
  expect(app.shows("id:update-0")).toBe(true);

  // Pin it at the version it has.
  await choose(app, 0, "pin-0");
  await app.waitUntil(() => app.shows("Updates 2"));
  expect(rows(app, "tools")).toContain("ripgrep 15.1.0 pinned Homebrew");
  expect(standing(app, 0)).toBe("Homebrew, on PATH, pinned, 16.0.0 is out");
  expect(await offers(app, 0, "unpin-0", true)).toBe(true);
  expect(ruled).toEqual([
    { tool: "ripgrep", instance: 0, rule: "skip" },
    { tool: "ripgrep", instance: 0, rule: "clear" },
    { tool: "ripgrep", instance: 0, rule: "pin" },
  ]);

  // A version manager's Node.js is not Toolup's to update: no rule for it. Homebrew's is.
  await app.press("text:Node.js");
  expect(await offers(app, 1, "pin-1", true)).toBe(true);
  expect(await offers(app, 0, "pin-0")).toBe(false);
  expect(await offers(app, 1, "skip-1")).toBe(false);

  // "Update all" leaves the pinned ripgrep out.
  await app.press("Updates 2");
  expect(rows(app, "tools").map((row) => row.split(" ")[0])).toEqual(["pnpm", "uv"]);
  await app.press("Update all");
  await app.waitUntil(() => app.shows("Run 2 updates?"));
  expect(app.texts()).not.toContain("$ brew upgrade ripgrep");
  await app.press("Cancel");
  expect(started).toEqual([]);

  const chinese = await launch({ locale: "zh-CN" }).app;
  await chinese.press("text:ripgrep");
  expect(await offers(chinese, 0, "skip-0", true)).toBe(true);
  expect(await menuTexts(chinese, 0)).toContain("忽略 16.0.0");
  await choose(chinese, 0, "pin-0");
  expect(await offers(chinese, 0, "unpin-0", true)).toBe(true);
  expect(standing(chinese, 0)).toBe("Homebrew，生效，已固定，新版本 16.0.0");
  expect(await menuTexts(chinese, 0)).toContain("取消固定");
});

test("an official binary says what Toolup downloads and where it goes, and asks before it changes PATH", async () => {
  const direct = (id: string): Tool => ({
    ...homebrew(id, id, `The tool ${id}.`),
    recipes: [{ ...homebrew(id, id, "").recipes[0], method: { source: "direct" } }],
  });
  const { app: opening, started } = launch({ catalog: [...catalog, direct("jq"), direct("bat")] });
  const app = await opening;
  await app.press("Not installed 4");
  expect(rows(app, "available")).toContain("jq Official binary The tool jq.");

  // Something else has the place of the command: no install, and the reason.
  await app.press("text:bat");
  await app.waitUntil(() => app.shows("~/.local/bin/bat is in the way: Toolup did not put it there. Move it away first."));
  expect(app.shows("id:install")).toBe(false);

  await app.press("text:jq");
  await app.waitUntil(() => app.shows("id:install"));
  await app.press("id:install");
  const texts = app.texts();
  expect(texts).toContain("Install jq?");
  expect(texts).toContain("Toolup does these steps itself, with the files of the tool's own releases:");
  expect(texts).toContain("download https://github.com/jqlang/jq/releases/download/jq-<latest version>/jq-macos-arm64");
  expect(texts).toContain("compare its SHA-256 with sha256sum.txt");
  expect(texts).toContain("unpack into ~/.local/share/toolup/tools/jq");
  expect(texts).toContain("link ~/.local/bin/jq");
  // The line for PATH is the user's to take or leave. It is taken until the user says no.
  expect(texts).toContain("Add ~/.local/bin to PATH");
  expect(texts).toContain("PATH does not have ~/.local/bin, so a shell does not find the command there. Toolup adds this line to ~/.zshrc, once:");
  expect(texts).toContain('export PATH="$HOME/.local/bin:$PATH"');
  expect(String(app.accessibility("id:confirm-path")!.checked)).toBe("true");
  expect(texts).toContain("A new terminal has the directory on PATH.");

  await app.press("id:confirm-path");
  expect(String(app.accessibility("id:confirm-path")!.checked)).toBe("false");
  expect(app.texts()).toContain("Toolup leaves the file as it is, and does not ask again. Add the directory to PATH yourself.");
  await app.press("Run");
  await app.waitUntil(() => opened(app) === "Install jq: Succeeded");
  expect(started).toEqual([{ action: "install", tool: "jq", path: false }]);

  // The next box starts from the plan again, and a yes goes to the core as a yes.
  await app.press("Not installed 4");
  await app.press("text:jq");
  await app.waitUntil(() => app.shows("id:install"));
  await app.press("id:install");
  expect(String(app.accessibility("id:confirm-path")!.checked)).toBe("true");
  await app.press("Run");
  await app.waitUntil(() => started.length === 2);
  expect(started[1]).toEqual({ action: "install", tool: "jq", path: true });
});

test("keeps a proxy, and a task's question names it without the login", async () => {
  const { app: opening, kept, scans } = launch({ inheritedProxy: "http://127.0.0.1:7890" });
  const app = await opening;
  await app.waitUntil(() => app.shows("Updates 3"));
  await app.press("Settings");
  await app.waitUntil(() => app.shows("id:proxy"));
  expect(app.texts()).toContain("No proxy is set here. Toolup was started with the proxy http://127.0.0.1:7890, and uses that.");
  expect(app.texts()).toContain("These settings are in ~/.local/share/toolup/settings.json.");
  expect(app.accessibility("id:proxy-save")!.disabled).toBe(true);

  // An address no proxy has is not kept, and the page says why.
  await app.type("id:proxy", "ftp://proxy.corp.example");
  await app.press("id:proxy-save");
  await app.waitUntil(() => app.shows("`ftp://` is not a proxy Toolup can use: it takes http://, https://, socks5:// and socks5h://"));
  expect(kept).toEqual([]);

  await app.clear("id:proxy");
  await app.type("id:proxy", "ada:secret@proxy.corp.example:3128");
  const before = scans();
  await app.press("id:proxy-save");
  await app.waitUntil(() => app.shows("This proxy takes the place of the one Toolup was started with."));
  expect(kept).toEqual([{ proxy: "http://ada:secret@proxy.corp.example:3128", mirrors: noMirrors }]);
  expect(app.shows("`ftp://` is not a proxy Toolup can use: it takes http://, https://, socks5:// and socks5h://")).toBe(false);
  // The update check goes another way from now on: the app asks again.
  await app.waitUntil(() => scans() > before);

  await app.press("Not installed 2");
  await app.press("text:fd");
  await app.waitUntil(() => app.shows("id:install"));
  await app.press("id:install");
  expect(app.texts()).toContain("Through the proxy http://proxy.corp.example:3128.");
  expect(app.texts().join("\n")).not.toContain("secret");
  await app.press("Cancel");
});

test("turns the mirrors on, leaves one registry out, and shows the mirror in a command", async () => {
  const { app: opening, kept, started } = launch();
  const app = await opening;
  await app.waitUntil(() => app.shows("Updates 3"));
  await app.press("Settings");
  await app.waitUntil(() => app.shows("id:mirrors-on"));
  // In a window each registry is a row: its name, under it its mirror.
  expect(app.texts()).toContain("https://mirrors.tuna.tsinghua.edu.cn/homebrew-bottles (TUNA)");
  expect(app.texts()).toContain("https://rsproxy.cn/index (RsProxy)");
  expect(app.accessibility("id:mirrors-on")!.checked).toBe("false");
  // A registry has its mirror once the preset is on.
  expect(app.accessibility("id:mirror-cargo")!.disabled).toBe(true);

  await app.press("id:mirrors-on");
  await app.waitUntil(() => app.accessibility("id:mirrors-on")!.checked === "true");
  expect(app.accessibility("id:mirror-cargo")!.checked).toBe("true");
  await app.press("id:mirror-cargo");
  await app.waitUntil(() => app.accessibility("id:mirror-cargo")!.checked === "false");
  expect(kept.map((asked) => asked.mirrors)).toEqual([
    { ...noMirrors, on: true },
    { ...noMirrors, on: true, cargo: false },
  ]);

  await app.press("Not installed 2");
  await app.press("text:fd");
  await app.waitUntil(() => app.shows("id:install"));
  await app.press("id:install");
  const command = `$ HOMEBREW_API_DOMAIN=${BREW_MIRROR}/api HOMEBREW_BOTTLE_DOMAIN=${BREW_MIRROR} brew install fd`;
  expect(app.texts()).toContain(command);
  await app.press("Run");
  await app.waitUntil(() => opened(app) === "Install fd: Succeeded");
  expect(started).toEqual([{ action: "install", tool: "fd" }]);
});

test("adds the line for PATH from the settings, and takes it out again", async () => {
  const { app: opening, pathSet } = launch({ shell: { on_path: false } });
  const app = await opening;
  await app.waitUntil(() => app.shows("Updates 3"));
  await app.press("Settings");
  await app.waitUntil(() => app.shows("id:path-add"));
  expect(app.texts()).toContain("PATH does not have ~/.local/bin, where the commands of official binaries go.");
  expect(app.texts()).toContain("The line for ~/.zshrc:");
  expect(app.texts()).toContain('export PATH="$HOME/.local/bin:$PATH"');

  await app.press("id:path-add");
  await app.waitUntil(() => app.shows("id:path-remove"));
  expect(app.texts()).toContain("~/.zshrc has the line that puts ~/.local/bin on PATH: a new terminal has it. The PATH Toolup was started with does not.");
  expect(app.shows("id:path-add")).toBe(false);
  await app.press("id:path-remove");
  await app.waitUntil(() => app.shows("id:path-add"));
  expect(pathSet).toEqual([true, false]);
});

test("leaves a line for PATH that the user wrote, and a shell it does not know", async () => {
  const theirs = await launch({ shell: { on_path: false, added: true, ours: false } }).app;
  await theirs.press("Settings");
  await theirs.waitUntil(() => theirs.shows("The file has this line, and Toolup did not write it: it stays."));
  expect(theirs.shows("id:path-add") || theirs.shows("id:path-remove")).toBe(false);

  const unknown = await launch({ shell: { on_path: false, file: null, line: null } }).app;
  await unknown.press("Settings");
  await unknown.waitUntil(() => unknown.shows("Toolup does not know the configuration file of this shell. Add the directory to PATH yourself."));
  expect(unknown.shows("id:path-add")).toBe(false);

  const onPath = await launch().app;
  await onPath.press("Settings");
  await onPath.waitUntil(() => onPath.shows("PATH has ~/.local/bin, where the commands of official binaries go."));
  // PATH has the directory: there is no line to offer.
  expect(onPath.shows("id:path-add")).toBe(false);
  expect(onPath.shows("The line for ~/.zshrc:")).toBe(false);
});

test("on Windows, puts the bin directory in the Path of the account, and takes it out again", async () => {
  const windows = { dir: WINDOWS_BIN, on_path: false, file: null, line: null, account: true };
  const { app: opening, pathSet } = launch({ shell: windows });
  const app = await opening;
  await app.press("Settings");
  await app.waitUntil(() => app.shows("id:path-add"));
  expect(app.texts()).toContain(`PATH does not have ${WINDOWS_BIN}, where the commands of official binaries go.`);
  expect(app.texts()).toContain("Toolup puts the directory first in the Path of your Windows account, in HKEY_CURRENT_USER\\Environment.");
  expect(app.texts()).toContain("Add to PATH");
  expect(app.shows("Toolup does not know the configuration file of this shell. Add the directory to PATH yourself.")).toBe(false);

  await app.press("id:path-add");
  await app.waitUntil(() => app.shows("id:path-remove"));
  expect(app.texts()).toContain(`The Path of your Windows account has ${WINDOWS_BIN}: a new terminal has it. The PATH Toolup was started with does not.`);
  await app.press("id:path-remove");
  await app.waitUntil(() => app.shows("id:path-add"));
  expect(pathSet).toEqual([true, false]);

  // A directory the user put there stays.
  const theirs = await launch({ shell: { ...windows, added: true, ours: false } }).app;
  await theirs.press("Settings");
  await theirs.waitUntil(() => theirs.shows("The Path of your account has this directory, and Toolup did not put it there: it stays."));
  expect(theirs.shows("id:path-add") || theirs.shows("id:path-remove")).toBe(false);
});

test("on Windows, the box of an official binary offers the Path of the account", async () => {
  const jq: Tool = {
    ...homebrew("jq", "jq", "The tool jq."),
    recipes: [{ ...homebrew("jq", "jq", "").recipes[0], platforms: ["windows"], method: { source: "direct" } }],
  };
  const windows = JSON.stringify({ ...report, platform: "windows" });
  const { app: opening, started } = launch({ catalog: [...catalog, jq], scan: () => windows });
  const app = await opening;
  await app.waitUntil(() => app.shows("Not installed 3"));
  await app.press("Not installed 3");
  await app.press("text:jq");
  await app.waitUntil(() => app.shows("id:install"));
  await app.press("id:install");
  const texts = app.texts();
  expect(texts).toContain(`Add ${WINDOWS_BIN} to PATH`);
  expect(texts).toContain(
    `PATH does not have ${WINDOWS_BIN}, so a terminal does not find the command there. Toolup puts the directory first in the Path of your Windows account, once.`,
  );
  expect(texts.some((text) => text.includes("export PATH"))).toBe(false);
  expect(texts).toContain("A new terminal has the directory on PATH.");

  await app.press("id:confirm-path");
  expect(app.texts()).toContain("Toolup leaves the Path of your account as it is, and does not ask again. Add the directory to PATH yourself.");
  await app.press("Run");
  await app.waitUntil(() => started.length === 1);
  expect(started).toEqual([{ action: "install", tool: "jq", path: false }]);
});

test("an app that does not update itself names the command that updates it, by how it was installed", () => {
  // The terminal app.
  expect(updateCommand("homebrew", true, false)).toBe("brew upgrade toolup");
  expect(updateCommand("scoop", true, true)).toBe("scoop update toolup");
  expect(updateCommand("script", true, false)).toBe("curl -fsSL https://github.com/fengmk2/toolup/releases/latest/download/install.sh | sh");
  expect(updateCommand("script", true, true)).toBe("irm https://github.com/fengmk2/toolup/releases/latest/download/install.ps1 | iex");
  // A copy from a release: the settings point at the releases.
  expect(updateCommand(null, true, false)).toBe(null);
  // The desktop app updates itself, except Scoop's copy.
  expect(updateCommand("scoop", false, true)).toBe("scoop update toolup-app");
  expect(updateCommand("homebrew", false, false)).toBe(null);
  expect(updateCommand(null, false, true)).toBe(null);
});

test("asks a user whose language is Chinese about mirrors, once", async () => {
  const { app: opening, kept, scans } = launch({ locale: "zh-Hans-CN", mirrors: { asked: false } });
  const app = await opening;
  await app.waitUntil(() => app.shows("从国内镜像安装？"));
  expect(app.texts()).toContain("npm：https://registry.npmmirror.com（npmmirror）");
  expect(app.texts()).toContain("uv：https://pypi.tuna.tsinghua.edu.cn（TUNA）");
  const before = scans();
  await app.press("使用镜像");
  await app.waitUntil(() => kept.length === 1);
  expect(kept).toEqual([{ proxy: "", mirrors: { ...noMirrors, on: true } }]);
  expect(app.shows("id:mirror-question")).toBe(false);
  // The update check reads the mirrors from now on.
  await app.waitUntil(() => scans() > before);
  await app.press("设置");
  await app.waitUntil(() => app.shows("id:mirrors-on"));
  expect(app.accessibility("id:mirrors-on")!.checked).toBe("true");

  // A no is an answer too.
  const second = launch({ locale: "zh-Hans-CN", mirrors: { asked: false } });
  const official = await second.app;
  await official.waitUntil(() => official.shows("用官方源"));
  await official.press("用官方源");
  await official.waitUntil(() => second.kept.length === 1);
  expect(second.kept).toEqual([{ proxy: "", mirrors: noMirrors }]);

  // English, or an answer already given: no question.
  const english = await launch({ mirrors: { asked: false } }).app;
  await english.waitUntil(() => english.shows("Updates 3"));
  expect(english.shows("id:mirror-question")).toBe(false);
  const answered = await launch({ locale: "zh-Hans-CN" }).app;
  await answered.waitUntil(() => answered.shows("可更新 3"));
  expect(answered.shows("id:mirror-question")).toBe(false);
});

test("a scan that ends keeps the tabs, so a press on its way to one lands", async () => {
  // The second scan finds nothing wrong: the count on the tab changes.
  let scans = 0;
  const { app: opening } = launch({ scan: () => JSON.stringify((scans += 1) === 1 ? report : { ...report, findings: [] }) });
  const app = await opening;
  // The pointer picked the tab, and the scan ended before the press arrived.
  const tab = viewNamed(app, "Diagnostics 1");
  await app.press("id:rescan");
  expect(app.shows("Diagnostics 0")).toBe(true);
  await app.press(`view:${tab}`);
  expect(app.texts()).toContain("No finding: no tool is installed more than once.");
});

/** The app with ripgrep's details open, and the core's answers of a kind in `held`: they wait for `release`. */
async function holding(terminal: boolean) {
  type Kind = "scan" | "check" | "plan";
  const held = new Set<Kind>();
  const waiting: { kind: Kind; go: () => void }[] = [];
  const answer = (kind: Kind, text: string) => (held.has(kind) ? new Promise<string>((resolve) => waiting.push({ kind, go: () => resolve(text) })) : text);
  const release = () => {
    held.clear();
    waiting.splice(0).forEach(({ go }) => go());
  };
  let checks = 0;
  const { app: opening } = launch({
    terminal,
    scan: () => answer("scan", JSON.stringify(report)),
    check: (json: string) => {
      checks += 1;
      return answer("check", JSON.stringify(checked(JSON.parse(json))));
    },
    planned: (text: string) => answer("plan", text),
  });
  const app = await opening;
  await app.waitUntil(() => app.shows("Updates 3"));
  await app.press("text:ripgrep");
  await app.waitUntil(() => app.shows("id:more-0"));
  return { app, held, waiting, release, checks: () => checks };
}

test("in a terminal the menu the user opened stays open when a scan ends", async () => {
  const { app, held, waiting, release, checks } = await holding(true);
  held.add("scan");
  await app.press("id:rescan");
  await app.press("id:more-0");
  expect(waiting.length).toBe(1);
  expect(app.shows("id:uninstall-0")).toBe(true);
  release();
  await app.waitUntil(() => checks() === 2);
  await app.wait(50);
  expect(app.shows("Updates 3")).toBe(true);
  expect(app.shows("id:uninstall-0")).toBe(true);
});

test("in a window the menu the user opened stays open when the update check ends, and its uninstall works at once", async () => {
  // A window shows no details while it scans, and shows them again while it checks.
  const { app, held, waiting, release } = await holding(false);
  held.add("check");
  await app.press("id:rescan");
  await app.press("id:more-0");
  expect(waiting.length).toBe(1);
  expect(app.shows("id:uninstall-0")).toBe(true);
  // The check ends, and the core has not planned the offers of its report yet.
  release();
  held.add("plan");
  await app.waitUntil(() => waiting.length > 0);
  expect(app.shows("id:uninstall-0")).toBe(true);
  await app.press("id:uninstall-0");
  expect(app.shows("Uninstall ripgrep?")).toBe(false);
  release();
  await app.waitUntil(() => app.shows("Uninstall ripgrep?"));
});

// A press is a button that goes down and up again. Views built anew in between would lose it.
/** Presses controls while an update check ends, and gives those that lost their press. */
async function pressAsChecksEnd(terminal: boolean) {
  let checking: (() => void) | null = null;
  let hold = false;
  const { app: opening } = launch({
    terminal,
    clock: true,
    list: { compared: listed },
    check: (json: string) => {
      const answer = JSON.stringify(checked(JSON.parse(json)));
      return hold ? new Promise<string>((resolve) => (checking = () => resolve(answer))) : answer;
    },
  });
  const app = await opening;
  await app.waitUntil(() => app.shows("Updates 3") && app.shows("id:view-list"));
  // The views of a control. A terminal's press belongs to the innermost one under the mouse, a
  // headless one to the control: here a press would work with a new text in a button.
  const viewsOf = (control: string) => {
    const frame = app.layout(control)!;
    const views: string[] = [];
    // No list of the ids: they grow as the app builds views, with gaps where it built some again.
    for (let id = 1, end = 3000; id < end; id += 1) {
      const at = app.layout(`view:${id}`);
      if (!at) continue;
      end = Math.max(end, id + 3000);
      if (at.x >= frame.x && at.y >= frame.y && at.x + at.width <= frame.x + frame.width && at.y + at.height <= frame.y + frame.height) views.push(`view:${id}`);
    }
    return views;
  };
  const lost: string[] = [];
  // `works`: what shows that the press on `control` in `view` arrived. There are no updates to
  // press while the check for them runs.
  const press = async (view: string, control: string, works: () => boolean, row?: string) => {
    await app.press(`id:view-${view}`);
    if (row) await app.press(row);
    hold = true;
    await app.press("id:rescan");
    await app.waitUntil(() => checking !== null && app.shows(`id:${control}`));
    const views = viewsOf(`id:${control}`);
    expect(views.length).toBeGreaterThan(1);
    await app.dragAndHold(`id:${control}`, { x: 0, y: 0 });
    checking!();
    checking = null;
    hold = false;
    await app.wait(100);
    if (!views.every((one) => app.layout(one))) lost.push(`${control} in ${view}, built again`);
    await app.drop();
    await app.wait(50);
    if (!works()) lost.push(`${control} in ${view}`);
    if (app.shows("id:confirm")) await app.press("Cancel");
  };
  return { app, press, lost };
}

for (const terminal of [false, true]) {
  const where = terminal ? "in a terminal" : "in a window";

  test(`${where} a press on the page works while an update check ends`, async () => {
    const { app, press, lost } = await pressAsChecksEnd(terminal);
    const selected = (id: string) => () => app.accessibility(id)!.selected;
    await press("all", "view-list", () => app.shows("id:list-missing"));
    await press("list", "install-missing", () => app.shows("id:confirm"));
    await press("list", "list-listed", selected("id:list-listed"));
    await press("outside", "outside-strays", selected("id:outside-strays"));
    expect(lost).toEqual([]);
  }, 60000);

  test(`${where} a press in the details works while an update check ends`, async () => {
    const { app, press, lost } = await pressAsChecksEnd(terminal);
    await press("available", "install", () => app.shows("id:confirm"), "text:fd");
    await press("all", "homepage", () => app.openedUrls().length === 1, "text:ripgrep");
    await press("all", "catalog-file", () => app.openedUrls().length === 2, "text:ripgrep");
    expect(lost).toEqual([]);
  }, 60000);
}

test("the Diagnostics view lists a tool installed more than once, and says which installation runs", async () => {
  const { app: opening, started } = launch();
  const app = await opening;
  await app.press("Diagnostics 1");
  // In a window the page has no description: the table says it all.
  expect(app.texts()).not.toContain("From the last scan. Select a row for the installations and what Toolup can do with each.");
  expect(rows(app, "findings")).toEqual(["Installed more than once Node.js 2 installations, runs 26.15.0 (vp)"]);

  await app.press("text:Node.js");
  const texts = app.texts();
  expect(texts).toContain("Node.js is installed 2 times. The command node runs 26.15.0 from vp.");
  expect(texts).toContain("The other installations take disk space, and their sources still update them. Uninstall the ones you do not use.");
  expect(standing(app, 0)).toBe("vp, on PATH, read-only");
  expect(standing(app, 1)).toBe("Homebrew, not on PATH, up to date");
  // Neither is newer than the one the command runs.
  expect(texts.some((text) => text.includes("newer than the one on PATH"))).toBe(false);

  // The installation the user does not use goes from here, through its source.
  expect(await offers(app, 1, "uninstall-1", true)).toBe(true);
  expect(await offers(app, 0, "uninstall-0")).toBe(false);
  await choose(app, 1, "uninstall-1");
  expect(app.texts()).toContain("Uninstall Node.js?");
  expect(app.texts()).toContain("$ brew uninstall node@24");
  await app.press("Run");
  await app.waitUntil(() => opened(app) === "Uninstall Node.js: Succeeded");
  expect(started).toEqual([{ action: "uninstall", tool: "node", instance: 1 }]);
});

test("the Diagnostics view puts a command that runs an older version first", async () => {
  // cargo built ripgrep long ago, and its directory is before Homebrew's on PATH.
  const old = { ...instance, source: "cargo" as const, package: "ripgrep", version: "14.1.0", bin: "rg", standing: "other-source" as const };
  const fromCargo = { ...old, path: "/Users/dev/.cargo/bin/rg", real_path: "/Users/dev/.cargo/bin/rg" };
  const twice = (tool: Report["tools"][number]) => ({ ...tool, instances: [fromCargo, { ...tool.instances[0], active: false }] });
  const tools = report.tools.map((tool) => (tool.id === "ripgrep" ? twice(tool) : tool));
  const findings: Finding[] = [{ kind: "shadowed", tool: "ripgrep", active: 0, newer: [1] }, ...report.findings!];
  const app = await launch({ scan: () => JSON.stringify({ ...report, tools, findings }) }).app;

  await app.press("Diagnostics 2");
  expect(rows(app, "findings")).toEqual([
    "PATH runs an older version ripgrep runs 14.1.0 (cargo), has 15.1.0 (Homebrew)",
    "Installed more than once Node.js 2 installations, runs 26.15.0 (vp)",
  ]);
  await app.press("text:ripgrep");
  const texts = app.texts();
  expect(texts).toContain("The command rg runs 14.1.0 from cargo, the first on PATH. Homebrew has 15.1.0.");
  expect(texts).toContain("To run the newer one, update or uninstall the cargo installation, or put the newer one's directory earlier on PATH.");
  expect(standing(app, 0)).toBe("cargo, on PATH, other source");
  expect(standing(app, 1)).toBe("Homebrew, shadowed, newer than the one on PATH");

  // The search narrows the findings by the tool's name.
  await app.press("id:search");
  await app.type("text:Search by name", "node");
  expect(app.shows("text:2 installations, runs 26.15.0 (vp)")).toBe(true);
  expect(app.shows("text:runs 14.1.0 (cargo), has 15.1.0 (Homebrew)")).toBe(false);
  // ripgrep is gone from the list, so the first row left is selected: Node.js, and its finding.
  expect(standing(app, 0)).toBe("vp, on PATH, read-only");
  await app.clear("text:node");
  await app.type("text:Search by name", "nothing-like-this");
  expect(app.texts()).toContain("No tools match.");
  await app.clear("text:nothing-like-this");

  // The Installed view says the same about the tool.
  await app.press("Installed 4");
  await app.press("text:ripgrep");
  expect(app.shows("id:finding")).toBe(true);
  expect(app.texts()).toContain("PATH runs an older version");
  await app.press("text:pnpm");
  expect(app.shows("id:finding")).toBe(false);
});

test("the Diagnostics view says so when the scan found nothing wrong", async () => {
  const once = report.tools.map((tool) => ({ ...tool, instances: tool.instances.slice(0, 1) }));
  const app = await launch({ scan: () => JSON.stringify({ ...report, tools: once, findings: [] }) }).app;
  await app.press("Diagnostics 0");
  expect(app.texts()).toContain("No finding: no tool is installed more than once.");
  expect(app.texts()).not.toContain("No tools match.");

  // A report from a core that had no findings yet reads the same.
  const { findings: _, ...older } = report;
  const before = await launch({ scan: () => JSON.stringify(older) }).app;
  await before.press("Diagnostics 0");
  expect(before.texts()).toContain("No finding: no tool is installed more than once.");
});

test("the Diagnostics view shows Chinese to a user whose language is Chinese", async () => {
  const app = await launch({ locale: "zh-Hans-CN" }).app;
  await app.press("诊断 1");
  expect(rows(app, "findings")).toEqual(["重复安装 Node.js 2 个安装实例，生效 26.15.0（vp）"]);
  await app.press("text:Node.js");
  expect(app.texts()).toContain("Node.js 装了 2 份。命令 node 运行的是 vp 的 26.15.0。");
  expect(app.texts()).toContain("其余几份占着磁盘，它们的渠道还会继续更新它们。不用的可以卸载。");
});

test("a build that asks no registry works with its own catalog, and says so", async () => {
  const { app: opening, looks } = launch();
  const app = await opening;
  await app.waitUntil(() => app.shows("Updates 3"));
  // The app asks at its start, and the core asks nobody.
  expect(looks).toEqual(["start"]);
  await app.press("Settings");
  await app.waitUntil(() => app.shows("id:catalog"));
  expect(app.texts()).toContain(`The catalog of ${when(minute(BUILT))}, built into this app.`);
  expect(app.texts()).toContain("This build works with the catalog built into it: the project publishes no other yet.");
  expect(app.shows("id:catalog-auto")).toBe(false);
  expect(app.shows("id:catalog-check")).toBe(false);
});

test("a development build says so in the settings, and offers no update check", async () => {
  const app = await launch().app;
  await app.press("Settings");
  await app.waitUntil(() => app.shows("id:app-version"));
  // A test runs the app as `nsh run` does: NSH gives it no version, and it never updates itself.
  expect(app.texts()).toContain("A development build, which does not update itself.");
  expect(app.shows("id:app-update-check")).toBe(false);
});

/** Waits in real time, outside the app's steps, until `holds` does: 5 s at most. */
async function until(holds: () => boolean): Promise<void> {
  for (let waited = 0; !holds(); waited += 50) {
    if (waited > 5000) throw new Error("the condition never held in 5000 ms");
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
}

/** A packaged Toolup 0.5.0 and the calls the app made to NSH's updater, in order. `found`: what a check
 * finds, 0.5.1 by default. `download`: its download, which ends when the test settles it. */
function packaged(options: { found?: "update" | "nothing" | "failure"; download?: Promise<void> } = {}) {
  const calls: string[] = [];
  const updater = {
    shellInfo: { version: "0.5.0", build: 9, nshVersion: "0.9.0", packages: false },
    checkForUpdate: (asked?: { locale?: string }) => {
      calls.push(`check ${asked?.locale ?? ""}`);
      if (options.found === "failure") throw new Error("github.com did not answer");
      if (options.found === "nothing") return null;
      return { version: "0.5.1", notes: "A patch for the scan with Vite+.\n\n- Counts only the versions Vite+ downloaded.", url: "https://github.com/fengmk2/toolup/releases/download/v0.5.1/Toolup-0.5.1-macos-aarch64.tar.gz", canInstall: true, shell: false };
    },
    // Arguments cross as JSON: the app's progress callback and abort signal do not reach the stand-in.
    downloadUpdate: () => {
      calls.push("download");
      return options.download ?? Promise.resolve();
    },
    installOnQuit: () => void calls.push("install on quit"),
    // The app quits there: a promise that never settles would be rejected as the step ends.
    installAndRestart: () => void calls.push("install and restart"),
    promptForUpdate: (asked?: { quiet?: boolean }) => void calls.push(asked?.quiet ? "prompt quietly" : "prompt"),
  };
  return { updater, calls };
}

/** A download the test ends: `finish` or `fail`. */
function held() {
  let finish!: () => void;
  let fail!: (error: Error) => void;
  const download = new Promise<void>((resolve, reject) => {
    finish = resolve;
    fail = reject;
  });
  return { download, finish, fail };
}

test("the app shows the download of its own update, then asks to restart", async () => {
  const { download, finish } = held();
  const { updater, calls } = packaged({ download });
  const app = await launch({ updater }).app;
  // The check at the start finds 0.5.1, and the sidebar says so whatever the view.
  await app.waitUntil(() => app.shows("id:app-update"));
  expect(app.texts()).toContain("Toolup 0.5.1 is available");
  // A step waits until the app is quiet, and the download keeps it busy until the test ends it: the
  // test reads the screen while the press waits.
  const pressing = app.press("id:app-update-install");
  await until(() => app.shows("id:app-update-progress"));
  expect(app.texts()).toContain("Downloading 0.5.1…");
  finish();
  await pressing;
  await app.waitUntil(() => app.shows("id:app-update-restart"));
  expect(app.texts()).toContain("Toolup 0.5.1 is ready");
  expect(app.texts()).toContain("It installs when you quit Toolup.");
  // The update waits for the quit, and the button installs it now.
  expect(calls).toEqual(["check en-US", "download", "install on quit"]);
  await app.press("id:app-update-restart");
  await app.waitUntil(() => calls.includes("install and restart"));
  expect(app.texts()).toContain("Restarting…");
  expect(calls).not.toContain("prompt quietly");
});

// A step waits until the app is quiet, so a test cannot press Cancel while the download it holds
// runs: the packaged app checks Cancel against a real download.
test("a failed download says why, and offers to try again", async () => {
  const { download, fail } = held();
  const { updater, calls } = packaged({ download });
  const app = await launch({ updater }).app;
  await app.waitUntil(() => app.shows("id:app-update-install"));
  const pressing = app.press("id:app-update-install");
  await until(() => app.shows("id:app-update-progress"));
  fail(new Error("the server closed the connection"));
  await pressing;
  await app.waitUntil(() => app.shows("text:Try again"));
  expect(app.texts()).toContain("The update to 0.5.1 stopped");
  expect(app.texts().some((line) => line.includes("the server closed the connection"))).toBe(true);
  expect(calls).not.toContain("install on quit");
});

test("a check the user asks for says what it found", async () => {
  for (const [found, line] of [
    ["nothing", "Toolup 0.5.0 is the latest version."],
    ["failure", "The check failed: github.com did not answer"],
  ] as const) {
    const app = await launch({ updater: packaged({ found }).updater }).app;
    await app.press("Settings");
    await app.waitUntil(() => app.shows("id:app-update-check"));
    expect(app.shows("id:app-update")).toBe(false);
    await app.press("id:app-update-check");
    await app.waitUntil(() => app.shows(`text:${line}`));
    expect(app.shows("id:app-update")).toBe(false);
  }
});

test("the desktop app from Scoop leaves its updates to Scoop", async () => {
  const { updater, calls } = packaged();
  const app = await launch({ updater, installedBy: "scoop" }).app;
  await app.press("Settings");
  await app.waitUntil(() => app.shows("id:app-update-command"));
  expect(app.texts()).toContain("Scoop installed Toolup, and updates it with this command:");
  expect(app.texts()).toContain("scoop update toolup-app");
  expect(app.shows("id:app-update-check")).toBe(false);
  // No check at start, so no card in the sidebar.
  expect(calls.filter((call) => call.startsWith("check"))).toHaveLength(0);
  expect(app.shows("id:app-update")).toBe(false);
});

test("the settings show the notes of the update", async () => {
  const { updater } = packaged();
  const app = await launch({ updater }).app;
  await app.waitUntil(() => app.shows("id:app-update"));
  await app.press("Settings");
  await app.waitUntil(() => app.shows("id:app-version"));
  expect(app.texts()).toContain("Version 0.5.0, build 9");
  expect(app.texts()).toContain("Counts only the versions Vite+ downloaded.");
  expect(app.shows("id:app-update-check")).toBe(false);
  // The sidebar's button shows the same notes beside it.
  await app.press("id:app-update-notes");
  expect(app.texts()).toContain("What's new in 0.5.1");
});

test("a start in the saved language builds the app once: one scan, one update check", async () => {
  const { updater, calls } = packaged();
  const { app: opening, scans } = launch({ updater, display: { language: "zh", appearance: "dark" } });
  const app = await opening;
  await app.waitUntil(() => app.shows("text:Toolup 0.5.1 已发布"));
  // A second build of the views would scan and check again, and a card in the window would belong to
  // the build whose check NSH turned away.
  expect(calls.filter((call) => call.startsWith("check"))).toHaveLength(1);
  expect(scans()).toBe(1);
});

test("the update's steps in Chinese", async () => {
  const { download, finish } = held();
  const { updater } = packaged({ download });
  const app = await launch({ updater, display: { language: "zh", appearance: "system" } }).app;
  await app.waitUntil(() => app.shows("text:Toolup 0.5.1 已发布"));
  const pressing = app.press("id:app-update-install");
  await until(() => app.shows("text:正在下载 0.5.1…"));
  finish();
  await pressing;
  await app.waitUntil(() => app.shows("text:重启并更新"));
  expect(app.texts()).toContain("退出 Toolup 时自动安装。");
});

test("a start takes a newer catalog, and the app scans again with it", async () => {
  // The newer catalog adds a tool, and has one file in the format of a later app.
  const newer: Newer = { version: NEWER, tools: [...catalog, homebrew("hyperfine", "hyperfine", "A command-line benchmarking tool.")], unread: ["ripgrep.toml"] };
  const { app: opening, looks, scans } = launch({ delivery: { newer } });
  const app = await opening;
  await app.waitUntil(() => app.shows("Not installed 3"));
  expect(looks).toEqual(["start"]);
  expect(scans()).toBe(2);
  await app.press("Not installed 3");
  expect(rows(app, "available")).toContain("hyperfine Homebrew A command-line benchmarking tool.");

  await app.press("Settings");
  await app.waitUntil(() => app.shows("id:catalog-check"));
  const texts = app.texts();
  expect(texts).toContain(`The catalog of ${when(minute(NEWER))}, from https://registry.npmjs.org.`);
  expect(texts).toContain("Files of this catalog that need a newer Toolup: ripgrep.toml. For these tools the app works with the data it was built with.");
  expect(texts).toContain(`Last check ${when(NOW)}: no newer catalog.`);
  // A window leaves the long explanation to a terminal.
  expect(texts.some((text) => text.startsWith("Toolup takes a catalog only when"))).toBe(false);
  expect(app.accessibility("id:catalog-auto")!.checked).toBe("true");
});

test("the settings show what a look of the app's own brought, when it ends while they are open", async () => {
  // The look at start and the daily one go the same way. The registry has a newer catalog from
  // the second on.
  const { app: opening, looks, address } = launch({ delivery: {}, clock: true });
  const app = await opening;
  await app.waitUntil(() => app.shows("Updates 3"));
  expect(looks).toEqual(["start"]);
  await app.press("Settings");
  await app.waitUntil(() => app.shows("id:catalog-check"));
  expect(app.texts()).toContain(`The catalog of ${when(minute(BUILT))}, built into this app.`);
  // What the user is typing into the proxy box is not kept yet, and stays there.
  await app.type("id:proxy", "127.0.0.1:7890");
  expect(app.accessibility("id:proxy-save")!.disabled).toBe(false);

  address.newer = { version: NEWER };
  // The clock resolves once the app is quiet: the daily look has ended by then.
  await app.clock!.fastForward(60 * 60 * 1000);
  expect(looks).toEqual(["start", "daily"]);
  // A newer catalog: the app scans again with it.
  await app.waitUntil(() => app.shows("Updates 3"));
  await app.waitUntil(() => app.shows(`The catalog of ${when(minute(NEWER))}, from https://registry.npmjs.org.`));
  expect(app.accessibility("id:proxy-save")!.disabled).toBe(false);
});

test("with the npm mirror on, the settings say which registry has the say", async () => {
  const { app: opening, address } = launch({ delivery: {}, mirrors: { on: true } });
  const app = await opening;
  await app.waitUntil(() => app.shows("Updates 3"));
  await app.press("Settings");
  await app.waitUntil(() => app.shows("id:catalog-check"));
  const why =
    "Toolup takes a catalog only when it is newer than the one it has, and compares the download with the hash the registry gives. It asks https://registry.npmjs.org which catalog is the newest and downloads it from https://registry.npmmirror.com first, through the proxy above. While https://registry.npmjs.org gives no answer, the answer of https://registry.npmmirror.com counts.";
  // A window leaves the long explanation to a terminal.
  expect(app.texts()).not.toContain(why);

  // Both registries gave nothing: the mirror is on already, so the page does not point at it.
  const failure = "https://registry.npmjs.org/toolup-catalog/latest: http status: 503; https://registry.npmmirror.com/toolup-catalog/latest: http status: 503";
  address.error = failure;
  await app.press("id:catalog-check");
  await app.waitUntil(() => app.shows(`The check at ${when(NOW)} gave no catalog: ${failure}`));
  expect(app.texts().some((text) => text.startsWith("If this registry cannot be reached"))).toBe(false);

  // Without the npm mirror the app asks npm's registry alone, and the page says so.
  await app.press("id:mirror-npm");
  await app.waitUntil(() => app.shows("If this registry cannot be reached from here, turn on the npm mirror above: Toolup then asks the mirror for the catalog too."));
  expect(app.texts()).not.toContain(why);
});

test("the user sets whether the app looks for a catalog by itself, and asks by hand", async () => {
  // The user turned the looks off before: the start asks nobody, and the newer catalog waits at the registry.
  const { app: opening, looks, autoSet, kept, address, scans } = launch({ delivery: { newer: { version: NEWER }, auto: false } });
  const app = await opening;
  await app.waitUntil(() => app.shows("Updates 3"));
  await app.press("Settings");
  await app.waitUntil(() => app.shows("id:catalog-check"));
  const builtin = `The catalog of ${when(minute(BUILT))}, built into this app.`;
  const hint = "If this registry cannot be reached from here, turn on the npm mirror above: Toolup then asks the mirror for the catalog too.";
  expect(app.texts()).toContain(builtin);
  expect(app.texts()).toContain("Not checked yet.");
  expect(app.shows(hint)).toBe(false);
  expect(app.accessibility("id:catalog-auto")!.checked).toBe("false");

  await app.press("id:catalog-auto");
  await app.waitUntil(() => app.accessibility("id:catalog-auto")!.checked === "true");
  expect(autoSet).toEqual([true]);
  // The proxy and the mirrors stay as they are, and nothing is scanned again.
  expect(kept).toEqual([]);
  expect(scans()).toBe(1);

  // A look that fails says why, and the catalog stays. The mirror is off, and the page points at it.
  const failure = "https://registry.npmjs.org/toolup-catalog/latest: http status: 503";
  address.error = failure;
  await app.press("id:catalog-check");
  await app.waitUntil(() => app.shows(`The check at ${when(NOW)} gave no catalog: ${failure}`));
  expect(looks).toEqual(["start", "manual"]);
  expect(app.texts()).toContain(builtin);
  expect(app.shows(`Last check ${when(NOW)}: no newer catalog.`)).toBe(false);
  expect(app.shows(hint)).toBe(true);
  expect(scans()).toBe(1);

  // The next look brings the newer catalog, and the app scans again with it.
  address.error = null;
  await app.press("id:catalog-check");
  await app.waitUntil(() => app.shows(`The catalog of ${when(minute(NEWER))}, from https://registry.npmjs.org.`));
  expect(app.shows(`Last check ${when(NOW)}: no newer catalog.`)).toBe(true);
  expect(app.shows(`The check at ${when(NOW)} gave no catalog: ${failure}`)).toBe(false);
  expect(app.shows(hint)).toBe(false);
  await app.waitUntil(() => scans() === 2);
});

test("the settings switch the language and the appearance, which follow the system until then", async () => {
  const { app: opening, displayed } = launch();
  const app = await opening;
  await app.waitUntil(() => app.shows("Updates 3"));
  await app.press("Settings");
  await app.waitUntil(() => app.shows("id:display"));
  // Each choice is a button naming the one now, which opens a menu of them.
  const now = (choice: string) => app.accessibility(`id:${choice}`)!.name;
  const pick = async (choice: string, value: string) => {
    await app.press(`id:${choice}`);
    await app.press(`id:${choice}-${value}`);
  };
  expect([now("language"), now("appearance")]).toEqual(["Language: Follow the system", "Appearance: Follow the system"]);
  // Each language by its own name.
  await app.press("id:language");
  expect(["language-system", "language-en", "language-zh"].map((id) => app.accessibility(`id:${id}`)!.name)).toEqual(["Follow the system", "English", "中文"]);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:language-en"));
  // The page's ink follows the appearance: the row's name, in either language.
  const ink = () => app.spanStyle(app.shows("id:display >> text:Language") ? "id:display >> text:Language >> nth=1" : "id:display >> text:语言 >> nth=1").color;
  const light = ink();
  await app.setColorScheme("dark");
  await app.waitUntil(() => ink() !== light);
  const dark = ink();
  await app.setColorScheme("light");
  await app.waitUntil(() => ink() === light);

  await pick("language", "zh");
  await app.waitUntil(() => app.shows("语言和外观"));
  expect(app.shows("可更新 3")).toBe(true);
  expect(now("language")).toBe("语言: 中文");
  // The appearance picked stays whatever the system's does.
  await pick("appearance", "dark");
  await app.waitUntil(() => ink() === dark);
  await app.setColorScheme("light");
  await app.wait(50);
  expect(ink()).toBe(dark);
  await pick("appearance", "light");
  await app.waitUntil(() => ink() === light);
  await app.setColorScheme("dark");
  await app.wait(50);
  expect(ink()).toBe(light);

  await pick("language", "system");
  await app.waitUntil(() => app.shows("Language and appearance"));
  await pick("appearance", "system");
  await app.waitUntil(() => ink() === dark);
  expect(displayed).toEqual(["zh system", "zh dark", "zh light", "system light", "system system"]);
});

test("the app starts in the language and the appearance the settings keep", async () => {
  const app = await launch({ display: { language: "zh", appearance: "dark" } }).app;
  await app.waitUntil(() => app.shows("可更新 3"));
  await app.press("设置");
  await app.waitUntil(() => app.shows("id:display"));
  expect(app.accessibility("id:appearance")!.name).toBe("外观: 深色");
  const dark = app.spanStyle("id:display >> text:语言 >> nth=1").color;
  await app.press("id:appearance");
  await app.press("id:appearance-system");
  await app.waitUntil(() => app.spanStyle("id:display >> text:语言 >> nth=1").color !== dark);
});

test("the catalog's part of the settings in Chinese", async () => {
  const app = await launch({ locale: "zh-Hans-CN", delivery: { newer: { version: NEWER, unread: ["ripgrep.toml"] } } }).app;
  await app.waitUntil(() => app.shows("可更新 3"));
  await app.press("设置");
  await app.waitUntil(() => app.shows("id:catalog-check"));
  const texts = app.texts();
  expect(texts).toContain(`${when(minute(NEWER))} 的目录，来自 https://registry.npmjs.org。`);
  expect(texts).toContain("这份目录里要新版 Toolup 才能读取的文件：ripgrep.toml。这些工具沿用应用内置的数据。");
  expect(texts).toContain("启动时和每天检查一次新目录");
  expect(texts).toContain("立即检查");
  expect(texts).toContain(`上次检查 ${when(NOW)}：没有更新的目录。`);
});

test("a tool's page links to its file in the catalog's source", async () => {
  const app = await launch().app;
  await app.press("text:Node.js");
  // Beside the official instructions, under the install method: the header keeps its room for the name.
  const texts = app.texts();
  expect(texts.indexOf("Catalog file")).toBe(texts.indexOf("Official documentation") + 1);
  await app.press("id:catalog-file");
  expect(app.openedUrls()).toEqual(["https://github.com/fengmk2/toolup/blob/main/catalog/tools/node.toml"]);
});

test("a tool you install by hand is not offered to install, and says Toolup updates it", async () => {
  const homebrew: Tool = {
    id: "homebrew",
    name: "Homebrew",
    description: text("A package manager.", "包管理器。"),
    homepage: "https://brew.sh/",
    category: "package-managers",
    bins: ["brew"],
    recipes: [
      {
        platforms: ["macos", "linux"],
        reason: text("Its installer asks for an administrator password.", "它的安装程序要输入管理员密码。"),
        docs: "https://brew.sh/",
        requires: [],
        method: { source: "script", install: null },
      },
    ],
  };
  const app = await launch({ catalog: [...catalog, homebrew] }).app;
  await app.press("Not installed 3");
  expect(rows(app, "available")).toContain("Homebrew Install by hand A package manager.");
  // fd's install method is Homebrew too.
  await app.press("text:A package manager.");
  await app.waitUntil(() => app.shows("Its installer asks for an administrator password."));
  expect(app.texts()).toContain("You install this tool yourself. Toolup checks for its updates and runs them.");
  expect(app.texts()).not.toContain("Method");
  expect(app.shows("id:install")).toBe(false);
});

test("a tool that does not run on this platform is left out of the tools to install", async () => {
  const homebrew: Tool = {
    id: "homebrew",
    name: "Homebrew",
    description: text("A package manager.", "包管理器。"),
    homepage: "https://brew.sh/",
    category: "package-managers",
    bins: ["brew"],
    recipes: [
      {
        platforms: ["macos", "linux"],
        reason: text("Its installer asks for an administrator password.", "它的安装程序要输入管理员密码。"),
        docs: "https://brew.sh/",
        requires: [],
        method: { source: "script", install: null },
      },
      {
        platforms: ["windows"],
        reason: text("Homebrew does not run on Windows itself.", "Homebrew 不能直接在 Windows 上运行。"),
        docs: "https://docs.brew.sh/Installation",
        requires: [],
        method: { source: "unavailable" },
      },
    ],
  };
  const windows = JSON.stringify({ ...report, platform: "windows" });
  const app = await launch({ catalog: [...catalog, homebrew], scan: () => windows }).app;
  // bacon and fd have no method on Windows yet, and still show; Homebrew never runs there.
  await app.waitUntil(() => app.shows("Not installed 2"));
  await app.press("Not installed 2");
  expect(rows(app, "available")).toEqual([
    "bacon Not supported yet A background code checker for Rust.",
    "fd Not supported yet A fast alternative to find.",
  ]);
});

test("a method the catalog took back is not offered, and says why", async () => {
  const why = text("Homebrew removed the formula.", "Homebrew 已经移除这个 formula。");
  const takenBack = catalog.map((tool) =>
    tool.id === "fd" || tool.id === "ripgrep" ? { ...tool, recipes: tool.recipes.map((recipe) => ({ ...recipe, withdrawn: why })) } : tool,
  );
  const app = await launch({ catalog: takenBack }).app;
  await app.waitUntil(() => app.shows("Updates 3"));

  // ripgrep is installed the catalog's way: the method updates it no more, and it can still go.
  await app.press("text:ripgrep");
  expect(await offers(app, 0, "uninstall-0", true)).toBe(true);
  expect(app.shows("id:update-0")).toBe(false);
  expect(app.texts()).toContain("The catalog took this install method back. Toolup installs and updates nothing with it.");
  expect(app.texts()).toContain("Homebrew removed the formula.");
  expect(app.texts()).not.toContain("Method");

  await app.press("Not installed 2");
  expect(rows(app, "available")).toContain("fd Withdrawn A fast alternative to find.");
  await app.press("text:fd");
  await app.waitUntil(() => app.shows("Homebrew removed the formula."));
  expect(app.shows("id:install")).toBe(false);
});

test("the sidebar and the tool's details keep the widths the user drags them to", async () => {
  const app = await launch().app;
  await app.waitUntil(() => app.shows("Updates 3"));
  const edge = (index: number) => `label:Width of the columns >> nth=${index}`;
  const width = () => app.layout("id:tools")!.width;
  const at = width();
  // The sidebar's edge: the middle takes the width.
  await app.drag(edge(0), { x: -40 });
  expect(width()).toBe(at + 40);
  // The details' edge, then back: the middle gives the width and takes it again.
  await app.drag(edge(1), { x: -40 });
  expect(width()).toBe(at);
  await app.drag(edge(1), { x: 40 });
  expect(width()).toBe(at + 40);
  expect(app.storage()).toEqual({ "group-by": "none", "sidebar-width": "232", "details-width": "480" });
  // The middle column keeps its least width: a drag past it stops there. The card's edges of half a
  // point take a whole pixel each on this screen, which has one pixel per point.
  await app.drag(edge(1), { x: -300 });
  expect(app.layout("id:tools")!.width).toBe(480 - 2 * 12 - 2 * 1 - 16);
});

test("the tools group by update status or by source, and the window keeps the choice", async () => {
  const app = await launch().app;
  await app.waitUntil(() => app.shows("Updates 3"));
  expect(app.shows("id:groups")).toBe(false);

  await app.press("id:group-by");
  await app.press("id:group-status");
  await app.waitUntil(() => app.shows("id:groups"));
  expect(app.shows("text:Has an update")).toBe(true);
  expect(app.shows("text:Up to date")).toBe(true);
  expect(rows(app, "tools-0").map((row) => row.split(" ")[0])).toEqual(["pnpm", "ripgrep", "uv"]);
  expect(rows(app, "tools-1").map((row) => row.split(" ")[0])).toEqual(["Node.js"]);
  // The first row of the first group is selected; a row of another group takes the selection.
  expect(app.accessibility("id:tools-0")!.children![0].selected).toBe(true);
  await app.press("id:tools-1 >> text:Node.js");
  expect(app.accessibility("id:tools-1")!.children![0].selected).toBe(true);
  expect(app.accessibility("id:tools-0")!.children![0].selected).toBe(false);
  expect(app.storage()["group-by"]).toBe("status");

  await app.press("id:group-by");
  await app.press("id:group-source");
  await app.waitUntil(() => app.shows("text:Official script") && rows(app, "tools-0").length === 2);
  // Each source by name, after the installation PATH resolves to.
  expect(["Homebrew", "Official script", "vp"].map((title) => app.shows(`text:${title}`))).toEqual([true, true, true]);
  expect(rows(app, "tools-0").map((row) => row.split(" ")[0])).toEqual(["ripgrep", "uv"]);
  expect(app.storage()["group-by"]).toBe("source");

  await app.press("id:group-by");
  await app.press("id:group-none");
  await app.waitUntil(() => !app.shows("id:groups"));
  expect(rows(app, "tools")).toHaveLength(4);
});

test("at first Installed groups its tools by source, under the figures of the scan", async () => {
  const app = await launch({ storage: {} }).app;
  await app.waitUntil(() => app.shows("Updates 3"));
  await app.waitUntil(() => app.shows("id:groups"));
  expect(["Homebrew", "Official script", "vp"].map((title) => app.shows(`text:${title}`))).toEqual([true, true, true]);
  expect(rows(app, "tools-0").map((row) => row.split(" ")[0])).toEqual(["ripgrep", "uv"]);
  expect(app.accessibility("id:stat-tools")!.name).toBe("Tools 4");
  expect(app.accessibility("id:stat-installations")!.name).toBe("Installations 5");
  expect(app.accessibility("id:stat-updates")!.name).toBe("Updates 3");
  // Other source is one table at first, grouped apart from Installed.
  await app.press("id:view-other_source");
  await app.waitUntil(() => !app.shows("id:groups"));
  expect(rows(app, "tools")).toHaveLength(1);
  // Updates has no description under its title.
  await app.press("id:view-updates");
  expect(app.texts()).not.toContain("Each update runs through the source the installation came from.");
});

test("a wheel over a group's rows scrolls the groups, and a press and the arrow keys still pick a row", async () => {
  const app = await launch({ storage: {}, mac: true }).app;
  await app.waitUntil(() => app.shows("id:groups"));
  // Too low for the three groups.
  await app.setViewport(1280, 480);
  const top = () => app.layout("id:tools-0")!.y;
  const at = top();
  await app.wheel("id:tools-0", { y: 40 });
  await app.waitUntil(() => top() === at - 40);
  await app.wheel("id:tools-1", { y: -40 });
  await app.waitUntil(() => top() === at);

  // One row in the list is selected, whichever group it is in.
  const selected = () =>
    [0, 1, 2].flatMap((group) => app.accessibility(`id:tools-${group}`)!.children!.filter((row) => row.selected).map((row) => row.name!.split(" ")[0]));
  expect(selected()).toEqual(["ripgrep"]);
  await app.press("id:tools-0-row-1");
  expect(selected()).toEqual(["uv"]);
  await app.keyboard.press("up");
  expect(selected()).toEqual(["ripgrep"]);
  // Escape lets the row go; a press picks the same row again.
  await app.press("id:tools-0-row-1");
  await app.keyboard.press("escape");
  expect(selected()).toEqual([]);
  await app.press("id:tools-0-row-1");
  expect(selected()).toEqual(["uv"]);
  await app.press("id:tools-2-row-0");
  expect(selected()).toEqual(["Node.js"]);
});

test("in a window too narrow for the widths the user chose, the details give way, then the sidebar", () => {
  // Room for all: the chosen widths.
  expect(fitColumns(1400, 300, 480, true)).toEqual({ side: 300, details: 480 });
  // 100 points short: the details give them.
  expect(fitColumns(1161, 300, 480, true)).toEqual({ side: 300, details: 380 });
  // Short by more than the details have above their least (300): the sidebar gives the rest.
  expect(fitColumns(1000, 400, 720, true)).toEqual({ side: 219, details: 300 });
  // Without the details, only the sidebar gives way, never below its least (200).
  expect(fitColumns(600, 400, 720, false)).toEqual({ side: 200, details: 720 });
  // No size known: as chosen.
  expect(fitColumns(undefined, 400, 720, true)).toEqual({ side: 400, details: 720 });
});

test("every page's first card starts at the same place under the title", async () => {
  const app = await launch({ storage: {} }).app;
  await app.waitUntil(() => app.shows("Updates 3"));
  // 48 points of title bar, then 8: the cards' top edge. A table sits past the card's border, half a
  // point in, which the layout reports rounded to a whole point.
  const top = (selector: string, inset = 0) => app.layout(selector)!.y - inset;
  expect(top("id:stat-tools")).toBe(56);
  await app.press("id:view-outside");
  expect(top("id:outside-packages")).toBe(56);
  const pages = { updates: "id:tools", other_source: "id:tools", diagnostics: "id:findings", available: "id:available", tasks: "id:tasks" } as const;
  for (const [page, table] of Object.entries(pages)) {
    await app.press(`id:view-${page}`);
    expect([page, top(table, 1)]).toEqual([page, 56]);
  }
  await app.press("id:view-settings");
  expect(top("id:display")).toBe(56);
});

/** A list that names ripgrep, fd, bacon, wget, serve and cargo-nextest, and an id the catalog lacks, on the machine of these tests. */
const listed: Compared = {
  rows: [
    { id: "ripgrep", name: "ripgrep", source: null, page: null, added: null, state: "installed" },
    { id: "fd", name: "fd", source: null, page: null, added: null, state: "missing", after: [] },
    { id: "bacon", name: "bacon", source: null, page: null, added: null, state: "by-hand", why: { reason: "requires", tools: ["rustup"] } },
    { id: "homebrew:wget", name: "wget", source: "homebrew", page: null, added: null, state: "installed" },
    { id: "npm:serve", name: "serve", source: "npm", page: "https://www.npmjs.com/package/serve", added: NOW, state: "missing", after: [] },
    { id: "cargo:cargo-nextest", name: "cargo-nextest", source: "cargo", page: "https://crates.io/crates/cargo-nextest", added: null, state: "missing", after: ["rustup"] },
    { id: "uv:ruff", name: "ruff", source: "uv", page: "https://pypi.org/project/ruff/", added: null, state: "unknown" },
  ],
  faults: [{ entry: "ripgrpe", why: "unknown-tool" }],
  extra: ["pnpm", "uv", "cargo:cargo-deny"],
  needed: [
    { id: "homebrew", name: "Homebrew", installed: false, installs: false, by: ["fd", "ripgrep", "tree", "wget", "wireguard-tools"] },
    { id: "node", name: "Node.js", installed: true, installs: false, by: ["serve"] },
  ],
};

/** The List view, once the update check ran. */
async function openList(options: Parameters<typeof launch>[0] = {}) {
  const launched = launch({ list: { compared: listed }, ...options });
  const app = await launched.app;
  await app.waitUntil(() => app.shows("Updates 3") && app.shows("id:view-list"));
  await app.press("id:view-list");
  return { ...launched, app };
}

test("without a list there is no view of one, and nothing is marked", async () => {
  const { app: opening, listLooks } = launch();
  const app = await opening;
  await app.waitUntil(() => app.shows("Updates 3"));
  expect(app.shows("id:view-list")).toBe(false);
  expect(marked(app, "tools")).toEqual([]);
  expect(app.shows("id:list-mark")).toBe(false);
  expect(listLooks).toEqual([]);
});

test("the List view has what is missing, what is not on the list, what is on it, and the rest", async () => {
  const { app, listLooks } = await openList();
  // The app asks the link once at its start.
  expect(listLooks).toEqual(["start"]);
  expect(app.accessibility("id:view-list")!.name).toBe("List, 4 missing");
  expect(["missing", "extra", "listed", "others"].map((part) => app.accessibility(`id:list-${part}`)!.name)).toEqual([
    "Missing 4",
    "Not on the list 3",
    "On the list 3",
    "Other 3",
  ]);
  const date = when(NOW).slice(0, 10);
  expect(rows(app, "list")).toEqual(["Homebrew Needed by fd, ripgrep, tree and 2 more", "fd Homebrew", `serve npm Added to the list on ${date}`, "cargo-nextest cargo After rustup"]);

  // A package the catalog does not have: its page at the registry, and its install.
  await app.press("text:serve");
  await app.waitUntil(() => app.shows("id:install"));
  expect(app.accessibility("id:homepage")!.name).toBe("Package page");
  expect(app.texts()).toContain("Your list names this package.");
  expect(app.shows("id:catalog-file")).toBe(false);

  // The newest install comes first, and a tool of the catalog has no date.
  await app.press("id:list-extra");
  expect(rows(app, "list").map((row) => row.split(" ")[0])).toEqual(["cargo-deny", "pnpm", "uv"]);
  expect(app.accessibility("id:list-mark")!.name).toBe("Not on the list");
  expect(await offers(app, 0, "uninstall-0", true)).toBe(true);

  await app.press("id:list-listed");
  expect(rows(app, "list")).toEqual(["ripgrep 15.1.0 → 16.0.0 Homebrew", "wget 1.25.0 → 1.26.0 Homebrew", "Node.js 26.15.0 vp, Needed by serve"]);
  await app.press("text:Node.js");
  expect(app.accessibility("id:list-mark")!.name).toBe("Needed by serve");

  // The rest says why, and offers no install.
  await app.press("id:list-others");
  expect(rows(app, "list")).toEqual(["bacon Needs you", "ruff Not known", "ripgrpe Not in the catalog"]);
  expect(app.texts()).toContain("Install first: rustup");
  await app.press("text:ruff");
  expect(app.texts()).toContain("uv did not say what it installed, so Toolup cannot tell whether this package is here. Scan again.");
  expect(app.shows("id:install")).toBe(false);
  await app.press("text:ripgrpe");
  expect(app.texts()).toContain("The catalog has no tool with this id. A package goes under [packages], by its package manager.");
});

test("installs what is missing in one question, without what the user leaves out", async () => {
  const { app, started } = await openList();
  expect(app.accessibility("id:install-missing")!.name).toBe("Install 2 missing");
  await app.press("id:install-missing");
  await app.waitUntil(() => app.shows("id:confirm"));
  const texts = app.texts();
  expect(texts).toContain("Install 2 missing?");
  expect(texts).toContain("Once these are installed, the list offers 1 more.");
  expect(texts).toContain("$ brew install fd");
  expect(texts).toContain("$ npm install -g serve");
  expect(texts).toContain(`Added to the list on ${when(NOW).slice(0, 10)}`);

  // With both left out there is nothing to run.
  await app.press("id:confirm-pick-fd");
  await app.press("id:confirm-pick-npm:serve");
  expect(app.accessibility("id:confirm-run")!.disabled).toBe(true);
  await app.press("id:confirm-pick-npm:serve");
  await app.press("id:confirm-run");
  await app.waitUntil(() => started.length > 0);
  await app.wait(100);
  expect(started).toEqual([{ action: "install", tool: "npm:serve" }]);

  // The next question starts with all of them again.
  await app.press("id:view-list");
  await app.waitUntil(() => app.shows("id:install-missing") && !app.accessibility("id:install-missing")!.disabled);
  await app.press("id:install-missing");
  await app.waitUntil(() => app.shows("id:confirm"));
  expect(app.accessibility("id:confirm-pick-fd")!.checked).toBe("true");
});

/** The names of the rows of a table that carry the sign "Not on the list". */
function marked(app: App, table: string): string[] {
  type Node = NonNullable<ReturnType<App["accessibility"]>>;
  const signed = (node: Node): boolean => node.label === "Not on the list" || (node.children ?? []).some(signed);
  const found = app.accessibility(`id:${table}`)!.children!.slice(0, -1).filter(signed);
  return found.map((row) => (row.name ?? "").split(" ")[0]);
}

test("marks what is not on the list in the other views and on its page", async () => {
  const { app } = await openList();
  await app.press("Installed 4");
  expect(marked(app, "tools")).toEqual(["pnpm", "uv"]);
  await app.press("text:pnpm");
  expect(app.accessibility("id:list-mark")!.name).toBe("Not on the list");
  await app.press("text:ripgrep");
  expect(app.shows("id:list-mark")).toBe(false);
  await app.press("Outside the catalog 2");
  expect(marked(app, "others")).toEqual(["cargo-deny"]);
});

test("a list that does not read marks nothing, and the page says why", async () => {
  const broken = { in_force: false, fetched: null, problem: { kind: "web-page" as const } };
  const { app } = await openList({ list: { status: broken, compared: null } });
  expect(app.accessibility("id:list-problem")!.name).toBe(
    `${LIST} gives no list. It is a web page. Use the address of the file itself: on GitHub, the one behind "Raw". Until it does, nothing is marked as missing or not on the list.`,
  );
  expect(app.shows("id:list-missing")).toBe(false);
  expect(app.shows("id:install-missing")).toBe(false);
  await app.press("Installed 4");
  expect(marked(app, "tools")).toEqual([]);
});

test("a link that fails leaves the kept copy in force", async () => {
  const { app } = await openList({ list: { status: { fetched: NOW, problem: { kind: "no-answer", detail: "404 Not Found" } }, compared: listed } });
  expect(app.accessibility("id:list-problem")!.name).toBe(`${LIST} gives no list. The answer: 404 Not Found. Toolup works with its copy of ${when(NOW)}.`);
  expect(app.accessibility("id:list-missing")!.name).toBe("Missing 4");
});

test("the settings keep where the list is, and refuse an address that is of no use", async () => {
  const { app: opening, settings, listLooks, list } = launch();
  const app = await opening;
  list.compared = listed;
  await app.press("Settings");
  expect(app.shows("id:list-check")).toBe(false);
  await app.type("id:list-source", "http://example.com/tools.toml");
  await app.press("id:list-save");
  expect(app.texts()).toContain("A link has to start with https:// and have no spaces.");
  expect(settings.list.source).toBe("");

  await app.clear("id:list-source");
  await app.type("id:list-source", LIST);
  await app.press("id:list-save");
  await app.waitUntil(() => app.shows("id:list-check"));
  expect(settings.list).toEqual({ source: LIST, auto: true });
  // Another address is asked at once.
  await app.waitUntil(() => listLooks.length === 1);
  expect(listLooks).toEqual(["manual"]);
  expect(app.texts()).toContain(`${LIST}: 4 entries`);
  await app.waitUntil(() => app.shows(`Last check ${when(NOW)}.`));
  expect(app.accessibility("id:view-list")!.name).toBe("List, 4 missing");

  await app.press("id:list-auto");
  await app.waitUntil(() => !settings.list.auto);
  await app.press("id:list-check");
  await app.waitUntil(() => listLooks.length === 2);

  // An empty address: no list.
  await app.clear("id:list-source");
  await app.press("id:list-save");
  await app.waitUntil(() => !app.shows("id:view-list"));
  expect(settings.list.source).toBe("");
});

test("makes a list from this machine, and leaves a file that is there", async () => {
  const { app: opening, written } = launch();
  const app = await opening;
  await app.waitUntil(() => app.shows("Updates 3"));
  await app.press("Settings");
  const made = 'format = 1\ntools = ["node", "pnpm", "ripgrep", "uv"]\n';
  await app.press("id:list-copy");
  await app.waitUntil(() => app.shows("id:list-made"));
  expect(app.clipboard()).toBe(made);
  expect(app.accessibility("id:list-made")!.name).toBe("The list is on the clipboard.");
  await app.type("id:list-file", "~/tools.toml");
  await app.press("id:list-write");
  await app.waitUntil(() => app.shows("Saved: ~/tools.toml"));
  expect(written).toEqual([{ path: "~/tools.toml", text: made }]);
  await app.press("id:list-write");
  await app.waitUntil(() => app.shows("There is a file at this path, and Toolup leaves it as it is. Pick another name."));
});

test("the list in Chinese", async () => {
  const { app: opening } = launch({ locale: "zh-CN", list: { compared: listed } });
  const app = await opening;
  await app.waitUntil(() => app.shows("id:view-list"));
  await app.press("id:view-list");
  await app.waitUntil(() => app.accessibility("id:list-missing")?.name === "缺少 4");
  expect(app.accessibility("id:view-list")!.name).toBe("清单，缺少 4");
  expect(app.accessibility("id:list-extra")!.name).toBe("清单外 3");
  expect(app.accessibility("id:install-missing")!.name).toBe("安装缺少的 2 个");
});

// machine.test.tsx has the same on a real terminal host, where Ctrl+C with no table focused quits without the app's help.
test("in a terminal Ctrl+C quits, whatever has the keyboard", async () => {
  // A table: the press gives it the keyboard, and its own Ctrl+C copies the row.
  const table = await launch({ terminal: true }).app;
  await table.waitUntil(() => table.shows("Updates 3"));
  await table.press("text:ripgrep");
  await table.keyboard.press("ctrl+c");
  expect([table.quit(), table.clipboard()]).toEqual([true, null]);

  // A question over the page, asked after a press on a row.
  const asked = await launch({ terminal: true }).app;
  await asked.waitUntil(() => asked.shows("Updates 3"));
  await asked.press("Updates 3");
  await asked.press("text:ripgrep");
  await asked.press("id:update-all");
  expect(asked.shows("id:confirm-run")).toBe(true);
  await asked.keyboard.press("ctrl+c");
  expect(asked.quit()).toBe(true);

  // The search field, with text in it.
  const searched = await launch({ terminal: true }).app;
  await searched.waitUntil(() => searched.shows("Updates 3"));
  await searched.type("text:Search by name", "rip");
  await searched.keyboard.press("ctrl+c");
  expect(searched.quit()).toBe(true);
});

test("in a window the copy keys copy the selected row, and Ctrl+C does not quit", async () => {
  const app = await launch().app;
  await app.waitUntil(() => app.shows("Updates 3"));
  await app.press("text:ripgrep");
  await app.keyboard.press("ctrl+c");
  await app.keyboard.press("cmd+c");
  expect(app.clipboard()).toContain("ripgrep");
  expect(app.quit()).toBe(false);
});

/** ripgrep and uv as tools that open: one in a terminal, one as an app. pnpm opens as nothing. */
const openable: Report = {
  ...report,
  tools: report.tools.map((tool) => {
    const opens = { ripgrep: { with: "terminal" as const }, uv: { with: "app" as const, path: "/Applications/uv.app" } }[tool.id] ?? null;
    return { ...tool, instances: tool.instances.map((found) => ({ ...found, opens })) };
  }),
};

test("a window opens a tool in a terminal or as its app, where the core says it can", async () => {
  const { app: opening, openings, started } = launch({ scan: JSON.stringify(openable), check: (json: string) => json });
  const app = await opening;
  await app.waitUntil(() => app.shows("id:rescan"));
  await app.press("text:ripgrep");
  await app.waitUntil(() => app.shows("id:open-0"));
  expect(app.shows("Open in terminal")).toBe(true);
  expect(app.accessibility("id:open-0")!.name).toBe("Open ripgrep in a terminal");
  await app.press("id:open-0");
  await app.waitUntil(() => openings.length === 1);
  await app.press("text:uv");
  await app.waitUntil(() => app.accessibility("id:open-0")?.name === "Open uv");
  await app.press("id:open-0");
  await app.waitUntil(() => openings.length === 2);
  expect(openings).toEqual([
    { tool: "ripgrep", instance: 0 },
    { tool: "uv", instance: 0 },
  ]);
  // Opening is no task, and says nothing when it worked.
  expect(started).toEqual([]);
  expect(app.shows("id:open-failure-0")).toBe(false);
  await app.press("text:pnpm");
  await app.waitUntil(() => !app.shows("id:open-0"));
});

test("a window says why a tool did not open", async () => {
  const { app: opening } = launch({ scan: JSON.stringify(openable), check: (json: string) => json, refusesToOpen: "no application" });
  const app = await opening;
  await app.waitUntil(() => app.shows("id:rescan"));
  await app.press("text:ripgrep");
  await app.waitUntil(() => app.shows("id:open-0"));
  await app.press("id:open-0");
  await app.waitUntil(() => app.shows("id:open-failure-0"));
  expect(app.texts().some((line) => line.startsWith("ripgrep did not open: ") && line.includes("no application"))).toBe(true);
});

test("the terminal app opens no tool", async () => {
  const { app: opening } = launch({ terminal: true, scan: JSON.stringify(openable), check: (json: string) => json });
  const app = await opening;
  await app.waitUntil(() => app.shows("text:ripgrep"));
  await app.press("text:ripgrep");
  await app.waitUntil(() => app.shows("id:standing-0"));
  expect(app.shows("id:open-0")).toBe(false);
});
