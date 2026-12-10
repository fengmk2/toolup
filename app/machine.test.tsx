// The app with the real core, scanning the machine the test runs on. It runs headless with the
// other tests, and on a platform's host: `nsh test machine.test.tsx --target tui`.
import { expect, open, test } from "nsh/test";

test("scans this machine and shows where a tool is installed", async () => {
  const app = await open("./App.tsx", { locale: "en-US", width: 1100, height: 640 });
  await app.waitUntil(() => !app.texts().includes("Scanning this machine…"), { timeout: 30000 });
  expect(app.texts().some((text) => text.includes("installations, scanned in"))).toBe(true);

  // cargo built this test, and rustup installed cargo.
  await app.press("text:rustup");
  const texts = app.texts();
  expect(texts).toContain("Installations");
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
  // The project has no root key yet: this build works with its own catalog and asks no address.
  expect(texts.some((text) => /^Version \d+, built into this app\.$/.test(text))).toBe(true);
  expect(texts).toContain("This build works with the catalog built into it: the project publishes no other yet.");
});

test("shows what the scan found wrong with the installations of this machine", async () => {
  const app = await open("./App.tsx", { locale: "en-US", width: 1100, height: 760 });
  await app.waitUntil(() => !app.texts().includes("Scanning this machine…"), { timeout: 30000 });
  const tab = app.texts().find((text) => /^Diagnostics \d+$/.test(text))!;
  await app.press(tab);
  // Either the findings with their hint, or the line that says there is none.
  const hint = tab === "Diagnostics 0" ? "No finding: no tool is installed more than once." : "From the last scan. Select a row for the installations and what Toolup can do with each.";
  await app.waitUntil(() => app.shows(hint));
  expect(app.shows("id:findings")).toBe(true);
});

// PROBE (temporary): what the Windows runner shows around a press of the Diagnostics tab.
const probe = (app: Awaited<ReturnType<typeof open>>, name: string, moment: string) => {
  const texts = app.texts();
  const about = (selector: string) => {
    try {
      return JSON.stringify(app.accessibility(selector));
    } catch (error) {
      return `threw ${String(error).slice(0, 60)}`;
    }
  };
  const tab = texts.find((text) => /^Diagnostics \d+$/.test(text));
  console.log(
    `PROBE ${name} ${moment}: summary=${JSON.stringify(texts[1])} tab=${JSON.stringify(tab)} findings=${app.shows("id:findings")} tools=${app.shows("id:tools")} rescan=${app.enabled("id:rescan")} tabInfo=${tab ? about(`text:${tab}`).slice(0, 400) : "none"}`,
  );
};

for (const [name, settle] of [
  ["A-right-after-the-scan", 0],
  ["B-after-the-update-check", -1],
  ["C-one-second-later", 1000],
  ["D-pressed-twice", -2],
] as const) {
  test(`PROBE ${name}`, async () => {
    const app = await open("./App.tsx", { locale: "en-US", width: 1100, height: 760 });
    probe(app, name, "at open");
    await app.waitUntil(() => !app.texts().includes("Scanning this machine…"), { timeout: 30000 });
    probe(app, name, "scan over");
    if (settle === -1) await app.waitUntil(() => app.texts().some((text) => /installations, scanned in [\d.]+ s$/.test(text)), { timeout: 30000 });
    if (settle > 0) await app.wait(settle);
    const tab = app.texts().find((text) => /^Diagnostics \d+$/.test(text))!;
    probe(app, name, "before the press");
    await app.press(tab);
    probe(app, name, "after the press");
    if (settle === -2 && !app.shows("id:findings")) {
      await app.press(app.texts().find((text) => /^Diagnostics \d+$/.test(text))!);
      probe(app, name, "after the second press");
    }
    await app.wait(500);
    probe(app, name, "half a second later");
    await app.wait(3000);
    probe(app, name, "three seconds later");
    expect(app.shows("id:findings")).toBe(true);
  });
}
