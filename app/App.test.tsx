// `nsh test` runs the app headless. The scan is replaced with a fixed report, so these tests do
// not depend on what this machine has installed. Stand-ins work in headless runs only:
// `machine.test.tsx` is the file to run on a platform (`--target`).
import { expect, open, test } from "nsh/test";
import type { Report, Tool } from "./src/core";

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

const instance = { manager: null, package: null, active: true };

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
          standing: "other-source",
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

type Stub = string | (() => string);

function launch(locale = "en-US", scan: Stub = JSON.stringify(report)) {
  return open("./App.tsx", {
    locale,
    width: 1100,
    height: 640,
    modules: { "toolup-native": { "Toolup.catalog": JSON.stringify(catalog), "Toolup.scan": scan } },
  });
}

test("lists one row per tool, with the installation PATH resolves to", async () => {
  const app = await launch();
  const texts = app.texts();
  expect(texts).toContain("3 tools, 4 installations, scanned in 0.7 s");
  const rows = app.accessibility("id:tools")!.children!.map((row) => row.name);
  expect(rows).toContain("Node.js 26.15.0 vp Read-only, +1 more ~/.local/share/vite-plus/bin/node");
  expect(rows).toContain("ripgrep 15.1.0 Homebrew  /opt/homebrew/bin/rg");
  expect(rows).toContain("uv 0.9.8 Homebrew Other source /opt/homebrew/bin/uv");
});

test("narrows the table by view and by name", async () => {
  const app = await launch();
  await app.press("Other source 1");
  expect(app.shows("text:uv")).toBe(true);
  expect(app.shows("text:ripgrep")).toBe(false);

  await app.press("Several installations 1");
  expect(app.shows("text:Node.js")).toBe(true);
  expect(app.shows("text:uv")).toBe(false);

  await app.press("All 3");
  await app.type("text:Search by name", "RIP");
  expect(app.shows("text:ripgrep")).toBe(true);
  expect(app.shows("text:Node.js")).toBe(false);
  await app.clear("text:RIP");
  await app.type("text:Search by name", "nothing-like-this");
  expect(app.texts()).toContain("No tools match.");
});

test("lists what package managers installed outside the catalog", async () => {
  const app = await launch();
  await app.press("Outside the catalog 2");
  const texts = app.texts();
  expect(texts).toContain("wget");
  expect(texts).toContain("cargo-deny");
  expect(texts).toContain("0.19.0");
  expect(app.shows("text:ripgrep")).toBe(false);
});

test("shows every installation of the selected tool and the catalog's install method", async () => {
  const app = await launch();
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
  const app = await launch("zh-Hans-CN");
  const texts = app.texts();
  expect(texts).toContain("已安装");
  expect(texts).toContain("3 个工具，4 个安装实例，扫描用时 0.7 秒");
  expect(texts).toContain("非推荐渠道 1");
  await app.press("text:0.9.8");
  expect(app.texts()).toContain("Toolup 在本平台的装法：官方脚本");
  expect(app.texts()).toContain("官方文档把这个脚本列在第一位。");
});

test("says so when the scan fails", async () => {
  const app = await launch("en-US", () => {
    throw new Error("no PATH");
  });
  expect(app.texts().some((text) => text.startsWith("The scan failed:") && text.includes("no PATH"))).toBe(true);
});
