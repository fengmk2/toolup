// The colors of a task's output in a window, as a terminal gives them. The commands run through
// pipes, so they print no colors of their own: the app finds what a terminal would color by the
// look of each line. `muted` is the prompt and a line the app adds; the rest are the theme's
// `term-*` colors.

export type Ink = "plain" | "muted" | "command" | "success" | "warning" | "error" | "link" | "number";
export type Piece = { text: string; ink: Ink };

// A whole line in one color, by how it starts.
const ERROR_LINE = /^\s*(error\b|error:|fatal\b|fatal:|npm err!|err!|✗|×)/i;
const WARNING_LINE = /^\s*(warning\b|warning:|warn\b|warn:|⚠)/i;
// A heading a package manager prints before a step: Homebrew's `==>`, Cargo's verbs.
const HEADING = /^(\s*)(==>|-->|::|\*\*\*|(?:Compiling|Downloading|Downloaded|Installing|Installed|Updating|Fetching|Finished|Resolved|Prepared|Uninstalled|Building)\b)/;
// Inside a line: an address, a word that says it went well, a version, a size or a time.
const INLINE = new RegExp(
  [
    String.raw`(?<link>https?:\/\/[^\s)\]>"']+)`,
    String.raw`(?<success>\b(?:Upgraded|Succeeded|Successfully|successfully|Installed|installed|Done|done|Success|success|up to date|up-to-date)\b|✓|✔|🍺)`,
    String.raw`(?<number>\bv?\d+(?:\.\d+)+(?:[-+][\w.]+)?\b|\b\d+(?:\.\d+)?\s?(?:B|KiB|MiB|GiB|KB|MB|GB|kB|ms|s)\b|\[\d+(?:\.\d+)?s\])`,
  ].join("|"),
  "g",
);

function inline(text: string, rest: Ink): Piece[] {
  const pieces: Piece[] = [];
  let at = 0;
  for (const found of text.matchAll(INLINE)) {
    const start = found.index ?? 0;
    if (start > at) pieces.push({ text: text.slice(at, start), ink: rest });
    const groups = found.groups ?? {};
    const ink: Ink = groups.link ? "link" : groups.success ? "success" : "number";
    pieces.push({ text: found[0], ink });
    at = start + found[0].length;
  }
  if (at < text.length) pieces.push({ text: text.slice(at), ink: rest });
  return pieces;
}

/** One line of output, in pieces of one color each; joined, they are the line. */
export function colorLine(line: string): Piece[] {
  if (line.startsWith("$ ")) return [{ text: "$ ", ink: "muted" }, { text: line.slice(2), ink: "command" }];
  if (ERROR_LINE.test(line)) return [{ text: line, ink: "error" }];
  if (WARNING_LINE.test(line)) return [{ text: line, ink: "warning" }];
  const heading = HEADING.exec(line);
  if (heading) {
    const lead = heading[1] + heading[2];
    return [...(heading[1] ? [{ text: heading[1], ink: "plain" as Ink }] : []), { text: heading[2], ink: "command" }, ...inline(line.slice(lead.length), "plain")];
  }
  return inline(line, "plain");
}
