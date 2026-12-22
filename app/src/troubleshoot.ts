// The text a user copies from a failed task and pastes to a coding agent: what Toolup tried, the
// commands, the end of what they printed, the machine, the settings that change a command, and the
// installations the scan knew. It is in English, the language of the repository the agent works
// in. The home directory shows as `~`, and addresses and npm settings lose their logins.
import { appInfo, platform } from "nsh";
import { arch } from "os";
import { REPOSITORY } from "./core";
import type { Instance, Preferences, Report } from "./core";
import type { Task } from "./tasks";
import { shortLine, when } from "./text";

/** The end of the output the text carries. The history file has all of it. */
export const COPIED_LINES = 200;

/** `text` without logins: `http://user:secret@host` becomes `http://host`, `_authToken=…` loses its value. */
export function withoutLogins(text: string): string {
  return text
    .replace(/([a-z][a-z0-9+.-]*:\/\/)[^\s/@]+@/gi, "$1")
    .replace(/(_authToken|_auth|_password)(\s*=\s*)\S+/g, "$1$2<removed>");
}

function what(task: Task): string {
  const name = task.plan.name;
  return task.plan.action === "migrate" ? `switch ${name} to the catalog's install method` : `${task.plan.action} ${name}`;
}

function installation(instance: Instance, home: string): string {
  const source = instance.manager ? `${instance.source} (${instance.manager})` : instance.source;
  const parts = [source];
  if (instance.package) parts.push(`package \`${instance.package}\``);
  parts.push(instance.version ?? "version unknown");
  parts.push(instance.path ? `at ${shortLine(instance.path, home)}` : "no command on PATH");
  if (instance.real_path && instance.real_path !== instance.path) parts.push(`(links to ${shortLine(instance.real_path, home)})`);
  const notes: string[] = [instance.standing];
  if (instance.active) notes.push(`PATH resolves \`${instance.bin}\` to it`);
  return `- ${parts.join(" ")}; ${notes.join(", ")}`;
}

/** A catalog's version as its package on npm writes it: 202612110218 is `2026.1211.218`. */
export function catalogVersion(version: number): string {
  const digits = String(version);
  if (digits.length !== 12) return digits;
  return `${digits.slice(0, 4)}.${Number(digits.slice(4, 8))}.${Number(digits.slice(8))}`;
}

/** A fence longer than any run of backticks in `text`. */
function fence(text: string): string {
  const longest = Math.max(0, ...(text.match(/`+/g) ?? []).map((run) => run.length));
  return "`".repeat(Math.max(3, longest + 1));
}

/** The text to copy for `task`. `report` and `preferences` are left out when the app does not have them. */
export function troubleshooting(task: Task, home: string, report?: Report, preferences?: Preferences): string {
  const plan = task.plan;
  const clean = (text: string) => withoutLogins(shortLine(text, home));
  const out: string[] = [];

  // The id of a package the catalog does not list has its source before a colon.
  const outside = plan.tool.includes(":");
  const where = outside
    ? "the catalog does not list this package, crates/toolup-core/src/outside.rs finds it"
    : `the recipe is catalog/tools/${plan.tool}.toml`;
  out.push(
    `Toolup could not ${what(task)}. Find the cause and fix it in ${REPOSITORY}: ${where}, ` +
      "and crates/toolup-core/src/tasks.rs plans and runs tasks.",
    "",
    "## Task",
    "",
    `- Action: ${plan.action} \`${plan.tool}\` through ${plan.source}`,
    `- Status: ${task.status}${task.ended === null ? "" : `, ended ${when(task.ended)} local time`}`,
  );
  if (task.message) out.push(`- Error: ${clean(task.message)}`);
  if (task.file) out.push(`- All of the output: ${shortLine(task.file, home)}`);
  if (plan.proxy) out.push(`- Proxy for the commands: ${withoutLogins(plan.proxy)}`);
  out.push("", "Steps:", "", "```sh", ...task.steps.map(clean), "```");

  const lines = task.lines.slice(-COPIED_LINES).map(clean);
  const left = task.lines.length - lines.length + task.earlier;
  const output = lines.join("\n");
  const mark = fence(output);
  out.push("", left > 0 ? `## Output (the last ${lines.length} lines; ${left} earlier lines left out)` : "## Output", "");
  out.push(mark + "text", output, mark);

  const info = appInfo();
  const app = platform.idiom === "terminal" ? "terminal app" : "windowed app";
  out.push(
    "",
    "## Machine",
    "",
    `- Toolup ${info.version ?? "?"} (build ${info.build ?? "?"})${info.development ? ", a development build" : ""}, the ${app}`,
    `- ${platform.os} ${platform.version}, ${arch()}`,
  );
  if (preferences) {
    const catalog = preferences.catalog.info;
    const from = catalog.source === null ? "built into the app" : `from ${catalog.source}`;
    out.push(`- Catalog ${catalogVersion(catalog.version)}, ${from}${catalog.unread.length ? `; files this app cannot read: ${catalog.unread.join(", ")}` : ""}`);
    const settings = preferences.settings;
    out.push(`- Proxy setting: ${settings.proxy ? withoutLogins(settings.proxy) : "none"}`);
    if (preferences.inherited_proxy) out.push(`- Proxy from the environment: ${withoutLogins(preferences.inherited_proxy)}`);
    const mirrors = (["npm", "homebrew", "cargo", "uv"] as const).filter((source) => settings.mirrors[source]);
    out.push(`- Mirrors: ${settings.mirrors.on && mirrors.length ? mirrors.join(", ") : "off"}`);
  }

  const tool = report?.tools.find((tool) => tool.id === plan.tool);
  const found = tool ?? report?.others.find((other) => other.id === plan.tool);
  out.push("", `## Installations of ${plan.name} the last scan found`, "");
  if (!report) out.push("The app had no scan.");
  else if (!found || found.instances.length === 0) out.push("None.");
  else out.push(...found.instances.map((instance) => withoutLogins(installation(instance, home))));
  if (tool) out.push("", `The catalog's recipe on this platform: ${tool.recipe_source ?? "none"}.`);

  return out.join("\n") + "\n";
}
