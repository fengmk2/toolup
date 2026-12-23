// The question before a task starts: every command it runs, every file it downloads and every
// path it deletes. A switch to the recommended method also says which installation goes, and in
// which order. When a plan links a command into a directory that PATH does not have, the box
// offers the line that puts it there, and the user says whether Toolup adds it. A command that
// installs from a mirror names the mirror, and the box says which proxy the task goes through.
// An install of what the user's list names has a box before each tool, to leave it out.
import { platform, Scroll, signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import type { Offer, Source, Step } from "./core";
import { mono, short, shortLine, sourceName } from "./text";
import { Button } from "./ui/button";
import { Checkbox } from "./ui/checkbox";
import { Dialog, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "./ui/dialog";

/**
 * `picks`: the user picks among the offers, all of them at first; each has a text about its tool, by the tool's id,
 * empty for none. `note`: what the offers leave out, under the title.
 */
export type Ask = { title: string; offers: Offer[]; picks?: Record<string, string>; note?: string };

const terminal = platform.idiom === "terminal";

/**
 * `offers`: what the user agreed to, the asked ones without those left out. `path`: the user's answer to the offer to
 * put the bin directory on PATH. `null`: no plan made the offer.
 */
export function Confirm(props: { ask: Ask | null; home: string; onConfirm: (offers: Offer[], path: boolean | null) => void; onCancel: () => void }) {
  // The tools the user left out while the box is open.
  const left = signal<ReadonlySet<string>>(new Set());
  const offers = () => (props.ask?.offers ?? []).filter((offer) => !left().has(offer.plan.tool));
  const pick = (tool: string, picked: boolean) => {
    const next = new Set(left());
    if (picked) next.delete(tool);
    else next.add(tool);
    left.set(next);
  };
  // The first plan that links a command into a directory PATH does not have. They all name the same line.
  const pathLine = () => offers().find((offer) => offer.plan.path)?.plan.path ?? null;
  // The user's answer while the box is open. Before one, the plan's own: yes, unless the user said no before.
  const answered = signal<boolean | null>(null);
  const addsPath = () => answered() ?? pathLine()?.add ?? false;
  const close = (confirmed: boolean) => {
    const path = pathLine() ? addsPath() : null;
    const agreed = offers();
    answered.set(null);
    left.set(new Set());
    if (confirmed) props.onConfirm(agreed, path);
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
  // Homebrew's own clean-up after an uninstall. `HOMEBREW_NO_AUTOREMOVE` turns it off.
  const autoremoves = () => props.ask?.offers.some(({ plan }) => plan.steps.some((step) => step.kind === "run" && step.program.endsWith("brew") && step.args[0] === "uninstall")) ?? false;
  const migration = () => {
    const offers = props.ask?.offers ?? [];
    return offers.length === 1 && offers[0].plan.replaces ? offers[0] : null;
  };
  const sections = (): { heading: string; lines: string[]; tool?: string; note?: string }[] => {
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
    const picks = props.ask?.picks;
    if (picks) {
      return props.ask!.offers.map((offer) => ({
        heading: `${offer.plan.name}${t("note.separator")}${sourceName(offer.plan)}`,
        lines: [...stepLines(offer), ...alsoDeletes(offer)],
        tool: offer.plan.tool,
        note: picks[offer.plan.tool] || undefined,
      }));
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
      testID="confirm"
      accessibilityLabel={props.ask?.title}
      closeOnBackdropPress={false}
      onOpenChange={(event) => {
        if (!event.open) close(false);
      }}
      // The commands are long: wider than a dialog's 420 points.
      width={480}
    >
      <DialogHeader>
        <DialogTitle>{props.ask?.title ?? ""}</DialogTitle>
        {props.ask?.note ? <DialogDescription>{props.ask.note}</DialogDescription> : null}
        <DialogDescription>{lead()}</DialogDescription>
        {proxy() ? <DialogDescription>{t("confirm.proxy", { proxy: proxy()! })}</DialogDescription> : null}
      </DialogHeader>
      <Scroll style={{ flexShrink: 1 }}>
        <View style={{ gap: terminal ? 0 : 12 }}>
          {sections().map((section) => (
            <View style={{ gap: terminal ? 0 : 6 }}>
              {section.tool === undefined ? (
                <Text class={terminal ? "text-sm text-foreground" : "text-[13px] text-foreground"}>{section.heading}</Text>
              ) : (
                <Checkbox checked={!left().has(section.tool)} onChange={(event) => pick(section.tool!, event.checked)} testID={`confirm-pick-${section.tool}`}>
                  {section.heading}
                </Checkbox>
              )}
              {section.note ? <Text class={terminal ? "text-sm text-muted-foreground" : "text-[13px] leading-[18px] text-muted-foreground"}>{section.note}</Text> : null}
              {/* What runs, word for word: the lines a user may check against the tool's own documentation. */}
              <View class={terminal ? "" : "bg-muted rounded-[10px] px-3 py-2"} style={{ gap: terminal ? 0 : 2 }}>
                {section.lines.map((line) => (
                  <Text class="text-foreground" style={{ ...mono, fontSize: 12, userSelect: "text" }}>{line}</Text>
                ))}
              </View>
            </View>
          ))}
          {migration() ? <Text class={terminal ? "text-sm text-muted-foreground" : "text-[13px] leading-[18px] text-muted-foreground"}>{t("confirm.migrate_data")}</Text> : null}
          {autoremoves() ? <Text class={terminal ? "text-sm text-muted-foreground" : "text-[13px] leading-[18px] text-muted-foreground"}>{t("confirm.autoremove")}</Text> : null}
          {pathLine() ? (
            <View style={{ gap: terminal ? 0 : 4 }}>
              <Checkbox checked={addsPath()} onChange={(event) => answered.set(event.checked)} testID="confirm-path">
                {t("confirm.path", { dir: short(pathLine()!.dir, props.home) })}
              </Checkbox>
              {pathLine()!.file && pathLine()!.line ? (
                <View style={{ gap: 0 }}>
                  <Text class={terminal ? "text-sm text-muted-foreground" : "text-[13px] leading-[18px] text-muted-foreground"}>
                    {t("confirm.path_why", { dir: short(pathLine()!.dir, props.home), file: short(pathLine()!.file!, props.home) })}
                  </Text>
                  <Text class="text-foreground" style={{ ...mono, fontSize: 12, userSelect: "text" }}>{pathLine()!.line!}</Text>
                </View>
              ) : (
                // Windows: the directory goes into the PATH of the user's account.
                <Text class={terminal ? "text-sm text-muted-foreground" : "text-[13px] leading-[18px] text-muted-foreground"}>{t("confirm.path_why_account", { dir: short(pathLine()!.dir, props.home) })}</Text>
              )}
              <Text class={terminal ? "text-sm text-muted-foreground" : "text-[13px] leading-[18px] text-muted-foreground"}>
                {t(addsPath() ? "confirm.path_after" : pathLine()!.file ? "confirm.path_without" : "confirm.path_without_account")}
              </Text>
            </View>
          ) : null}
        </View>
      </Scroll>
      <DialogFooter>
        <Button variant="outline" size={terminal ? undefined : "sm"} onPress={() => close(false)} testID="confirm-cancel">
          {t("confirm.cancel")}
        </Button>
        <Button size={terminal ? undefined : "sm"} onPress={() => close(true)} disabled={offers().length === 0} testID="confirm-run">
          {t("confirm.run")}
        </Button>
      </DialogFooter>
    </Dialog>
  );
}
