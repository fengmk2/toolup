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
