// Texts and looks the pages share.
import { platform } from "nsh";
import { t } from "nsh/i18n";
import { fromOtherSource } from "./core";
import type { Finding, Instance, Source, Status, Text2, ToolReport } from "./core";

/** A text of the catalog in the language the app shows. */
export function local(text: Text2): string {
  return t("lang") === "zh" ? text.zh : text.en;
}

export function sourceName(from: { source: Source; manager?: string | null }): string {
  return from.manager ?? t(`source.${from.source}`);
}

export function note(tool: ToolReport, instance: Instance): string {
  if (fromOtherSource(tool, instance)) return t("note.other_source");
  return instance.standing === "read-only" ? t("note.read_only") : "";
}

/** What a finding says about `tool`, in one line or (`long`) as a sentence. */
export function findingText(finding: Finding, tool: ToolReport, long = false): string {
  const count = tool.instances.length;
  const active = finding.active === null ? undefined : tool.instances[finding.active];
  const newest = tool.instances[finding.newer[0] ?? -1];
  const running = { version: active?.version ?? "?", source: active ? sourceName(active) : "" };
  if (!active) return t(long ? "diagnostics.explain_none" : "diagnostics.row_none", { tool: tool.name, count });
  if (finding.kind === "shadowed" && newest) {
    const newer = { newer: newest.version ?? "?", newer_source: sourceName(newest) };
    return t(long ? "diagnostics.explain_shadowed" : "diagnostics.row_shadowed", { bin: active.bin, ...running, ...newer });
  }
  return t(long ? "diagnostics.explain_duplicate" : "diagnostics.row_duplicate", { tool: tool.name, bin: active.bin, count, ...running });
}

/** `path` with the home directory written as `~`. */
export function short(path: string, home: string): string {
  const inside = home !== "" && path.startsWith(home) && /^[\\/]/.test(path.slice(home.length));
  return inside ? `~${path.slice(home.length)}` : path;
}

/** Every mention of the home directory in `line` written as `~`. */
export function shortLine(line: string, home: string): string {
  return home === "" ? line : line.split(home).join("~");
}

export function statusName(status: Status): string {
  return t(`status.${status}`);
}

/** A moment (seconds since 1970) as the date and the time of day here: `2026-12-10 14:03`. */
export function when(seconds: number): string {
  const date = new Date(seconds * 1000);
  const two = (value: number) => String(value).padStart(2, "0");
  return `${date.getFullYear()}-${two(date.getMonth() + 1)}-${two(date.getDate())} ${two(date.getHours())}:${two(date.getMinutes())}`;
}

export function matches(name: string, query: string): boolean {
  return name.toLowerCase().includes(query.trim().toLowerCase());
}

const terminal = platform.idiom === "terminal";

// A table's texts take the theme's colors: its own default is dark text, on any background. In a
// window a row's texts stand clear of the edge of its selection.
export const tableClasses = {
  root: "bg-background",
  header: "border-b border-border",
  headerCell: terminal ? "text-muted-foreground" : "text-muted-foreground px-3",
  cell: terminal ? "text-foreground" : "text-foreground px-3",
  rowHover: "bg-accent/50",
  rowSelected: "bg-accent",
};
/** A table that fills its place. In a window it reaches past it by a cell's padding, so that its first text is in line with the title over it. */
export const tableStyle = { flex: 1, marginHorizontal: terminal ? 0 : -12 };

/** The height of a table's rows in a window, in points. */
export const ROW = 30;

/** Literal text a user may paste into a shell: paths and commands. */
export const mono = { fontFamily: "ui-monospace, SF Mono, Menlo, Cascadia Mono, Consolas, DejaVu Sans Mono, monospace" };

export const buttonClass = "px-3 py-1 rounded-md border border-input";
// A terminal draws the text of a button in the color of the button's own background. There the
// one button of a view that does what the view is for has no background, and bold text.
/** The one button of a view that does what the view is for: on the accent in a window. */
export const primaryButtonClass = terminal ? buttonClass : "px-3 py-1 rounded-md bg-primary";
/** The text on that button. */
export const primaryTextClass = terminal ? "text-foreground" : "text-primary-foreground";
/** That button while it takes no press. */
export const idleButtonClass = terminal ? buttonClass : "px-3 py-1 rounded-md bg-muted";
export const linkClass = "text-foreground underline";
export const inputClass = "px-2 py-1 rounded-md border border-input bg-card text-foreground";
