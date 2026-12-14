// The question before a task starts: every command it runs, every file it downloads and every
// path it deletes. A switch to the recommended method also says which installation goes, and in
// which order. When a plan links a command into a directory that PATH does not have, the box
// offers the line that puts it there, and the user says whether Toolup adds it. A command that
// installs from a mirror names the mirror, and the box says which proxy the task goes through.
import { platform, Scroll, signal, Text, View } from "nsh";
import { Button, Checkbox, Dialog } from "nsh/base";
import { t } from "nsh/i18n";
import type { Offer, Source, Step } from "./core";
import { mark } from "./Check";
import { buttonClass, mono, primaryButtonClass, primaryTextClass, short, shortLine, sourceName } from "./text";

export type Ask = { title: string; offers: Offer[] };

const terminal = platform.idiom === "terminal";

/** `path`: the user's answer to the offer to put the bin directory on PATH. `null`: no plan made the offer. */
export function Confirm(props: { ask: Ask | null; home: string; onConfirm: (path: boolean | null) => void; onCancel: () => void }) {
  // The first plan that links a command into a directory PATH does not have. They all name the same line.
  const pathLine = () => props.ask?.offers.find((offer) => offer.plan.path)?.plan.path ?? null;
  // The user's answer while the box is open. Before one, the plan's own: yes, unless the user said no before.
  const answered = signal<boolean | null>(null);
  const addsPath = () => answered() ?? pathLine()?.add ?? false;
  const close = (confirmed: boolean) => {
    const path = pathLine() ? addsPath() : null;
    answered.set(null);
    if (confirmed) props.onConfirm(path);
    else props.onCancel();
  };
  // The proxy the user set. Every plan of one question has the same.
  const proxy = () => props.ask?.offers.find((offer) => offer.plan.proxy)?.plan.proxy ?? null;
  // What Toolup does with an official binary. The version is known when the task runs.
  const directLines = (step: Extract<Step, { kind: "direct" }>) => {
    const named = (text: string) => text.split("{version}").join(t("confirm.latest"));
    const url = `https://github.com/${step.repo}/releases/download/${step.tag}/${step.asset}`;
    return [
      t("confirm.download", { url: named(url) }),
      t("confirm.check", { from: step.checksum ? named(step.checksum) : t("confirm.github_record") }),
      t("confirm.unpack", { dir: short(step.dir, props.home) }),
      ...step.links.map((link) => t("confirm.link", { path: short(link.at, props.home) })),
    ];
  };
  const deletes = () =>
    props.ask?.offers.some((offer) => offer.plan.steps.some((step) => step.kind === "remove") || (offer.plan.also_deletes ?? []).length > 0) ??
    false;
  // The steps of an offer from `from` up to `to`, as the user reads them. A check is no command.
  const stepLines = (offer: Offer, from = 0, to = offer.plan.steps.length) =>
    offer.plan.steps.slice(from, to).flatMap((step, index) => {
      const text = shortLine(offer.lines[from + index], props.home);
      // The line for PATH has its own place in the box, with the user's answer.
      if (step.kind === "verify" || step.kind === "path" || step.kind === "account_path") return [];
      if (step.kind === "direct") return directLines(step);
      return [step.kind === "run" ? `$ ${text}` : t("confirm.remove", { path: text })];
    });
  // What an offer's commands delete on their own. An update of an official binary deletes the old version.
  const alsoDeletes = (offer: Offer) =>
    (offer.plan.also_deletes ?? []).map((path) =>
      t(offer.plan.source === "direct" ? "confirm.replaces" : "confirm.also_deletes", { path: shortLine(path, props.home) }),
    );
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
    const offers = props.ask?.offers ?? [];
    const downloads = (offer: Offer) => offer.plan.steps.some((step) => step.kind === "direct");
    if (offers.length > 0 && offers.every(downloads)) return t("confirm.direct_lead");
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
        if (!event.open) close(false);
      }}
      class="bg-card border border-border rounded-md"
      // In a terminal 16 points are one row and two columns.
      style={{ margin: "auto", width: terminal ? "90%" : 600, maxHeight: "80%", padding: terminal ? 16 : 20, gap: terminal ? 0 : 12 }}
    >
      <Text class="text-foreground" style={{ fontSize: 17, fontWeight: "700" }}>{props.ask?.title ?? ""}</Text>
      <Text class="text-muted-foreground">{lead()}</Text>
      {proxy() ? <Text class="text-muted-foreground">{t("confirm.proxy", { proxy: proxy()! })}</Text> : null}
      <Scroll style={{ flexShrink: 1 }}>
        <View style={{ gap: terminal ? 0 : 8 }}>
          {sections().map((section) => (
            <View style={{ gap: terminal ? 0 : 4 }}>
              <Text class="text-foreground" style={{ fontWeight: "600" }}>{section.heading}</Text>
              {/* What runs, word for word: the lines a user may check against the tool's own documentation. */}
              <View class={terminal ? "" : "bg-background border border-border rounded-md"} style={{ padding: terminal ? 0 : 10, gap: terminal ? 0 : 2 }}>
                {section.lines.map((line) => (
                  <Text class="text-foreground" style={{ ...mono, fontSize: 12, userSelect: "text" }}>{line}</Text>
                ))}
              </View>
            </View>
          ))}
          {migration() ? <Text class="text-muted-foreground">{t("confirm.migrate_data")}</Text> : null}
          {pathLine() ? (
            <View style={{ gap: 0 }}>
              <Checkbox
                checked={addsPath()}
                onChange={(event) => answered.set(event.checked)}
                testID="confirm-path"
                style={{ flexDirection: "row", gap: 8 }}
                indicator={mark(addsPath())}
              >
                <Text class="text-foreground" style={{ fontWeight: "600" }}>
                  {t("confirm.path", { dir: short(pathLine()!.dir, props.home) })}
                </Text>
              </Checkbox>
              {pathLine()!.file && pathLine()!.line ? (
                <View style={{ gap: 0 }}>
                  <Text class="text-muted-foreground">
                    {t("confirm.path_why", { dir: short(pathLine()!.dir, props.home), file: short(pathLine()!.file!, props.home) })}
                  </Text>
                  <Text class="text-foreground" style={{ ...mono, fontSize: 12, userSelect: "text" }}>{pathLine()!.line!}</Text>
                </View>
              ) : (
                // Windows: the directory goes into the PATH of the user's account.
                <Text class="text-muted-foreground">{t("confirm.path_why_account", { dir: short(pathLine()!.dir, props.home) })}</Text>
              )}
              <Text class="text-muted-foreground">
                {t(addsPath() ? "confirm.path_after" : pathLine()!.file ? "confirm.path_without" : "confirm.path_without_account")}
              </Text>
            </View>
          ) : null}
        </View>
      </Scroll>
      <View style={{ flexDirection: "row", justifyContent: "flex-end", gap: 12 }}>
        <Button onPress={() => close(false)} class={buttonClass} testID="confirm-cancel">
          <Text class="text-foreground">{t("confirm.cancel")}</Text>
        </Button>
        <Button onPress={() => close(true)} class={primaryButtonClass} testID="confirm-run">
          <Text class={primaryTextClass} style={{ fontWeight: "700" }}>{t("confirm.run")}</Text>
        </Button>
      </View>
    </Dialog>
  );
}
