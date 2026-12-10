// `nsh test` runs the app headless. Stand-ins take the place of the core: the scan is a fixed
// report, the update check a fixed answer, a task "runs" by adding its events to a list, and the
// history and the rules about updates live in the test. So these tests do not depend on what
// this machine has installed, and they change nothing on it.
// Stand-ins work in headless runs only: `machine.test.tsx` is the file to run on a platform
// (`--target`).
import { expect, open, test } from "nsh/test";
import type { Past, PathLine, Plan, Report, Request, Rule, Status, Step, TaskEvent, Tool } from "./src/core";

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

const instance = { manager: null, package: null, active: true, on_path: true };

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
  others: [
    { source: "homebrew", name: "wget", version: "1.25.0", bins: ["wget"] },
    { source: "cargo", name: "cargo-deny", version: "0.19.0", bins: ["cargo-deny"] },
  ],
};

/** The report after the update check: ripgrep, uv and pnpm have a newer version. */
function checked(from: Report): Report {
  const latest: Record<string, string> = { ripgrep: "16.0.0", uv: "0.13.13", pnpm: "12.28.0", "node@24": "24.13.0" };
  return {
    ...from,
    checked: true,
    problems: [],
    tools: from.tools.map((tool) => ({
      ...tool,
      instances: tool.instances.map((found) => {
        const newest = found.source === "manager" ? undefined : latest[found.package ?? tool.id];
        return { ...found, latest: newest ?? null, outdated: newest !== undefined && newest !== found.version };
      }),
    })),
  };
}

/** The core's planner, as far as these tests go. */
function plan(reportJson: string, requestJson: string): string {
  const from: Report = JSON.parse(reportJson);
  const request: Request = JSON.parse(requestJson);
  const run = (program: string, ...args: string[]): Step => ({ kind: "run", program, args });
  const line = (step: Step) => {
    if (step.kind === "verify") return "check the new installation";
    if (step.kind === "direct") return `https://github.com/${step.repo}/releases/download/${step.tag}/${step.asset}`;
    if (step.kind === "path") return `${step.line} >> ${step.file}`;
    return step.kind === "run" ? [step.program, ...step.args].join(" ") : step.path;
  };
  const planned = (source: string, steps: Step[], also_deletes: string[] = [], replaces: object | null = null, path: PathLine | null = null) => {
    const name = catalog.find((tool) => tool.id === request.tool)?.name ?? request.tool;
    const plan = { tool: request.tool, name, action: request.action, source, steps, also_deletes, replaces, path };
    return JSON.stringify({ plan, lines: steps.map(line) });
  };
  const refused = (refusal: object) => JSON.stringify({ refusal });
  const uvScript = run("sh", "-c", "'curl -LsSf https://astral.sh/uv/install.sh | sh'");

  if (request.action === "install") {
    if (request.tool === "fd") return planned("homebrew", [run("brew", "install", "fd")]);
    if (request.tool === "bacon") return refused({ reason: "requires", tools: ["rustup"] });
    if (request.tool === "node") return refused({ reason: "no-recipe" });
    if (request.tool === "uv") return planned("script", [uvScript]);
    if (request.tool === "bat") return refused({ reason: "in-the-way", path: "/Users/dev/.local/bin/bat" });
    if (request.tool === "jq") {
      // An official binary, on a machine whose PATH does not have the bin directory. Like the
      // core: the line is added unless the request says no.
      const offer = { dir: "/Users/dev/.local/bin", file: "/Users/dev/.zshrc", line: 'export PATH="$HOME/.local/bin:$PATH"', add: request.path ?? true };
      const links = [{ at: "/Users/dev/.local/bin/jq", file: "jq" }];
      const download: Step = { kind: "direct", repo: "jqlang/jq", tag: "jq-{version}", asset: "jq-macos-arm64", checksum: "sha256sum.txt", dir: "/Users/dev/.local/share/toolup/tools/jq", links };
      const steps: Step[] = offer.add ? [download, { kind: "path", file: offer.file, line: offer.line }] : [download];
      return planned("direct", steps, [], null, offer);
    }
    return refused({ reason: "already-installed" });
  }
  const found = from.tools.find((tool) => tool.id === request.tool)?.instances[request.instance ?? -1];
  if (!found) return refused({ reason: "no-instance" });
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

/** When the stand-in says a task changed, in seconds since 1970. */
const NOW = 1796911380;
const DAY = 86400;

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

/** The app over stand-ins for the core, and what the app asked the core to do. */
function launch(options: { locale?: string; scan?: Stub; check?: Stub; slow?: boolean; lines?: number; history?: Past[]; catalog?: Tool[] } = {}) {
  const log: TaskEvent[] = [];
  const started: Request[] = [];
  const cancelled: number[] = [];
  const ruled: { tool: string; instance: number; rule: string }[] = [];
  // By the tool's id and the installation's place in the report.
  const rules = new Map<string, Rule>();
  let scans = 0;
  // Like the core: an installation has its rule while the rule is in force.
  const withRules = (from: Report): Report => ({
    ...from,
    tools: from.tools.map((tool) => ({
      ...tool,
      instances: tool.instances.map((found, index) => {
        const rule = rules.get(`${tool.id}:${index}`);
        const inForce = rule?.kind === "pin" ? found.version === rule.version : found.outdated && found.latest === rule?.version;
        return { ...found, rule: rule && inForce ? rule : null };
      }),
    })),
  });
  const core = {
    "Toolup.catalog": JSON.stringify(options.catalog ?? catalog),
    "Toolup.scan":
      options.scan ??
      (() => {
        scans += 1;
        return JSON.stringify(withRules(report));
      }),
    "Toolup.check": options.check ?? ((json: string) => JSON.stringify(withRules(checked(JSON.parse(json))))),
    "Toolup.plan": plan,
    "Toolup.history": JSON.stringify(options.history ?? []),
    // The request of a plan: the stand-in's plans work on the first installation from their source.
    "Toolup.again": (reportJson: string, planJson: string) => {
      const from: Report = JSON.parse(reportJson);
      const old: Plan = JSON.parse(planJson);
      const instances = from.tools.find((tool) => tool.id === old.tool)?.instances ?? [];
      const index = instances.findIndex((found) => found.source === (old.replaces?.source ?? old.source));
      if (old.action !== "install" && index < 0) return JSON.stringify({ refusal: { reason: "no-instance" } });
      const request: Request = old.action === "install" ? { action: "install", tool: old.tool } : { action: old.action, tool: old.tool, instance: index };
      return JSON.stringify({ request, ...JSON.parse(plan(reportJson, JSON.stringify(request))) });
    },
    "Toolup.rule": (reportJson: string, requestJson: string) => {
      const from: Report = JSON.parse(reportJson);
      const request: { tool: string; instance: number; rule: "pin" | "skip" | "clear" } = JSON.parse(requestJson);
      ruled.push(request);
      const found = from.tools.find((tool) => tool.id === request.tool)!.instances[request.instance];
      const key = `${request.tool}:${request.instance}`;
      if (request.rule === "clear") rules.delete(key);
      else rules.set(key, { kind: request.rule, version: (request.rule === "pin" ? found.version : found.latest)! });
      return JSON.stringify({ report: withRules(from) });
    },
    "Toolup.start": (reportJson: string, requestJson: string) => {
      const answer = JSON.parse(plan(reportJson, requestJson));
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
    "Toolup.cancel": (id: number) => {
      cancelled.push(id);
      log.push({ event: "status", id, status: "cancelled", message: null, at: NOW });
    },
  };
  const app = open("./App.tsx", { locale: options.locale ?? "en-US", width: 1280, height: 720, modules: { "toolup-native": core } });
  return { app, started, cancelled, ruled, scans: () => scans };
}

type App = Awaited<ReturnType<typeof launch>["app"]>;

/** The rows of a table, each as its cells joined by a space. The header comes last, and is left out. */
function rows(app: App, table: string): string[] {
  return app.accessibility(`id:${table}`)!.children!.map((row) => row.name ?? "").slice(0, -1);
}

test("lists one row per tool, with the installation PATH resolves to", async () => {
  const app = await launch().app;
  await app.waitUntil(() => app.shows("Updates 3"));
  expect(app.texts()).toContain("4 tools, 5 installations, scanned in 0.7 s");
  const table = rows(app, "tools");
  expect(table).toContain("Node.js 26.15.0  vp Read-only, +1 more ~/.local/share/vite-plus/bin/node");
  expect(table).toContain("pnpm 10.27.0 12.28.0 Official script  ~/Library/pnpm/pnpm");
  expect(table).toContain("ripgrep 15.1.0 16.0.0 Homebrew  /opt/homebrew/bin/rg");
  expect(table).toContain("uv 0.9.8 0.13.13 Homebrew Other source /opt/homebrew/bin/uv");
});

test("narrows the table by view and by name", async () => {
  const app = await launch().app;
  await app.press("Other source 1");
  expect(app.shows("text:uv")).toBe(true);
  expect(app.shows("text:ripgrep")).toBe(false);

  await app.press("Several installations 1");
  expect(app.shows("text:Node.js")).toBe(true);
  expect(app.shows("text:uv")).toBe(false);

  await app.press("Installed 4");
  await app.type("text:Search by name", "RIP");
  expect(app.shows("text:ripgrep")).toBe(true);
  expect(app.shows("text:Node.js")).toBe(false);
  await app.clear("text:RIP");
  await app.type("text:Search by name", "nothing-like-this");
  expect(app.texts()).toContain("No tools match.");
});

test("lists what package managers installed outside the catalog", async () => {
  const app = await launch().app;
  await app.press("Outside the catalog 2");
  const texts = app.texts();
  expect(texts).toContain("wget");
  expect(texts).toContain("cargo-deny");
  expect(texts).toContain("0.19.0");
  expect(app.shows("text:ripgrep")).toBe(false);
});

test("shows every installation of the selected tool and the catalog's install method", async () => {
  const app = await launch().app;
  await app.press("text:Node.js");
  let texts = app.texts();
  expect(texts).toContain("A JavaScript runtime.");
  expect(texts).toContain("26.15.0  ·  vp  ·  on PATH  ·  Read-only");
  // No "Other source" mark: the catalog has no install method for Node.js to differ from.
  expect(texts).toContain("24.13.0  ·  Homebrew  ·  not on PATH");
  expect(texts).toContain("node@24");
  expect(texts).toContain("Toolup has no install method for this tool on this platform yet.");

  await app.press("text:0.9.8");
  texts = app.texts();
  expect(texts).toContain("0.9.8  ·  Homebrew  ·  on PATH  ·  Other source");
  expect(texts).toContain("Toolup's install method here: Official script");
  expect(texts).toContain("The official documentation lists this script first.");
});

test("shows Chinese to a user whose language is Chinese", async () => {
  const app = await launch({ locale: "zh-Hans-CN" }).app;
  await app.waitUntil(() => app.shows("可更新 3"));
  const texts = app.texts();
  expect(texts).toContain("已安装 4");
  expect(texts).toContain("4 个工具，5 个安装实例，扫描用时 0.7 秒");
  expect(texts).toContain("非推荐渠道 1");
  expect(texts).toContain("最新版本");
  await app.press("text:0.9.8");
  expect(app.texts()).toContain("Toolup 在本平台的装法：官方脚本");
  expect(app.texts()).toContain("官方文档把这个脚本列在第一位。");
  await app.waitUntil(() => app.shows("更新到 0.13.13"));
  await app.press("更新到 0.13.13");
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

test("the Updates view lists what each source has newer, and says what it could not check", async () => {
  const app = await launch().app;
  await app.press("Updates 3");
  expect(rows(app, "tools")).toEqual([
    "pnpm 10.27.0 12.28.0 Official script  ~/Library/pnpm/pnpm",
    "ripgrep 15.1.0 16.0.0 Homebrew  /opt/homebrew/bin/rg",
    "uv 0.9.8 0.13.13 Homebrew Other source /opt/homebrew/bin/uv",
  ]);

  const failing = await launch({
    check: (json: string) => JSON.stringify({ ...JSON.parse(json), checked: true, problems: ["Homebrew: the `brew` command was not found"] }),
  }).app;
  await failing.press("Updates 0");
  expect(failing.texts()).toContain("Could not check: Homebrew: the `brew` command was not found");
  // The scan's own result stays on screen.
  expect(failing.texts()).toContain("4 tools, 5 installations, scanned in 0.7 s");
});

test("offers the actions the core plans, per installation", async () => {
  const app = await launch().app;
  await app.press("text:ripgrep");
  await app.waitUntil(() => app.shows("Update to 16.0.0"));
  expect(app.shows("Uninstall")).toBe(true);

  // A version manager's node: nothing to press. Homebrew's node@24 is current: uninstall only.
  await app.press("text:Node.js");
  await app.waitUntil(() => app.shows("id:uninstall-1"));
  expect(app.shows("id:uninstall-0")).toBe(false);
  expect(app.shows("id:update-0")).toBe(false);
  expect(app.shows("id:update-1")).toBe(false);

  // uv is installed from another source. It updates and uninstalls through that source, and a
  // switch to the catalog's own method is one press away. A switch takes the old installation
  // away, so there is no plain install beside it.
  await app.press("text:0.9.8");
  await app.waitUntil(() => app.shows("Switch to the recommended method"));
  expect(app.shows("Update to 0.13.13")).toBe(true);
  expect(app.shows("id:uninstall-0")).toBe(true);
  expect(app.shows("Install this way")).toBe(false);
});

test("asks with the exact commands before a task starts, then shows the task", async () => {
  const { app: opening, started, scans } = launch();
  const app = await opening;
  await app.press("text:ripgrep");
  await app.waitUntil(() => app.shows("Update to 16.0.0"));

  await app.press("Update to 16.0.0");
  let texts = app.texts();
  expect(texts).toContain("Update ripgrep?");
  expect(texts).toContain("Toolup will run these commands, one source after another:");
  expect(texts).toContain("$ brew upgrade ripgrep");
  await app.press("Cancel");
  expect(app.shows("Update ripgrep?")).toBe(false);
  expect(started).toEqual([]);

  await app.press("Update to 16.0.0");
  await app.press("Run");
  await app.waitUntil(() => app.shows("Update ripgrep: Succeeded"));
  expect(started).toEqual([{ action: "update", tool: "ripgrep", instance: 0 }]);
  expect(rows(app, "tasks")).toEqual([`ripgrep Update Homebrew Succeeded ${when(NOW)}`]);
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
  await app.waitUntil(() => rows(app, "tasks").length === 3);
  expect(started.map((request) => request.tool)).toEqual(["pnpm", "ripgrep", "uv"]);
});

test("uninstalling names the paths it deletes", async () => {
  const { app: opening, started } = launch();
  const app = await opening;
  await app.press("text:pnpm");
  await app.waitUntil(() => app.shows("Uninstall"));
  await app.press("Uninstall");
  const texts = app.texts();
  expect(texts).toContain("Uninstall pnpm?");
  expect(texts).toContain("Toolup will run these commands and delete these paths:");
  expect(texts).toContain("$ ~/Library/pnpm/pnpm self-uninstall");
  expect(texts).toContain("delete ~/Library/pnpm");
  expect(texts).toContain("this command also deletes ~/.cache/pnpm");
  await app.press("Run");
  await app.waitUntil(() => app.shows("Uninstall pnpm: Succeeded"));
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
  await app.waitUntil(() => app.shows("Install fd: Succeeded"));
  expect(started).toEqual([{ action: "install", tool: "fd" }]);
});

test("cancels a running task", async () => {
  const { app: opening, cancelled } = launch({ slow: true });
  const app = await opening;
  await app.press("text:ripgrep");
  await app.waitUntil(() => app.shows("Update to 16.0.0"));
  await app.press("Update to 16.0.0");
  await app.press("Run");
  await app.waitUntil(() => app.shows("Update ripgrep: Running"));
  expect(app.shows("Tasks 1")).toBe(true);

  await app.press("Cancel task");
  await app.waitUntil(() => app.shows("Update ripgrep: Cancelled"));
  expect(cancelled).toEqual([1]);
  expect(app.shows("Cancel task")).toBe(false);
  expect(app.shows("Tasks 1")).toBe(false);
});

test("the output of a task stays at its end when the task is over", async () => {
  const app = await launch({ lines: 200 }).app;
  await app.press("text:ripgrep");
  await app.waitUntil(() => app.shows("Update to 16.0.0"));
  await app.press("Update to 16.0.0");
  await app.press("Run");
  // The end of the output is inside the window: the text is far taller than the panel.
  const end = () => {
    const output = app.layout("id:task-output")!;
    expect(output.height).toBeGreaterThan(720);
    return output.y + output.height;
  };
  await app.waitUntil(() => app.shows("Update ripgrep: Succeeded"));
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
  expect(rows(app, "tools")[0]).toBe("bacon 3.20.1 Held cargo  ~/.cargo/bin/bacon");
  await app.press("Updates 3");
  expect(rows(app, "tools").map((row) => row.split(" ")[0])).toEqual(["pnpm", "ripgrep", "uv"]);
});

test("a switch to the recommended method says what it installs, what it uninstalls and what stays", async () => {
  const { app: opening, started } = launch();
  const app = await opening;
  await app.press("text:0.9.8");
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
  await app.waitUntil(() => app.shows("Switch uv: Succeeded"));
  expect(started).toEqual([{ action: "migrate", tool: "uv", instance: 0 }]);
  expect(rows(app, "tasks")).toEqual([`uv Switch Official script Succeeded ${when(NOW)}`]);
});

test("a switch names the installation Toolup cannot remove", async () => {
  // uv from nobody knows where: Toolup installs its own and leaves this one to the user.
  const unknown = report.tools.map((tool) =>
    tool.id !== "uv"
      ? tool
      : { ...tool, instances: [{ ...tool.instances[0], source: "unknown" as const, package: null, path: "/Users/dev/tools/uv", standing: "read-only" as const }] },
  );
  const app = await launch({ scan: () => JSON.stringify({ ...report, tools: unknown }), locale: "zh-CN" }).app;
  await app.press("text:0.9.8");
  await app.waitUntil(() => app.shows("id:migrate-0"));
  expect(app.shows("id:uninstall-0")).toBe(false);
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
  expect(rows(app, "tasks")).toEqual(before);
  // The newest task shows: the end of what it printed, and the file with all of it.
  let texts = app.texts();
  expect(texts).toContain("Update uv: Succeeded");
  expect(texts).toContain("All of the output: ~/.local/share/toolup/history/3.json");
  expect(app.accessibility("id:task-output")!.name).toBe(
    "(120 earlier lines are not shown)\n$ brew upgrade uv\n==> Upgrading uv into ~/Library/Caches",
  );
  // A task that succeeded has nothing to run once more.
  expect(app.shows("id:task-retry")).toBe(false);

  await app.press("text:ripgrep");
  await app.waitUntil(() => app.shows("id:task-retry"));
  texts = app.texts();
  expect(texts).toContain("Update ripgrep: Failed");
  expect(texts).toContain("`brew upgrade ripgrep` ended with exit status: 1");

  // Once more goes through the same question as the first time.
  await app.press("id:task-retry");
  await app.waitUntil(() => app.shows("id:confirm-run"));
  texts = app.texts();
  expect(texts).toContain("Update ripgrep?");
  expect(texts).toContain("$ brew upgrade ripgrep");
  expect(started).toEqual([]);
  await app.press("id:confirm-run");
  await app.waitUntil(() => app.shows("Update ripgrep: Succeeded"));
  expect(started).toEqual([{ action: "update", tool: "ripgrep", instance: 0 }]);
  // The new task answers the failure, which goes back to its place in time.
  expect(rows(app, "tasks")).toEqual([`ripgrep Update Homebrew Succeeded ${when(NOW)}`, before[1], before[0], before[2]]);
});

test("the detail of a tool lists its latest tasks, and one opens in the Tasks view", async () => {
  const more = [past(0, "uv", "succeeded", NOW - 5 * DAY), past(9, "uv", "cancelled", NOW - 4 * DAY), ...earlier];
  const app = await launch({ history: more }).app;
  await app.press("text:0.9.8");
  await app.waitUntil(() => app.shows("id:recent-0"));
  const texts = app.texts();
  const from = texts.indexOf("Latest tasks");
  // The newest three of uv's four.
  expect(texts.slice(from, from + 4)).toEqual([
    "Latest tasks",
    `${when(NOW - DAY)}  ·  Update  ·  Succeeded`,
    `${when(NOW - 3 * DAY)}  ·  Update  ·  Failed`,
    `${when(NOW - 4 * DAY)}  ·  Update  ·  Cancelled`,
  ]);
  expect(app.shows("id:recent-3")).toBe(false);

  await app.press("id:recent-1");
  await app.waitUntil(() => app.shows("Update uv: Failed"));
  expect(app.texts()).toContain("All of the output: ~/.local/share/toolup/history/1.json");

  // A tool without tasks has no such list.
  const fresh = await launch().app;
  await fresh.press("text:0.9.8");
  await fresh.waitUntil(() => fresh.shows("id:uninstall-0"));
  expect(fresh.shows("Latest tasks")).toBe(false);
});

test("a skipped version and a pinned installation are not among the updates", async () => {
  const { app: opening, ruled, started } = launch();
  const app = await opening;
  await app.waitUntil(() => app.shows("Updates 3"));
  await app.press("text:ripgrep");
  await app.waitUntil(() => app.shows("id:skip-0"));
  expect(app.texts()).toContain("Skip 16.0.0");
  expect(app.texts()).toContain("Pin at 15.1.0");

  // Skip the version Homebrew offers.
  await app.press("id:skip-0");
  await app.waitUntil(() => app.shows("Updates 2"));
  expect(rows(app, "tools")).toContain("ripgrep 15.1.0 16.0.0 skipped Homebrew  /opt/homebrew/bin/rg");
  expect(app.texts()).toContain("15.1.0  ·  Homebrew  ·  on PATH  ·  skipping 16.0.0");
  expect(app.shows("id:update-0")).toBe(false);
  expect(app.shows("id:uninstall-0")).toBe(true);
  // One rule at a time: the pin comes back when the skip is gone.
  expect(app.shows("id:pin-0")).toBe(false);
  expect(app.texts()).toContain("Stop skipping 16.0.0");

  // The rule is the core's to keep: another scan has it.
  await app.press("id:rescan");
  await app.waitUntil(() => app.shows("Updates 2") && app.shows("id:unskip-0"));

  await app.press("id:unskip-0");
  await app.waitUntil(() => app.shows("Updates 3"));
  expect(app.shows("id:update-0")).toBe(true);

  // Pin it at the version it has.
  await app.press("id:pin-0");
  await app.waitUntil(() => app.shows("Updates 2"));
  expect(rows(app, "tools")).toContain("ripgrep 15.1.0 Pinned Homebrew  /opt/homebrew/bin/rg");
  expect(app.texts()).toContain("15.1.0  ·  Homebrew  ·  on PATH  ·  pinned, 16.0.0 is out");
  expect(app.shows("id:unpin-0")).toBe(true);
  expect(ruled).toEqual([
    { tool: "ripgrep", instance: 0, rule: "skip" },
    { tool: "ripgrep", instance: 0, rule: "clear" },
    { tool: "ripgrep", instance: 0, rule: "pin" },
  ]);

  // A version manager's Node.js is not Toolup's to update: no rule for it. Homebrew's is.
  await app.press("text:Node.js");
  await app.waitUntil(() => app.shows("id:pin-1"));
  expect(app.shows("id:pin-0")).toBe(false);
  expect(app.shows("id:skip-1")).toBe(false);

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
  await chinese.waitUntil(() => chinese.shows("id:skip-0"));
  expect(chinese.texts()).toContain("忽略 16.0.0");
  await chinese.press("id:pin-0");
  await chinese.waitUntil(() => chinese.shows("id:unpin-0"));
  expect(chinese.texts()).toContain("15.1.0  ·  Homebrew  ·  生效  ·  已固定，新版本 16.0.0");
  expect(chinese.texts()).toContain("取消固定");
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
  await app.waitUntil(() => app.shows("Install jq: Succeeded"));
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
