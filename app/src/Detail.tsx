// The inspector of the selected tool, or of a package the catalog does not list: each of its installations with its version, where it is
// and what Toolup can do with it, what the scan found wrong with them, how Toolup installs the
// tool here (the user picks the method where the core offers several), and the tool's latest
// tasks. Beside the table in a window, under it in a terminal.
import { computed, platform, resource, signal, Text, View } from "nsh";
import type { JSX } from "nsh/jsx-runtime";
import { Link } from "nsh/base";
import { t } from "nsh/i18n";
import type { Ask } from "./Confirm";
import { byHand, catalogFile, offer, openInstance, plan, updatable } from "./core";
import type { Choice, Finding, Instance, Offer, OtherPackage, Planned, Recipe, Refusal, Request, Scan, Source, Tool, ToolReport } from "./core";
import { AboutPackage } from "./Outside";
import type { Task } from "./tasks";
import { findingText, linkClass, local, mono, note, short, sourceName, statusName, when } from "./text";
import arrowUpRight from "./icons/arrow-up-right.svg";
import ellipsis from "./icons/ellipsis.svg";
import globe from "./icons/globe.svg";
import { Row, Section, small } from "./ui/section";
import { ToolIcon } from "./ToolIcon";
import { Badge } from "./ui/badge";
import { Button, buttonVariants } from "./ui/button";
import { Alert, AlertDescription, AlertTitle } from "./ui/card";
import { DropdownMenu, DropdownMenuItem, DropdownMenuSeparator } from "./ui/dropdown-menu";
import { Icon } from "./ui/icon";
import { RadioGroup, RadioGroupItem } from "./ui/radio-group";
import { figures, Lane, target } from "./Version";

const terminal = platform.idiom === "terminal";
// The inspector's spacing in a window, in points: between its sections, and between the lines of a
// group. A terminal keeps to its rows.
const SECTION_GAP = terminal ? 8 : 24;
const LINE_GAP = terminal ? 0 : 4;
// The tool's icon atop the panel, a little smaller than its name and description beside it.
const HEADER_ICON = 28;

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
  /** The package that stands behind `tool`, when the catalog does not list it. */
  outside?: OtherPackage | null;
  /** What the user's list says about the tool: "Not on the list", or what needs it. Empty: nothing. */
  mark: string;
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
  // A package the catalog does not have, `npm:serve`: the user's list names it. Its entry has no description.
  const isPackage = () => id().includes(":");
  const description = () => (props.entry ? local(props.entry.description) : "");
  const offers = resource(
    () => ({ scanned: props.scanned, id: id(), tool: props.tool }),
    (source) => offersFor(source.scanned, source.id, source.tool),
  );
  // The offers belong to the report they were planned from.
  const current = () => (offers.loading() ? undefined : offers());
  // What the page shows meanwhile: the last offers, unless the tool came or went since. A button
  // pressed then plans its request for the new report first (`propose`).
  const known = () => {
    const last = offers();
    return last && last.instances.length === (props.tool?.instances.length ?? 0) ? last : undefined;
  };
  // The method the user checked, by its place in `methods`, with the offers it was checked among.
  // Other offers (another tool, a new report) start from the recommended method.
  const checked = signal<{ among: Offers; at: number } | null>(null);
  const at = () => {
    const choice = checked();
    return choice && choice.among === known() ? choice.at : 0;
  };
  const methods = () => known()?.methods ?? null;
  // The methods to pick from: two or more, and a plain install on offer. A switch goes by the recommended one.
  const choices = computed(
    () => {
      const offered = methods();
      return offered && offered.length > 1 && !switches() ? offered : null;
    },
    { equals: (one, other) => String(one) === String(other) },
  );
  const install = () => known()?.installs[at()];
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
    // A library has no command that PATH could have.
    if (props.outside && props.outside.bins.length === 0) return "";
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
  // A switch installs the catalog's way and takes the old installation away. Where one is offered,
  // a plain install beside the old installation is not.
  const switches = computed(() => known()?.instances.some((offered) => offered.migrate) ?? false);
  // Asks the question of `offered`, planned for the report on screen.
  const propose = async (key: "install" | "update" | "uninstall" | "migrate", offered: Offer | null | undefined) => {
    const now = offered && !current() ? await offer(props.scanned.report, offered.request) : offered;
    if (now) props.onAsk({ title: t(`confirm.${key}`, { tool: name() }), offers: [now] });
  };
  // The button of an offer: it shows while there is one. `primary`: what the inspector is for, on
  // the accent. One per installation at most.
  const act = (
    key: "install" | "update" | "migrate",
    label: () => string,
    offered: () => Offer | null | undefined,
    testID: string,
    primary: () => boolean = () => false,
    // What a screen reader says when the label is short: `Update to 16.0.0` for `Update`.
    accessibilityLabel?: () => string,
  ) => {
    const shows = computed(() => Boolean(offered()));
    return (
      <>
        {shows() ? (
          <Button
            variant={primary() ? "default" : "outline"}
            size="sm"
            onPress={() => void propose(key, offered())}
            disabled={props.busy}
            accessibilityLabel={accessibilityLabel?.()}
            testID={testID}
          >
            {label()}
          </Button>
        ) : null}
      </>
    );
  };
  // How the installation stands, each fact on its own: its source, then where PATH has it, then the rest.
  const facts = (instance: Instance, index: number) =>
    [
      where(instance),
      newer(index),
      props.tool ? note(props.tool, instance) : "",
      instance.held ? t("latest.held") : ruled(instance),
      instance.latest && !instance.outdated && !instance.held && !instance.rule ? t("latest.current") : "",
    ].filter(Boolean);
  // The same as one line, in a terminal: `Homebrew, on PATH, pinned`.
  const standing = (instance: Instance, index: number) => [sourceName(instance), ...facts(instance, index)].join(t("note.separator"));
  // What the installation's ⋯ menu has: its rules and its uninstall.
  const uninstalls = (index: number) => Boolean(known()?.instances[index]?.uninstall);
  const ruling = (instance: Instance) => rules(instance) && (Boolean(instance.rule) || updatable(instance) || Boolean(instance.version));
  const moreButton = buttonVariants({ variant: "ghost", size: "icon-sm" });
  // The menu is built once per installation: a scan or an update check that ends changes its items,
  // and leaves it open where the user opened it. So each condition is a value of its own, which
  // changes with its answer and not with every scan.
  const menu = (instance: () => Instance, index: number) => {
    const pinned = computed(() => rules(instance()) && instance().rule?.kind === "pin");
    const skipped = computed(() => rules(instance()) && instance().rule?.kind === "skip");
    const skips = computed(() => rules(instance()) && !instance().rule && updatable(instance()));
    const pins = computed(() => rules(instance()) && !instance().rule && Boolean(instance().version));
    const removes = computed(() => uninstalls(index));
    const parted = computed(() => ruling(instance()) && uninstalls(index));
    const rule = (choice: Choice) => () => props.onRule(index, choice);
    return (
      <DropdownMenu
        trigger={
          <View role="button" accessibilityLabel={t("detail.more")} class={moreButton.box} testID={`more-${index}`}>
            {terminal ? <Text class={moreButton.text}>⋯</Text> : <Icon src={ellipsis} />}
          </View>
        }
      >
        {pinned() ? <DropdownMenuItem onSelect={rule("clear")} testID={`unpin-${index}`}>{t("detail.unpin")}</DropdownMenuItem> : null}
        {skipped() ? (
          <DropdownMenuItem onSelect={rule("clear")} testID={`unskip-${index}`}>{t("detail.unskip", { version: instance().rule?.version ?? "" })}</DropdownMenuItem>
        ) : null}
        {skips() ? (
          <DropdownMenuItem onSelect={rule("skip")} testID={`skip-${index}`}>{t("detail.skip", { version: instance().latest ?? "" })}</DropdownMenuItem>
        ) : null}
        {pins() ? (
          <DropdownMenuItem onSelect={rule("pin")} testID={`pin-${index}`}>{t("detail.pin", { version: instance().version ?? "" })}</DropdownMenuItem>
        ) : null}
        {parted() ? <DropdownMenuSeparator /> : null}
        {removes() ? (
          <DropdownMenuItem onSelect={() => void propose("uninstall", known()?.instances[index]?.uninstall)} disabled={props.busy} destructive testID={`uninstall-${index}`}>
            {t("detail.uninstall")}
          </DropdownMenuItem>
        ) : null}
      </DropdownMenu>
    );
  };
  const section = (title: string, content: JSX.Element, cards = false) => (
    <Section title={title} cards={cards}>
      {content}
    </Section>
  );
  // The tool's homepage, or the package's page at its registry.
  const page = computed(() => props.entry?.homepage || props.outside?.page || null);
  const pageLabel = () => t(props.outside || isPackage() ? "outside.page" : "detail.homepage");
  const homepage = (href: string) =>
    terminal ? (
      <Link href={href} testID="homepage">
        <Text class={linkClass}>{pageLabel()}</Text>
      </Link>
    ) : (
      <Link href={href} accessibilityLabel={pageLabel()} class={buttonVariants({ variant: "surface", size: "icon" }).box} testID="homepage">
        <Icon src={globe} />
      </Link>
    );
  // Where the installation is: its command, else the directory of a package without one, else its name.
  const location = (instance: Instance) => {
    const path = instance.path ?? (props.outside ? instance.real_path : null);
    return path ? short(path, props.scanned.report.home) : (instance.package ?? "");
  };
  // One installation: its version and how it stands, where it is, and what Toolup can do with it.
  // It is built once per place in the report, and a scan gives it a new value (see `menu`).
  const installation = (index: number) => {
    const instance = computed<Instance>((before) => props.tool?.instances[index] ?? before!);
    const update = () => (updatable(instance()) ? known()?.instances[index]?.update : null);
    const migrate = () => known()?.instances[index]?.migrate;
    const hasMenu = computed(() => ruling(instance()) || uninstalls(index));
    const offered = computed(() => Boolean(update() || migrate()));
    // A window opens the tool. A terminal app may run on another machine than the user sits at.
    const opens = computed(() => (terminal ? null : (instance().opens?.with ?? null)));
    const openFailure = signal("");
    const open = async () => {
      openFailure.set("");
      try {
        await openInstance(props.scanned.report, id(), index);
      } catch (error) {
        openFailure.set(t("detail.open_failed", { tool: name(), error: error instanceof Error ? error.message : String(error) }));
      }
    };
    const acts = computed(() => offered() || hasMenu());
    // In a window: the version is the card's title, the ⋯ menu at its end; how the installation
    // stands is a row of round tags under it; at the foot, where it is and, at the end, its update.
    if (!terminal)
      return (
        <View class="bg-card rounded-[14px] border-[0.5px] border-border p-4" style={{ gap: 12 }}>
          <View class="flex-row items-center gap-2">
            <View style={{ flex: 1 }}>
              <Lane from={instance().version ?? "?"} to={target(instance())} marked={instance().standing !== "read-only"} size={20} />
            </View>
            {hasMenu() ? menu(instance, index) : null}
          </View>
          {/* A screen reader reads the tags as one line: `Homebrew, on PATH, pinned`. */}
          <View class="flex-row flex-wrap gap-1.5" accessibilityLabel={standing(instance(), index)} testID={`standing-${index}`}>
            <Badge variant="secondary">{sourceName(instance())}</Badge>
            {facts(instance(), index).map((fact) => (
              <Badge variant="secondary">{fact}</Badge>
            ))}
          </View>
          {/* Vite+ downloads a version again on the next run, so Toolup does not uninstall one: the ways out are Vite+'s. */}
          {instance().source === "vite-plus" ? (
            <Text class={terminal ? "text-sm text-muted-foreground" : `${small} text-muted-foreground`}>{t("detail.vite_plus", { tool: name(), component: component() })}</Text>
          ) : null}
          {/* npm and Corepack's shims come with a Node.js: removing one would take Node.js along. */}
          {instance().source === "manager" && instance().manager === "Node.js" ? (
            <Text class={terminal ? "text-sm text-muted-foreground" : `${small} text-muted-foreground`}>{t("detail.with_node", { tool: name() })}</Text>
          ) : null}
          {/* The path keeps 120 points: buttons that leave it less go to a line of their own, at the end. */}
          <View class="flex-row flex-wrap items-center justify-end gap-2">
            <Text
              class="text-xs text-muted-foreground"
              style={{ ...mono, flexGrow: 1, flexShrink: 1, flexBasis: 120, minWidth: 120, numberOfLines: 1, textOverflow: "ellipsis-middle", userSelect: "text" }}
            >
              {location(instance())}
            </Text>
            {offered() || opens() ? (
              <View class="flex-row items-center gap-2">
                {opens() ? (
                  <Button variant="outline" size="sm" onPress={() => void open()} disabled={props.busy} accessibilityLabel={t(`detail.open_${opens()!}_label`, { tool: name() })} testID={`open-${index}`}>
                    {t(`detail.open_${opens()!}`)}
                  </Button>
                ) : null}
                {act("migrate", () => t("detail.migrate"), migrate, `migrate-${index}`)}
                {act(
                  "update",
                  () => t("action.update"),
                  update,
                  `update-${index}`,
                  () => true,
                  () => t("detail.update", { version: instance().latest ?? "" }),
                )}
              </View>
            ) : null}
          </View>
          {openFailure() ? <Text class={`${small} text-destructive`} testID={`open-failure-${index}`}>{openFailure()}</Text> : null}
        </View>
      );
    return (
      <View>
        <View style={{ gap: terminal ? 0 : 8 }}>
          <Lane from={instance().version ?? "?"} to={target(instance())} marked={instance().standing !== "read-only"} size={16} />
          {/* A screen reader reads the badges as one line: `Homebrew, on PATH, pinned`. */}
          {terminal ? (
            <Text class="text-foreground" accessibilityLabel={standing(instance(), index)} testID={`standing-${index}`}>
              {standing(instance(), index)}
            </Text>
          ) : (
            <View class="flex-row flex-wrap gap-1.5" accessibilityLabel={standing(instance(), index)} testID={`standing-${index}`}>
              <Badge variant="secondary">{sourceName(instance())}</Badge>
              {facts(instance(), index).map((fact) => (
                <Badge variant="secondary">{fact}</Badge>
              ))}
            </View>
          )}
          <Text
            class="text-xs text-muted-foreground"
            style={{ ...mono, numberOfLines: 1, textOverflow: "ellipsis-middle", userSelect: "text" }}
          >
            {location(instance())}
          </Text>
        </View>
        {/* Vite+ downloads a version again on the next run, so Toolup does not uninstall one: the ways out are Vite+'s. */}
        {instance().source === "vite-plus" ? (
          <Text class={terminal ? "text-sm text-muted-foreground" : `${small} text-muted-foreground`}>{t("detail.vite_plus", { tool: name(), component: component() })}</Text>
        ) : null}
        {/* npm and Corepack's shims come with a Node.js: removing one would take Node.js along. */}
        {instance().source === "manager" && instance().manager === "Node.js" ? (
          <Text class={terminal ? "text-sm text-muted-foreground" : `${small} text-muted-foreground`}>{t("detail.with_node", { tool: name() })}</Text>
        ) : null}
        {acts() ? (
          <View class="flex-row flex-wrap items-center gap-2">
            {act("update", () => t("detail.update", { version: instance().latest ?? "" }), update, `update-${index}`, () => true)}
            {act("migrate", () => t("detail.migrate"), migrate, `migrate-${index}`)}
            <View style={{ flex: 1 }} />
            {hasMenu() ? menu(instance, index) : null}
          </View>
        ) : null}
      </View>
    );
  };

  const count = computed(() => props.tool?.instances.length ?? 0);
  const installs = computed(() => Boolean(install()?.offer) && !switches());
  return (
    <View style={{ gap: SECTION_GAP }}>
      {terminal ? (
        <View style={{ gap: 0 }}>
          <View class="flex-row items-center gap-3">
            <Text class="text-lg text-foreground" style={{ flex: 1, numberOfLines: 1 }}>{name()}</Text>
            {page() ? homepage(page()!) : null}
          </View>
          {description() ? <Text class="text-sm text-muted-foreground">{description()}</Text> : null}
          {props.mark ? <Text class="text-sm text-foreground" testID="list-mark">{props.mark}</Text> : null}
          {props.busy && <Text class="text-sm text-foreground">{t("detail.busy")}</Text>}
        </View>
      ) : (
        // In a window: the tool's icon, beside it its name over its description, and the homepage
        // button at the end, level with the middle column's buttons.
        // As tall as that button also for a package without a page.
        <View class="flex-row items-center gap-3" style={{ minHeight: 32 }}>
          <ToolIcon id={id()} name={name()} size={HEADER_ICON} />
          {/* Name and description together as tall as the button (32): the row's middle is the
              middle column's buttons'. */}
          <View style={{ flex: 1 }}>
            <Text class="text-sm leading-[18px] text-foreground" style={{ numberOfLines: 1 }}>{name()}</Text>
            {description() ? <Text class="text-xs leading-[14px] font-light text-muted-foreground" style={{ numberOfLines: 1 }}>{description()}</Text> : null}
            {props.busy && <Text class="text-xs leading-[14px] text-foreground">{t("detail.busy")}</Text>}
          </View>
          {page() ? homepage(page()!) : null}
        </View>
      )}

      {props.mark && !terminal ? (
        // Under the header, in line with the text of the cards below.
        <View class="flex-row" style={{ marginTop: -8, paddingLeft: 16 }} testID="list-mark">
          <Badge variant="secondary">{props.mark}</Badge>
        </View>
      ) : null}

      {props.tool && props.finding ? (
        <Alert testID="finding">
          <AlertTitle>{t(`diagnostics.${props.finding.kind}`)}</AlertTitle>
          <AlertDescription class="text-card-foreground">{findingText(props.finding, props.tool, true)}</AlertDescription>
          <AlertDescription>{fix()}</AlertDescription>
        </Alert>
      ) : null}

      {count() > 0
        ? section(
            t("detail.installations"),
            <View style={{ gap: terminal ? 0 : 12 }}>{Array.from({ length: count() }, (_, index) => installation(index))}</View>,
            true,
          )
        : null}

      {props.outside ? <AboutPackage other={props.outside} /> : section(
        t("detail.method"),
        <View style={{ gap: terminal ? 0 : 12 }}>
          {choices() && (
            <RadioGroup axis="vertical" accessibilityLabel={t("detail.method")} testID="methods">
              {choices()!.map((index, place) => (
                <RadioGroupItem
                  checked={at() === place}
                  onChange={() => checked.set({ among: known()!, at: place })}
                  textClass={terminal ? undefined : `${small} text-foreground`}
                  testID={`method-${place}`}
                >
                  {methodName(index, place)}
                </RadioGroupItem>
              ))}
            </RadioGroup>
          )}
          {pending() ? (
            <Text class={`${small} text-foreground`} testID="pending">
              {t("detail.pending", { tool: name(), version: pending()!.version, command: props.entry?.bins[0] ?? id() })}
            </Text>
          ) : null}
          <RecipeNote recipe={recipe()} file={props.entry && !isPackage() ? catalogFile(props.entry.id) : null} picked={choices() !== null} />
          {installs() ? (
            <View class="flex-row justify-end">
              {act("install", () => t(props.tool ? "detail.install_recommended" : "detail.install"), () => install()?.offer, "install", () => !props.tool)}
            </View>
          ) : null}
          {refused() ? <Text class={`${small} text-foreground`}>{refused()}</Text> : null}
        </View>,
      )}

      {props.recent.length > 0 &&
        section(
          t("detail.recent"),
          <View style={{ gap: LINE_GAP }}>
            {props.recent.slice(0, RECENT).map((task, index) => (
              <View class="flex-row items-center gap-3">
                <Button variant="link" onPress={() => props.onOpenTask(task.key)} testID={`recent-${index}`}>
                  {t("detail.recent_task", { action: t(`action.${task.plan.action}`), status: statusName(task.status) })}
                </Button>
                <View style={{ flex: 1 }} />
                {task.ended === null ? null : (
                  <Text class="text-xs text-muted-foreground" style={figures}>{when(task.ended)}</Text>
                )}
              </View>
            ))}
          </View>,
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
 * How Toolup installs the tool here, as rows of a label and its value: the method and why the
 * catalog picked it, with the method's documentation and the tool's file in the catalog's source
 * (`file`). `picked`: the user picks the method above, whose radio names it, so the rows give the
 * reason alone. A recipe Toolup cannot install by says so first.
 */
function RecipeNote(props: { recipe: Recipe | undefined; file: string | null; picked: boolean }) {
  const source = () => props.recipe?.method.source;
  const reason = () => (props.recipe ? local(props.recipe.reason) : "");
  const docs = () => props.recipe?.docs ?? "";
  // A recipe this app cannot read has no instructions to point to, unless the catalog took it back.
  const hasDocs = computed(() => Boolean(props.recipe?.docs && (props.recipe.withdrawn || source() !== "needsnewerapp")));
  const file = computed(() => props.file);
  const links = computed(() => hasDocs() || Boolean(file()));
  // What stands in the way of installing by the recipe, when something does.
  const status = (): { text: string; destructive?: boolean } | null => {
    if (!props.recipe || source() === "unsupported" || source() === "unavailable") return { text: t("detail.no_recipe") };
    if (props.recipe.withdrawn) return { text: t("detail.withdrawn"), destructive: true };
    if (source() === "needsnewerapp") return { text: t("detail.newer_app") };
    if (byHand(props.recipe)) return { text: t("detail.by_hand") };
    return null;
  };
  // The reason the catalog gives, or why it took the recipe back.
  const why = computed(() => {
    if (!props.recipe || source() === "needsnewerapp") return "";
    return props.recipe.withdrawn ? local(props.recipe.withdrawn) : reason();
  });
  const explains = computed(() => why() !== "" || links());
  const method = () => (status() || props.picked ? "" : t(`source.${source() as Source}`));
  const row = (label: string, value: JSX.Element) => (
    <Row label={label} width={52}>
      {value}
    </Row>
  );
  // Which rows show follows the recipe: a newer catalog may change it under the selected tool.
  return (
    <View style={{ gap: terminal ? 0 : 8 }}>
      {status() ? <Text class={status()!.destructive ? `${small} text-destructive` : `${small} text-foreground`}>{status()!.text}</Text> : null}
      {method() ? row(t("detail.method_label"), <Text class={`${small} text-foreground`}>{method()}</Text>) : null}
      {explains()
        ? row(
            t("detail.why"),
            <>
              {why() ? <Text class={`${small} text-foreground`}>{why()}</Text> : null}
              {links() && (
                <View class="flex-row flex-wrap" style={{ gap: terminal ? 2 : 16 }}>
                  {hasDocs() && <External href={docs()} label={t("detail.docs")} />}
                  {file() && <External href={file()!} label={t("detail.catalog_file")} testID="catalog-file" />}
                </View>
              )}
            </>,
          )
        : null}
    </View>
  );
}

/** A link that leaves the app, with an arrow after it in a window. */
function External(props: { href: string; label: string; testID?: string }) {
  return (
    <Link href={props.href} testID={props.testID} class="flex-row items-center gap-1">
      <Text class={terminal ? linkClass : `${small} text-foreground underline underline-offset-4 decoration-border`}>{props.label}</Text>
      {terminal ? null : <Icon src={arrowUpRight} size={14} color="muted-foreground" />}
    </Link>
  );
}
