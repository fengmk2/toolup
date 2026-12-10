// A version as the pages write it: figures of equal width, and beside it the version an update
// leads to, the part that changes on the accent.
import { Text } from "nsh";
import { t } from "nsh/i18n";
import { updatable } from "./core";
import type { Instance } from "./core";

export const figures = { fontVariant: "tabular-nums" };

/** `to` as what comes before the first part that differs from `from`, that part, and what follows. */
export function changed(from: string, to: string): [string, string, string] {
  const before = from.split(".");
  const after = to.split(".");
  let index = 0;
  while (index < after.length - 1 && before[index] === after[index]) index += 1;
  const head = after.slice(0, index).join(".");
  const tail = after.slice(index + 1).join(".");
  return [head ? `${head}.` : "", after[index] ?? "", tail ? `.${tail}` : ""];
}

/** The version an update takes the installation to. `null`: none is out, or the installation's source or the user's rule keeps it where it is. */
export function target(instance: Instance): string | null {
  return !instance.held && updatable(instance) && instance.latest ? instance.latest : null;
}

/** What keeps the installation at its version: its source, or the user's rule. */
export function hold(instance: Instance): string {
  if (instance.held) return t("latest.held");
  if (instance.rule?.kind === "pin") return t("latest.pinned");
  if (instance.rule?.kind === "skip") return t("latest.skipped", { version: instance.rule.version });
  return "";
}

/** The installation's version as one line of text: `15.1.0 → 16.0.0`, `15.1.0 pinned`. */
export function versionText(instance: Instance): string {
  const to = target(instance);
  return to ? `${instance.version ?? ""} → ${to}` : [instance.version ?? "", hold(instance)].filter(Boolean).join(" ");
}

/**
 * A version and, when `to` is set, the version an update leads to: `15.1.0 → 16.0.0`, one text.
 * `marked`: Toolup can run the update, and the part that changes stands on the accent.
 */
export function Lane(props: { from: string; to: string | null; marked: boolean; size?: number; weight?: "400" | "600" }) {
  const parts = () => changed(props.from, props.to ?? "");
  return (
    <Text class="text-foreground" style={{ ...figures, fontSize: props.size, fontWeight: props.weight, numberOfLines: 1 }}>
      {props.from}
      {props.to ? <Text class="text-muted-foreground">{" → "}</Text> : null}
      {props.to ? parts()[0] : ""}
      {props.to ? <Text class={props.marked ? "bg-primary text-primary-foreground" : "text-foreground"}>{parts()[1]}</Text> : null}
      {props.to ? parts()[2] : ""}
    </Text>
  );
}
