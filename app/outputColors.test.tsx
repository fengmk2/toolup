// How the output of a task is colored in a window: by the look of each line.
import { expect, test } from "nsh/test";
import { colorLine } from "./src/outputColors";

const inks = (line: string) => colorLine(line).map((piece) => `${piece.ink}:${piece.text}`);

test("a command Toolup ran: a grey prompt, the command in blue", () => {
  expect(inks("$ ~/.bun/bin/bun upgrade")).toEqual(["muted:$ ", "command:~/.bun/bin/bun upgrade"]);
});

test("errors and warnings color the whole line", () => {
  expect(inks("Error: No such keg: /opt/homebrew/Cellar/fd")).toEqual(["error:Error: No such keg: /opt/homebrew/Cellar/fd"]);
  expect(inks("Warning: fd 10.2.0 is already installed")).toEqual(["warning:Warning: fd 10.2.0 is already installed"]);
  expect(inks("npm ERR! code E404")).toEqual(["error:npm ERR! code E404"]);
});

test("a step's heading, versions, sizes, times, addresses and the words that say it went well", () => {
  expect(inks("==> Pouring ripgrep--15.1.0.arm64_sequoia.bottle.tar.gz")[0]).toBe("command:==>");
  expect(inks("Bun v1.5.0 is out! You're on v1.3.12")).toEqual(["plain:Bun ", "number:v1.5.0", "plain: is out! You're on ", "number:v1.3.12"]);
  expect(inks("Downloading [5.42MiB/64.73MiB]")).toEqual(["command:Downloading", "plain: [", "number:5.42MiB", "plain:/", "number:64.73MiB", "plain:]"]);
  expect(inks("[3.34s] Upgraded.")).toEqual(["number:[3.34s]", "plain: ", "success:Upgraded", "plain:."]);
  expect(inks("    https://bun.com/blog/release-notes/bun-v1.5.0")).toEqual(["plain:    ", "link:https://bun.com/blog/release-notes/bun-v1.5.0"]);
});

test("the pieces of a line join to the line", () => {
  for (const line of ["Fetching version tags [4135]", "🍺  /opt/homebrew/Cellar/fd/10.2.0: 14 files, 2.9MB", "plain text"]) {
    expect(colorLine(line).map((piece) => piece.text).join("")).toBe(line);
  }
});
