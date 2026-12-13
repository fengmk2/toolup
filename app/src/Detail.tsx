// The inspector of the selected tool: each of its installations with its version, where it is
// and what Toolup can do with it, what the scan found wrong with them, how Toolup installs the
// tool here (the user picks the method where the core offers several), and the tool's latest
// tasks. Beside the table in a window, under it in a terminal.
import { platform, resource, signal, Text, View } from "nsh";
import { Button, Link, Radio, RadioGroup } from "nsh/base";
import { t } from "nsh/i18n";
import { dot } from "./Check";
import type { Ask } from "./Confirm";
import { byHand, catalogFile, leading, offer, plan, updatable } from "./core";
import type { Choice, Finding, Instance, Offer, Planned, Recipe, Refusal, Request, Scan, Source, Tool, ToolReport } from "./core";
import type { Task } from "./tasks";
import { buttonClass, findingText, idleButtonClass, linkClass, local, mono, note, primaryButtonClass, primaryTextClass, short, sourceName, statusName, when } from "./text";
import { ToolIcon } from "./ToolIcon";
import { figures, Lane, target } from "./Version";

const terminal = platform.idiom === "terminal";
// A part of the inspector under the one before it: a hairline apart in a window.
const part = terminal ? {} : { borderTopWidth: 1, paddingTop: 14 };

/** How many of the tool's tasks the panel lists. The Tasks view has all of them. */
const RECENT = 3;

type Install = {
  /** `null`: not offered, for `refused`'s reason. */
  offer: Offer | null;
  refused: Refusal | null;
};

type Offers = {
  /**
   * The install methods the core offers here, as places in the tool's `recipes`, the recommended
   * one first. `null`: the core does not say, and the method is the first recipe for the platform.
   */
  methods: number[] | null;
  /** The install by each of `methods`, in their order. With fewer than two, the recommended one alone. */
  installs: Install[];
  /** By the installation's place in the report. `migrate`: replace it by the catalog's own installation. */
  instances: { update: Offer | null; uninstall: Offer | null; migrate: Offer | null }[];
};

function installOf(request: Request, planned: Planned): Install {
  return { offer: planned.plan ? { request, plan: planned.plan, lines: planned.lines } : null, refused: planned.refusal ?? null };
}

/** What Toolup offers to do with the tool, as the core plans it. */
async function offersFor(scanned: Scan, id: string, found: ToolReport | null): Promise<Offers> {
  const report = scanned.report;
  const request: Request = { action: "install", tool: id };
  const install = await plan(report, request);
  const methods = install.methods ?? null;
  // Each method the user can pick has its plan, so the Install button asks by the checked one.
  const installs =
    methods && methods.length > 1
      ? await Promise.all(
          methods.map(async (recipe) => {
            const picked: Request = { ...request, recipe };
            return installOf(picked, await plan(report, picked));
          }),
        )
      : [installOf(request, install)];
  const instances = await Promise.all(
    (found?.instances ?? []).map(async (instance, index) => ({
      update: updatable(instance) ? await offer(report, { action: "update", tool: id, instance: index }) : null,
      uninstall: await offer(report, { action: "uninstall", tool: id, instance: index }),
      // A switch starts with the install, so it is offered only where the install is.
      migrate:
        install.plan && instance.standing !== "recommended" ? await offer(report, { action: "migrate", tool: id, instance: index }) : null,
    })),
  );
  return { methods, installs, instances };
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
  // The method the user checked, by its place in `methods`, with the offers it was checked among.
  // Other offers (another tool, a new report) start from the recommended method.
  const checked = signal<{ among: Offers; at: number } | null>(null);
  const at = () => {
    const choice = checked();
    return choice && choice.among === current() ? choice.at : 0;
  };
  const methods = () => current()?.methods ?? null;
  // The methods to pick from: two or more, and a plain install on offer. A switch goes by the recommended one.
  const choices = () => {
    const offered = methods();
    return offered && offered.length > 1 && !switches() ? offered : null;
  };
  const install = () => current()?.installs[at()];
  // The checked method's recipe. Until the core says which methods it offers, the first recipe for the platform.
  const recipe = (): Recipe | undefined => {
    const offered = methods();
    if (offered) return offered.length > 0 ? props.entry?.recipes[offered[at()]] : undefined;
    return props.entry?.recipes.find((recipe) => recipe.platforms.includes(props.scanned.report.platform));
  };
  // A method's name among the choices: its source, and whether it is the recommended one.
  const methodName = (index: number, place: number) => {
    const source = sourceName({ source: (props.entry?.recipes[index]?.method.source ?? "unknown") as Source });
    return place === 0 ? t("detail.method_recommended", { source }) : source;
  };
  // What `vp env` calls the tool, as the catalog's Vite+ method names it: `node`, `pnpm`, `bun`.
  const component = () => props.entry?.recipes.find((recipe) => recipe.method.source === "vite-plus")?.method.component ?? id();
  const refused = () => refusedText(install()?.refused, props.scanned);
  // The version Vite+'s shim would download at its next run: the shim alone is no installation.
  const pending = () => props.scanned.report.pending?.find((pending) => pending.tool === id());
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
  // A switch installs the catalog's way and takes the old installation away. Where one is offered,
  // a plain install beside the old installation is not.
  const switches = () => current()?.instances.some((offered) => offered.migrate) ?? false;
  // `primary`: what the inspector is for, on the accent. One per installation at most.
  const act = (
    key: "install" | "update" | "uninstall" | "migrate",
    label: string,
    offered: Offer | null | undefined,
    testID: string,
    primary = false,
  ) =>
    offered && (
      <Button
        onPress={() => props.onAsk({ title: t(`confirm.${key}`, { tool: name() }), offers: [offered] })}
        disabled={props.busy}
        class={primary ? (props.busy ? idleButtonClass : primaryButtonClass) : buttonClass}
        testID={testID}
      >
        <Text
          class={props.busy ? "text-muted-foreground" : primary ? primaryTextClass : "text-foreground"}
          style={{ fontWeight: primary ? "700" : "400" }}
        >
          {label}
        </Text>
      </Button>
    );
  // Whose installation it is and how it stands, after the version: `Homebrew, on PATH, pinned`.
  const standing = (instance: Instance, index: number) =>
    [
      sourceName(instance),
      where(instance),
      newer(index),
      props.tool ? note(props.tool, instance) : "",
      instance.held ? t("latest.held") : ruled(instance),
      instance.latest && !instance.outdated && !instance.held && !instance.rule ? t("latest.current") : "",
    ]
      .filter(Boolean)
      .join(t("note.separator"));
  const quiet = (instance: Instance, index: number) =>
    Boolean((rules(instance) && (instance.rule || instance.version)) || current()?.instances[index]?.uninstall || current()?.instances[index]?.migrate);

  return (
    <View style={{ gap: terminal ? 8 : 14 }}>
      <View style={{ gap: terminal ? 0 : 4 }}>
        <View style={{ flexDirection: "row", alignItems: "center", gap: 10 }}>
          {terminal ? null : <ToolIcon id={id()} name={name()} size={24} />}
          <View style={{ flex: 1, flexDirection: "row", alignItems: "baseline", gap: 12 }}>
            <Text class="text-foreground" style={{ flex: 1, fontSize: 20, fontWeight: "700", numberOfLines: 1 }}>{name()}</Text>
            {props.entry && (
              <Link href={props.entry.homepage}>
                <Text class={linkClass}>{t("detail.homepage")}</Text>
              </Link>
            )}
          </View>
        </View>
        {props.entry && <Text class="text-muted-foreground">{local(props.entry.description)}</Text>}
      </View>
      {props.busy && <Text class="text-foreground">{t("detail.busy")}</Text>}

      {props.tool && props.finding ? (
        <View class={terminal ? "" : "bg-background border border-border rounded-md"} style={{ gap: terminal ? 0 : 4, padding: terminal ? 0 : 10 }} testID="finding">
          <Text class="text-foreground" style={{ fontWeight: "600" }}>{t(`diagnostics.${props.finding.kind}`)}</Text>
          <Text class="text-foreground">{findingText(props.finding, props.tool, true)}</Text>
          <Text class="text-muted-foreground">{fix()}</Text>
        </View>
      ) : null}
      {props.tool?.instances.map((instance, index) => (
        <View class="border-border" style={{ ...part, gap: terminal ? 0 : 6 }}>
          <Lane
            from={instance.version ?? "?"}
            to={target(instance)}
            marked={instance.standing !== "read-only"}
            size={props.tool && instance === leading(props.tool) ? 22 : 16}
            weight="600"
          />
          <Text class="text-foreground">{standing(instance, index)}</Text>
          <Text
            class="text-muted-foreground"
            style={{ ...mono, fontSize: 12, numberOfLines: 1, textOverflow: "ellipsis-middle", userSelect: "text" }}
          >
            {instance.path ? short(instance.path, props.scanned.report.home) : (instance.package ?? "")}
          </Text>
          {/* Vite+ downloads a version again on the next run, so Toolup does not uninstall one: the ways out are Vite+'s. */}
          {instance.source === "vite-plus" ? (
            <Text class="text-muted-foreground">{t("detail.vite_plus", { tool: name(), component: component() })}</Text>
          ) : null}
          {/* npm and Corepack's shims come with a Node.js: removing one would take Node.js along. */}
          {instance.source === "manager" && instance.manager === "Node.js" ? (
            <Text class="text-muted-foreground">{t("detail.with_node", { tool: name() })}</Text>
          ) : null}
          {current()?.instances[index]?.update && (
            <View style={{ flexDirection: "row", paddingTop: terminal ? 0 : 4 }}>
              {act("update", t("detail.update", { version: instance.latest ?? "" }), current()?.instances[index]?.update, `update-${index}`, true)}
            </View>
          )}
          {quiet(instance, index) && (
            <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 8, paddingTop: terminal ? 0 : 2 }}>
              {rules(instance) && instance.rule?.kind === "pin" && choose("clear", t("detail.unpin"), index, `unpin-${index}`)}
              {rules(instance) &&
                instance.rule?.kind === "skip" &&
                choose("clear", t("detail.unskip", { version: instance.rule.version }), index, `unskip-${index}`)}
              {rules(instance) &&
                !instance.rule &&
                updatable(instance) &&
                choose("skip", t("detail.skip", { version: instance.latest ?? "" }), index, `skip-${index}`)}
              {rules(instance) && !instance.rule && instance.version
                ? choose("pin", t("detail.pin", { version: instance.version }), index, `pin-${index}`)
                : null}
              {act("uninstall", t("detail.uninstall"), current()?.instances[index]?.uninstall, `uninstall-${index}`)}
              {act("migrate", t("detail.migrate"), current()?.instances[index]?.migrate, `migrate-${index}`)}
            </View>
          )}
        </View>
      ))}

      <View class="border-border" style={{ ...part, gap: terminal ? 8 : 10 }}>
        {choices() && (
          <View style={{ gap: terminal ? 0 : 4 }}>
            <Text class="text-muted-foreground">{t("detail.method")}</Text>
            <RadioGroup axis="vertical" accessibilityLabel={t("detail.method")} style={{ gap: terminal ? 0 : 6 }} testID="methods">
              {choices()!.map((index, place) => (
                <Radio
                  checked={at() === place}
                  onChange={() => checked.set({ among: current()!, at: place })}
                  class="flex-row items-center"
                  style={{ gap: terminal ? 0 : 8 }}
                  testID={`method-${place}`}
                >
                  {/* A terminal draws its own mark. */}
                  {terminal ? null : dot(at() === place)}
                  <Text class="text-foreground">{methodName(index, place)}</Text>
                </Radio>
              ))}
            </RadioGroup>
          </View>
        )}
        {pending() ? (
          <Text class="text-foreground" testID="pending">
            {t("detail.pending", { tool: name(), version: pending()!.version, command: props.entry?.bins[0] ?? id() })}
          </Text>
        ) : null}
        <RecipeNote recipe={recipe()} file={props.entry ? catalogFile(props.entry.id) : null} picked={choices() !== null} />
        {install()?.offer && !switches() && (
          <View style={{ flexDirection: "row" }}>
            {act("install", props.tool ? t("detail.install_recommended") : t("detail.install"), install()?.offer, "install", !props.tool)}
          </View>
        )}
        {refused() ? <Text class="text-foreground">{refused()}</Text> : null}
      </View>

      {props.recent.length > 0 && (
        <View class="border-border" style={{ ...part, gap: terminal ? 0 : 4 }}>
          <Text class="text-muted-foreground">{t("detail.recent")}</Text>
          {props.recent.slice(0, RECENT).map((task, index) => (
            <View style={{ flexDirection: "row", alignItems: "center", gap: 12 }}>
              {task.ended === null ? null : (
                <Text class="text-muted-foreground" style={figures}>{when(task.ended)}</Text>
              )}
              <Button onPress={() => props.onOpenTask(task.key)} testID={`recent-${index}`}>
                <Text class={linkClass}>{t("detail.recent_task", { action: t(`action.${task.plan.action}`), status: statusName(task.status) })}</Text>
              </Button>
            </View>
          ))}
        </View>
      )}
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
  if (refusal?.reason === "not-offered") return t("detail.not_offered");
  return "";
}

/**
 * `file`: the tool's file in the catalog's source, where the recipe comes from. `picked`: the user
 * picks the method above, whose radio names it, so the note gives the reason alone.
 */
function RecipeNote(props: { recipe: Recipe | undefined; file: string | null; picked: boolean }) {
  const source = () => props.recipe?.method.source;
  const reason = () => (props.recipe ? local(props.recipe.reason) : "");
  const docs = () => props.recipe?.docs ?? "";
  // A recipe this app cannot read has no instructions to point to, unless the catalog took it back.
  const hasDocs = () => Boolean(props.recipe && (props.recipe.withdrawn || source() !== "needsnewerapp"));
  // Which note shows follows the recipe: a newer catalog may change it under the selected tool.
  return (
    <View style={{ gap: 0 }}>
      {!props.recipe ? (
        <Text class="text-foreground">{t("detail.no_recipe")}</Text>
      ) : source() === "unsupported" || source() === "unavailable" ? (
        <>
          <Text class="text-foreground">{t("detail.no_recipe")}</Text>
          <Text class="text-muted-foreground">{reason()}</Text>
        </>
      ) : props.recipe.withdrawn ? (
        <>
          <Text class="text-destructive">{t("detail.withdrawn")}</Text>
          <Text class="text-foreground">{props.recipe?.withdrawn ? local(props.recipe.withdrawn) : ""}</Text>
        </>
      ) : source() === "needsnewerapp" ? (
        <Text class="text-foreground">{t("detail.newer_app")}</Text>
      ) : byHand(props.recipe) ? (
        <>
          <Text class="text-foreground">{t("detail.by_hand")}</Text>
          <Text class="text-muted-foreground">{reason()}</Text>
        </>
      ) : (
        <>
          {props.picked ? null : <Text class="text-foreground">{t("detail.recipe", { source: t(`source.${source() as Source}`) })}</Text>}
          <Text class="text-muted-foreground">{reason()}</Text>
        </>
      )}
      {(hasDocs() || props.file) && (
        <View style={{ flexDirection: "row", gap: 12 }}>
          {hasDocs() && <Docs href={docs()} />}
          {props.file && (
            <Link href={props.file} testID="catalog-file">
              <Text class={linkClass}>{t("detail.catalog_file")}</Text>
            </Link>
          )}
        </View>
      )}
    </View>
  );
}

function Docs(props: { href: string }) {
  return (
    <Link href={props.href}>
      <Text class={linkClass}>{t("detail.docs")}</Text>
    </Link>
  );
}
