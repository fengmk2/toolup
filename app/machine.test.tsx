// The app with the real core, scanning the machine the test runs on. It runs headless with the
// other tests, and on a platform's host: `nsh test machine.test.tsx --target tui`.
import { expect, open, test, type App } from "nsh/test";

// The scan ended: a window shows its figures on cards, a terminal on the line under the title.
const scanned = (app: App) =>
  app.shows("id:stat-installations") || app.texts().some((text) => text.includes("installations, scanned in"));

test("scans this machine and shows where a tool is installed", async () => {
  const app = await open("./App.tsx", { locale: "en-US", width: 1100, height: 640 });
  await app.waitUntil(() => scanned(app), { timeout: 30000 });

  // cargo built this test, and rustup installed cargo.
  await app.press("text:rustup");
  // The inspector: the tool's page, an icon in a window and a link's text in a terminal, and where
  // its installation stands.
  const texts = app.texts();
  expect(app.shows("id:homepage") || texts.includes("Homepage")).toBe(true);
  expect(texts.some((text) => text.includes("on PATH"))).toBe(true);
});

test("shows the settings of this machine, and changes none", async () => {
  const app = await open("./App.tsx", { locale: "en-US", width: 1100, height: 760 });
  await app.press("Settings");
  await app.waitUntil(() => app.shows("id:mirrors-on"), { timeout: 30000 });
  const texts = app.texts();
  // The four registries of the preset, from the core. A window shows a registry's source and
  // address apart, a terminal on one line.
  const registries = [
    ["npm", "https://registry.npmmirror.com"],
    ["Homebrew", "https://mirrors.tuna"],
    ["cargo", "https://rsproxy.cn/index"],
    ["uv", "https://pypi.tuna"],
  ];
  for (const [source, address] of registries) {
    const apart = texts.includes(source) && texts.some((text) => text.startsWith(address));
    expect(apart || texts.some((text) => text.startsWith(`${source}: ${address}`))).toBe(true);
  }
  expect(texts.some((text) => text.startsWith("These settings are in "))).toBe(true);
  expect(texts.some((text) => text.startsWith("PATH has ") || text.startsWith("PATH does not have ") || text.includes("has the line that puts"))).toBe(true);
  // The catalog is on npm, and this build asks for it at start. The look may still run, may have
  // failed without a network, or may have brought the published catalog. A build from a source
  // without its history does not know when its catalog last changed.
  expect(texts.some((text) => /^The catalog (of \d{4}-\d\d-\d\d \d\d:\d\d, )?(built into this app|from \S+)\.$/.test(text))).toBe(true);
  expect(app.shows("id:catalog-auto")).toBe(true);
  // A terminal explains how Toolup takes a catalog, where a window has a switch and leaves it out.
  const why = texts.some((text) => text.startsWith("Toolup takes a catalog only when it is newer than the one it has"));
  expect(why).toBe(app.accessibility("id:catalog-auto")!.role !== "switch");
});

test("shows what the scan found wrong with the installations of this machine", async () => {
  const app = await open("./App.tsx", { locale: "en-US", width: 1100, height: 760 });
  await app.waitUntil(() => scanned(app), { timeout: 30000 });
  await app.press("id:view-diagnostics");
  await app.waitUntil(() => app.shows("id:findings"));
  // Either rows of findings or the line that says there is none. A terminal also has a hint above
  // the rows, which a window leaves out.
  const none = "No finding: no tool is installed more than once.";
  const findings = app.accessibility("id:findings")!.children.length;
  expect(app.shows(none) || findings > 1).toBe(true);
});

test("in a terminal, Ctrl+C quits after a row is selected", async () => {
  const app = await open("./App.tsx", { locale: "en-US", width: 1100, height: 640 });
  await app.waitUntil(() => scanned(app), { timeout: 30000 });
  // In a window the keys that copy stay the table's: App.test.tsx.
  if (app.shows("id:stat-installations")) return;
  await app.press("text:rustup");
  // The app takes its host with it: the press or the next look at the screen fails.
  const running = async () => {
    await app.keyboard.press("ctrl+c");
    for (let looks = 0; looks < 20; looks++) {
      await app.wait(100);
      app.texts();
    }
  };
  await expect(running()).rejects.toThrow(/host/);
});
