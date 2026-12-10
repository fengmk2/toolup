// The panel beside the table: where the selected tool is installed, what the scan found wrong
// with its installations, what Toolup can do with each, how Toolup installs the tool here, and
// the tool's latest tasks.
import { resource, Text, View } from "nsh";
import { Button, Link } from "nsh/base";
import { t } from "nsh/i18n";
import type { Ask } from "./Confirm";
import { offer, plan, updatable } from "./core";
import type { Choice, Finding, Instance, Offer, Recipe, Refusal, Scan, Source, Tool, ToolReport } from "./core";
import type { Task } from "./tasks";
import { buttonClass, findingText, local, note, short, sourceName, statusName, when } from "./text";

/** How many of the tool's tasks the panel lists. The Tasks view has all of them. */
const RECENT = 3;

type Offers = {
  /** `null`: not offered, for `refused`'s reason. */
  install: Offer | null;
  refused: Refusal | null;
  /** By the installation's place in the report. `migrate`: replace it by the catalog's own installation. */
  instances: { update: Offer | null; uninstall: Offer | null; migrate: Offer | null }[];
};

/** What Toolup offers to do with the tool, as the core plans it. */
async function offersFor(scanned: Scan, id: string, found: ToolReport | null): Promise<Offers> {
  const report = scanned.report;
  const install = await plan(report, { action: "install", tool: id });
  const instances = await Promise.all(
    (found?.instances ?? []).map(async (instance, index) => ({
      update: updatable(instance) ? await offer(report, { action: "update", tool: id, instance: index }) : null,
      uninstall: await offer(report, { action: "uninstall", tool: id, instance: index }),
      // A switch starts with the install, so it is offered only where the install is.
      migrate:
        install.plan && instance.standing !== "recommended" ? await offer(report, { action: "migrate", tool: id, instance: index }) : null,
    })),
  );
  return {
    install: install.plan ? { request: { action: "install", tool: id }, plan: install.plan, lines: install.lines } : null,
    refused: install.refusal ?? null,
    instances,
  };
}

export function Detail(props: {
  /** The tool in the catalog. */
  entry: Tool | undefined;
  /** The tool as the scan found it. `null`: not installed. */
  tool: ToolReport | null;
  /** What the scan found wrong with the tool's installations. */
  finding: Finding | null;
  scanned: Scan;
  /** A task of this tool is waiting or running. */
  busy: boolean;
  /** The tool's tasks, newest first. */
  recent: Task[];
  onAsk: (ask: Ask) => void;
  /** Sets the rule of the installation at `instance` in the report. */
  onRule: (instance: number, choice: Choice) => void;
  onOpenTask: (key: string) => void;
}) {
  const id = () => props.tool?.id ?? props.entry?.id ?? "";
  const name = () => props.tool?.name ?? props.entry?.name ?? "";
  const offers = resource(
    () => ({ scanned: props.scanned, id: id(), tool: props.tool }),
    (source) => offersFor(source.scanned, source.id, source.tool),
  );
  // The offers belong to the report they were planned from.
  const current = () => (offers.loading() ? undefined : offers());
  const recipe = (): Recipe | undefined =>
    props.entry?.recipes.find((recipe) => recipe.platforms.includes(props.scanned.report.platform));
  const refused = () => refusedText(current()?.refused, props.scanned);
  const where = (instance: Instance) => {
    if (instance.active) return t("detail.active");
    return instance.path && instance.on_path !== false ? t("detail.shadowed") : t("detail.not_on_path");
  };
  // An installation the command does not reach, with a newer version than the one it runs.
  const newer = (index: number) => (props.finding?.newer.includes(index) ? t("detail.newer") : "");
  // What to do about the finding. The buttons of each installation do it.
  const fix = () => {
    const finding = props.finding!;
    const active = finding.active === null ? undefined : props.tool?.instances[finding.active];
    if (finding.kind === "shadowed" && active) return t("diagnostics.fix_shadowed", { source: sourceName(active) });
    return t("diagnostics.fix_duplicate");
  };
  // The user's rule, and the newer version it holds back.
  const ruled = (instance: Instance) => {
    if (instance.rule?.kind === "skip") return t("detail.skipping", { version: instance.rule.version });
    if (instance.rule?.kind !== "pin") return "";
    return instance.outdated ? t("detail.pinned_behind", { version: instance.latest ?? "" }) : t("detail.pinned");
  };
  // A rule is for an installation Toolup updates.
  const rules = (instance: Instance) => instance.standing !== "read-only" && !instance.held;
  const choose = (choice: Choice, label: string, index: number, testID: string) => (
    <Button onPress={() => props.onRule(index, choice)} class={buttonClass} testID={testID}>
      <Text class="text-foreground">{label}</Text>
    </Button>
  );
  const recentText = (task: Task) =>
    [task.ended === null ? "" : when(task.ended), t(`action.${task.plan.action}`), statusName(task.status)].filter(Boolean).join("  ·  ");
  // A switch installs the catalog's way and takes the old installation away. Where one is offered,
  // a plain install beside the old installation is not.
  const switches = () => current()?.instances.some((offered) => offered.migrate) ?? false;
  const act = (key: "install" | "update" | "uninstall" | "migrate", label: string, offered: Offer | null | undefined, testID: string) =>
    offered && (
      <Button
        onPress={() => props.onAsk({ title: t(`confirm.${key}`, { tool: name() }), offers: [offered] })}
        disabled={props.busy}
        class={buttonClass}
        testID={testID}
      >
        <Text class={props.busy ? "text-muted-foreground" : "text-foreground"}>{label}</Text>
      </Button>
    );

  return (
    <View style={{ gap: 8 }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: 16 }}>
        <Text class="text-foreground" style={{ fontSize: 16, fontWeight: "700" }}>{name()}</Text>
        {props.entry && (
          <Link href={props.entry.homepage}>
            <Text class="text-primary underline">{t("detail.homepage")}</Text>
          </Link>
        )}
      </View>
      {props.entry && <Text class="text-muted-foreground">{local(props.entry.description)}</Text>}
      {props.busy && <Text class="text-foreground">{t("detail.busy")}</Text>}

      {props.tool && props.finding ? (
        <View style={{ gap: 0 }} testID="finding">
          <Text class="text-foreground" style={{ fontWeight: "700" }}>{t(`diagnostics.${props.finding.kind}`)}</Text>
          <Text class="text-foreground">{findingText(props.finding, props.tool, true)}</Text>
          <Text class="text-muted-foreground">{fix()}</Text>
        </View>
      ) : null}
      {props.tool && <Text class="text-foreground" style={{ fontWeight: "700" }}>{t("detail.installations")}</Text>}
      {props.tool?.instances.map((instance, index) => (
        <View style={{ gap: 0 }}>
          <Text class="text-foreground" style={{ numberOfLines: 1 }}>
            {[instance.version ?? "?", sourceName(instance), where(instance), newer(index), note(props.tool!, instance), ruled(instance)]
              .filter(Boolean)
              .join("  ·  ")}
          </Text>
          <Text class="text-muted-foreground" style={{ numberOfLines: 1, textOverflow: "ellipsis-middle", userSelect: "text" }}>
            {instance.path ? short(instance.path, props.scanned.report.home) : (instance.package ?? "")}
          </Text>
          {(current()?.instances[index]?.update || current()?.instances[index]?.uninstall || current()?.instances[index]?.migrate) && (
            <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 8, paddingTop: 2 }}>
              {act("update", t("detail.update", { version: instance.latest ?? "" }), current()?.instances[index]?.update, `update-${index}`)}
              {act("uninstall", t("detail.uninstall"), current()?.instances[index]?.uninstall, `uninstall-${index}`)}
              {act("migrate", t("detail.migrate"), current()?.instances[index]?.migrate, `migrate-${index}`)}
            </View>
          )}
          {rules(instance) && (instance.rule || instance.version) ? (
            <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 8, paddingTop: 2 }}>
              {instance.rule?.kind === "pin" && choose("clear", t("detail.unpin"), index, `unpin-${index}`)}
              {instance.rule?.kind === "skip" && choose("clear", t("detail.unskip", { version: instance.rule.version }), index, `unskip-${index}`)}
              {!instance.rule && updatable(instance) && choose("skip", t("detail.skip", { version: instance.latest ?? "" }), index, `skip-${index}`)}
              {!instance.rule && instance.version && choose("pin", t("detail.pin", { version: instance.version }), index, `pin-${index}`)}
            </View>
          ) : null}
        </View>
      ))}

      <RecipeNote recipe={recipe()} />
      {current()?.install && !switches() && (
        <View style={{ flexDirection: "row" }}>
          {act("install", props.tool ? t("detail.install_recommended") : t("detail.install"), current()?.install, "install")}
        </View>
      )}
      {refused() ? <Text class="text-foreground">{refused()}</Text> : null}

      {props.recent.length > 0 && <Text class="text-foreground" style={{ fontWeight: "700" }}>{t("detail.recent")}</Text>}
      {props.recent.slice(0, RECENT).map((task, index) => (
        <View style={{ flexDirection: "row" }}>
          <Button onPress={() => props.onOpenTask(task.key)} testID={`recent-${index}`}>
            <Text class="text-primary underline">{recentText(task)}</Text>
          </Button>
        </View>
      ))}
    </View>
  );
}

/** Why there is no Install button, when the recipe's own note does not say it. */
function refusedText(refusal: Refusal | null | undefined, scanned: Scan): string {
  if (refusal?.reason === "requires") {
    const names = refusal.tools.map((id) => scanned.catalog.get(id)?.name ?? id);
    return t("detail.requires", { tools: names.join(t("note.separator")) });
  }
  if (refusal?.reason === "source-not-ready") {
    return t("detail.source_not_ready", { source: t(`source.${refusal.source}`) });
  }
  if (refusal?.reason === "in-the-way") {
    return t("detail.in_the_way", { path: short(refusal.path, scanned.report.home) });
  }
  return "";
}

function RecipeNote(props: { recipe: Recipe | undefined }) {
  const source = props.recipe?.method.source;
  if (!props.recipe || source === "unsupported") {
    return (
      <View style={{ gap: 0 }}>
        <Text class="text-foreground">{t("detail.no_recipe")}</Text>
        {props.recipe && <Text class="text-muted-foreground">{local(props.recipe.reason)}</Text>}
        {props.recipe && <Docs href={props.recipe.docs} />}
      </View>
    );
  }
  if (props.recipe.withdrawn) {
    return (
      <View style={{ gap: 0 }}>
        <Text class="text-destructive">{t("detail.withdrawn")}</Text>
        <Text class="text-foreground">{local(props.recipe.withdrawn)}</Text>
        <Docs href={props.recipe.docs} />
      </View>
    );
  }
  if (source === "needsnewerapp") return <Text class="text-foreground">{t("detail.newer_app")}</Text>;
  return (
    <View style={{ gap: 0 }}>
      <Text class="text-foreground">{t("detail.recipe", { source: t(`source.${source as Source}`) })}</Text>
      <Text class="text-muted-foreground">{local(props.recipe.reason)}</Text>
      <Docs href={props.recipe.docs} />
    </View>
  );
}

function Docs(props: { href: string }) {
  return (
    <Link href={props.href}>
      <Text class="text-primary underline">{t("detail.docs")}</Text>
    </Link>
  );
}
