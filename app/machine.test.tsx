// The app with the real core, scanning the machine the test runs on. It runs headless with the
// other tests, and on a platform's host: `nsh test machine.test.tsx --target tui`.
import { expect, open, test } from "nsh/test";

test("scans this machine and shows where a tool is installed", async () => {
  const app = await open("./App.tsx", { locale: "en-US", width: 1100, height: 640 });
  await app.waitUntil(() => !app.texts().includes("Scanning this machine…"), { timeout: 30000 });
  expect(app.texts().some((text) => text.includes("installations, scanned in"))).toBe(true);

  // cargo built this test, and rustup installed cargo.
  await app.press("text:rustup");
  // The inspector: the tool's page, and where its installation stands.
  const texts = app.texts();
  expect(texts).toContain("Homepage");
  expect(texts.some((text) => text.includes("on PATH"))).toBe(true);
});

test("shows the settings of this machine, and changes none", async () => {
  const app = await open("./App.tsx", { locale: "en-US", width: 1100, height: 760 });
  await app.press("Settings");
  await app.waitUntil(() => app.shows("id:mirrors-on"), { timeout: 30000 });
  const texts = app.texts();
  // The four registries of the preset, from the core.
  for (const mirror of ["npm: https://registry.npmmirror.com", "Homebrew: https://mirrors.tuna", "cargo: https://rsproxy.cn/index", "uv: https://pypi.tuna"]) {
    expect(texts.some((text) => text.startsWith(mirror))).toBe(true);
  }
  expect(texts.some((text) => text.startsWith("These settings are in "))).toBe(true);
  expect(texts.some((text) => text.startsWith("PATH has ") || text.startsWith("PATH does not have ") || text.includes("has the line that puts"))).toBe(true);
  // The catalog is on npm, and this build asks for it at start. The look may still run, may have
  // failed without a network, or may have brought the published catalog. A build from a source
  // without its history does not know when its catalog last changed.
  expect(texts.some((text) => /^The catalog (of \d{4}-\d\d-\d\d \d\d:\d\d, )?(built into this app|from \S+)\.$/.test(text))).toBe(true);
  expect(app.shows("id:catalog-auto")).toBe(true);
  expect(texts.some((text) => text.startsWith("Toolup takes a catalog only when it is newer than the one it has"))).toBe(true);
});

test("shows what the scan found wrong with the installations of this machine", async () => {
  const app = await open("./App.tsx", { locale: "en-US", width: 1100, height: 760 });
  await app.waitUntil(() => !app.texts().includes("Scanning this machine…"), { timeout: 30000 });
  await app.press("id:view-diagnostics");
  // Either the findings with their hint, or the line that says there is none.
  const none = "No finding: no tool is installed more than once.";
  const some = "From the last scan. Select a row for the installations and what Toolup can do with each.";
  await app.waitUntil(() => app.shows(none) || app.shows(some));
  expect(app.shows("id:findings")).toBe(true);
});
