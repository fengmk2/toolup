// The question before a task starts: every command it runs and every path it deletes. A switch
// to the recommended method also says which installation goes, and in which order.
import { platform, Scroll, Text, View } from "nsh";
import { Button, Dialog } from "nsh/base";
import { t } from "nsh/i18n";
import type { Offer, Source } from "./core";
import { buttonClass, short, shortLine, sourceName } from "./text";

export type Ask = { title: string; offers: Offer[] };

const terminal = platform.idiom === "terminal";

export function Confirm(props: { ask: Ask | null; home: string; onConfirm: () => void; onCancel: () => void }) {
  const deletes = () =>
    props.ask?.offers.some((offer) => offer.plan.steps.some((step) => step.kind === "remove") || (offer.plan.also_deletes ?? []).length > 0) ??
    false;
  // The steps of an offer from `from` up to `to`, as the user reads them. A check is no command.
  const stepLines = (offer: Offer, from = 0, to = offer.plan.steps.length) =>
    offer.plan.steps.slice(from, to).flatMap((step, index) => {
      const text = shortLine(offer.lines[from + index], props.home);
      if (step.kind === "verify") return [];
      return [step.kind === "run" ? `$ ${text}` : t("confirm.remove", { path: text })];
    });
  // What an offer's commands delete on their own.
  const alsoDeletes = (offer: Offer) =>
    (offer.plan.also_deletes ?? []).map((path) => t("confirm.also_deletes", { path: shortLine(path, props.home) }));
  const migration = () => {
    const offers = props.ask?.offers ?? [];
    return offers.length === 1 && offers[0].plan.replaces ? offers[0] : null;
  };
  const sections = (): { heading: string; lines: string[] }[] => {
    const switching = migration();
    if (switching) {
      // The install comes before the first check. What follows it uninstalls the old installation.
      const plan = switching.plan;
      const old = plan.replaces!;
      const check = plan.steps.findIndex((step) => step.kind === "verify");
      const split = check < 0 ? plan.steps.length : check;
      const path = old.path ? short(old.path, props.home) : "";
      const install = { heading: t("confirm.migrate_install", { source: sourceName(plan) }), lines: stepLines(switching, 0, split) };
      if (!old.removed) return [install, { heading: t("confirm.migrate_stays", { path }), lines: [t("confirm.migrate_stays_why")] }];
      const what = [sourceName(old), path].filter(Boolean).join(t("note.separator"));
      return [install, { heading: t("confirm.migrate_uninstall", { what }), lines: [...stepLines(switching, split), ...alsoDeletes(switching)] }];
    }
    // One source's tasks run one after another, so its commands are listed together.
    const bySource = new Map<Source, Offer[]>();
    for (const offer of props.ask?.offers ?? []) {
      bySource.set(offer.plan.source, [...(bySource.get(offer.plan.source) ?? []), offer]);
    }
    return [...bySource].map(([source, offers]) => ({
      heading: sourceName({ source }),
      lines: offers.flatMap((offer) => [...stepLines(offer), ...alsoDeletes(offer)]),
    }));
  };
  const lead = () => {
    if (migration()) return t("confirm.migrate_order");
    return deletes() ? t("confirm.runs_and_deletes") : t("confirm.runs");
  };

  return (
    <Dialog
      open={props.ask !== null}
      role="alertdialog"
      animation="fade"
      testID="confirm"
      accessibilityLabel={props.ask?.title}
      closeOnBackdropPress={false}
      backdropClass="bg-black/50"
      onOpenChange={(event) => {
        if (!event.open) props.onCancel();
      }}
      class="bg-background border border-border rounded-md"
      // In a terminal 16 points are one row and two columns.
      style={{ margin: "auto", width: terminal ? "90%" : 560, maxHeight: "80%", padding: 16, gap: terminal ? 0 : 12 }}
    >
      <Text class="text-foreground" style={{ fontSize: 16, fontWeight: "700" }}>{props.ask?.title ?? ""}</Text>
      <Text class="text-muted-foreground">{lead()}</Text>
      <Scroll style={{ flexShrink: 1 }}>
        <View style={{ gap: terminal ? 0 : 8 }}>
          {sections().map((section) => (
            <View style={{ gap: 0 }}>
              <Text class="text-foreground" style={{ fontWeight: "700" }}>{section.heading}</Text>
              {section.lines.map((line) => (
                <Text class="text-foreground" style={{ userSelect: "text" }}>{line}</Text>
              ))}
            </View>
          ))}
          {migration() ? <Text class="text-muted-foreground">{t("confirm.migrate_data")}</Text> : null}
        </View>
      </Scroll>
      <View style={{ flexDirection: "row", justifyContent: "flex-end", gap: 12 }}>
        <Button onPress={props.onCancel} class={buttonClass} testID="confirm-cancel">
          <Text class="text-foreground">{t("confirm.cancel")}</Text>
        </Button>
        <Button onPress={props.onConfirm} class={`${buttonClass} bg-primary`} testID="confirm-run">
          <Text class="text-primary-foreground" style={{ fontWeight: "700" }}>{t("confirm.run")}</Text>
        </Button>
      </View>
    </Dialog>
  );
}
