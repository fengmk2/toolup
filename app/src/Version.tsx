// A version as the pages write it: figures of equal width, and beside it the version an update
// leads to, the part that changes on the update's yellow.
import { Text, View } from "nsh";
import { terminal } from "./ui/utils";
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
 * A version and, when `to` is set, the version an update leads to: `15.1.0 → 16.0.0`.
 * `marked`: Toolup can run the update, and in a window the part that changes stands on the update's
 * own yellow, apart from the theme, in a box with small round corners. A terminal draws it as one text.
 * `quiet`: in the grey of secondary text, as at the end of a card; the changed part keeps its mark.
 */
export function Lane(props: { from: string; to: string | null; marked: boolean; size?: number; weight?: "400" | "600"; quiet?: boolean }) {
  const parts = () => changed(props.from, props.to ?? "");
  const look = () => (props.quiet ? "text-muted-foreground" : "text-foreground");
  const style = () => ({ ...figures, fontSize: props.size, fontWeight: props.weight, numberOfLines: 1 });
  if (terminal) {
    return (
      <Text class="text-foreground" style={style()}>
        {props.from}
        {props.to ? <Text class="text-muted-foreground">{" → "}</Text> : null}
        {props.to ? parts()[0] : ""}
        {props.to ? <Text class={props.marked ? "bg-update text-update-foreground" : "text-foreground"}>{parts()[1]}</Text> : null}
        {props.to ? parts()[2] : ""}
      </Text>
    );
  }
  // Read as one: `15.1.0 → 16.0.0`, though the changed part is a box of its own.
  return (
    <View class="flex-row items-center" accessible accessibilityLabel={props.to ? `${props.from} → ${props.to}` : props.from}>
      <Text class={look()} style={style()}>
        {props.from}
        {props.to ? <Text class="text-muted-foreground">{" → "}</Text> : null}
        {props.to ? parts()[0] : ""}
      </Text>
      {props.to && props.marked ? (
        <View class="rounded-sm bg-update px-0.5">
          <Text class="text-update-foreground" style={style()}>{parts()[1]}</Text>
        </View>
      ) : props.to ? (
        <Text class={look()} style={style()}>{parts()[1]}</Text>
      ) : null}
      {props.to && parts()[2] ? <Text class={look()} style={style()}>{parts()[2]}</Text> : null}
    </View>
  );
}
