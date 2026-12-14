// The app's one page: what the scan found, what can be updated or installed, what is wrong with
// the installations, the tasks, and the settings.
import { computed, Image, platform, Scroll, signal, Text, token, View } from "nsh";
import { Button, DataTable, Input, Tab, Tabs } from "nsh/base";
import type { DataTableCell } from "nsh/base";
import { t } from "nsh/i18n";
import { Confirm } from "./Confirm";
import type { Ask } from "./Confirm";
import { byHand, check, fromOtherSource, leading, lookForCatalog, offer, scan, setRule, updatable } from "./core";
import { createSelfUpdate } from "./selfUpdate";
import { UpdateCard } from "./AppUpdate";
import type { Choice, Instance, Offer, Scan, Source, Tool, ToolReport } from "./core";
import { Detail } from "./Detail";
import iconAll from "./icons/all.svg";
import iconAvailable from "./icons/available.svg";
import iconDiagnostics from "./icons/diagnostics.svg";
import iconOtherSource from "./icons/other_source.svg";
import iconOutside from "./icons/outside.svg";
import iconSettings from "./icons/settings.svg";
import iconTasks from "./icons/tasks.svg";
import iconUpdates from "./icons/updates.svg";
import { MirrorQuestion } from "./MirrorQuestion";
import { Settings } from "./Settings";
import { TaskPanel } from "./TaskPanel";
import { createTasks } from "./tasks";
import { buttonClass, findingText, idleButtonClass, inputClass, local, matches, note, primaryButtonClass, primaryTextClass, ROW, sourceName, tableClasses, tableStyle } from "./text";
import { ToolIcon } from "./ToolIcon";
import { figures, hold, Lane, target, versionText } from "./Version";

type ToolView = "all" | "updates" | "other_source";
type ViewName = ToolView | "diagnostics" | "available" | "outside" | "tasks" | "settings";

const terminal = platform.idiom === "terminal";
const icons = {
  all: iconAll,
  updates: iconUpdates,
  other_source: iconOtherSource,
  diagnostics: iconDiagnostics,
  available: iconAvailable,
  outside: iconOutside,
  tasks: iconTasks,
  settings: iconSettings,
};
const HOUR = 60 * 60 * 1000;

export function Installed() {
  const scanned = signal<Scan | null>(null);
  const scanning = signal(true);
  const checking = signal(false);
  const failure = signal<string | null>(null);
  const checkFailure = signal<string | null>(null);
  const ruleFailure = signal<string | null>(null);
  const view = signal<ViewName>("all");
  const query = signal("");
  const selected = signal<string | null>(null);
  const ask = signal<Ask | null>(null);

  // Scans, shows what the scan found, then asks the sources for their latest versions. A scan
  // that starts later takes over.
  let latest = 0;
  async function refresh() {
    const mine = ++latest;
    scanning.set(true);
    failure.set(null);
    let found: Scan;
    try {
      found = await scan();
    } catch (error) {
      if (mine === latest) {
        failure.set(String(error));
        scanning.set(false);
      }
      return;
    }
    if (mine !== latest) return;
    scanned.set(found);
    scanning.set(false);
    checking.set(true);
    checkFailure.set(null);
    try {
      const report = await check(found.report);
      if (mine === latest) scanned.set({ ...found, report });
    } catch (error) {
      if (mine === latest) checkFailure.set(String(error));
    } finally {
      if (mine === latest) checking.set(false);
    }
  }
  void refresh();
  // A newer catalog changes what a scan looks for: the app scans again with it. A look that
  // fails changes nothing here, and the settings page says why it failed.
  const lookFor = (ask: "start" | "daily") =>
    void lookForCatalog(ask).then(
      (looked) => {
        if (looked.updated) void refresh();
      },
      () => {},
    );
  lookFor("start");
  // The core asks the address when its last look is a day old.
  setInterval(() => lookFor("daily"), HOUR);
  // A newer Toolup: the card at the foot of the sidebar shows it.
  const selfUpdate = createSelfUpdate();
  selfUpdate.checkDaily();
  // A task changes what is installed, however it ends.
  const tasks = createTasks(() => void refresh());

  const report = () => scanned()?.report;
  const home = () => report()?.home ?? "";
  const tools = computed(() => report()?.tools ?? []);
  const others = computed(() => report()?.others ?? []);
  // The catalog's recipe for this platform.
  const recipeHere = (entry: Tool) => entry.recipes.find((recipe) => recipe.platforms.includes(report()!.platform));
  // The tools not installed, without those that do not run on this platform.
  const available = computed(() => {
    const installed = new Set(tools().map((tool) => tool.id));
    const entries = [...(scanned()?.catalog.values() ?? [])].filter(
      (entry) => !installed.has(entry.id) && recipeHere(entry)?.method.source !== "unavailable",
    );
    return entries.sort((a, b) => a.name.localeCompare(b.name));
  });
  const views = computed(() => ({
    all: tools(),
    updates: tools().filter((tool) => tool.instances.some(updatable)),
    other_source: tools().filter((tool) => tool.instances.some((instance) => fromOtherSource(tool, instance))),
  }));
  // What the scan found wrong with the installations, each finding with its tool.
  const found = computed(() =>
    (report()?.findings ?? []).flatMap((finding) => {
      const tool = tools().find((tool) => tool.id === finding.tool);
      return tool ? [{ finding, tool }] : [];
    }),
  );
  const toolView = (): ToolView | null => {
    const name = view();
    return name === "all" || name === "updates" || name === "other_source" ? name : null;
  };
  const shown = computed(() => {
    const name = toolView();
    return name ? views()[name].filter((tool) => matches(tool.name, query())) : [];
  });
  const shownAvailable = computed(() => available().filter((entry) => matches(entry.name, query())));
  const shownOthers = computed(() => others().filter((other) => matches(other.name, query())));
  const shownFound = computed(() => (view() === "diagnostics" ? found().filter((entry) => matches(entry.tool.name, query())) : []));
  const detail = computed(() => [...shown(), ...shownFound().map((entry) => entry.tool)].find((tool) => tool.id === selected()) ?? null);
  // The finding about the selected tool, in every view that shows the tool.
  const detailFinding = computed(() => found().find((entry) => entry.tool.id === detail()?.id)?.finding ?? null);
  const detailEntry = computed(() => (view() === "available" ? shownAvailable().find((entry) => entry.id === selected()) : undefined));

  // The installation a row is about: in Updates the one to update, else the one PATH resolves to.
  const rowInstance = (tool: ToolReport): Instance => (view() === "updates" && tool.instances.find(updatable)) || leading(tool);
  // How many times the tool is installed, when more than once.
  const copies = (tool: ToolReport) => (tool.instances.length > 1 ? t("note.copies", { count: tool.instances.length }) : "");
  const rows = computed(() =>
    shown().map((tool) => {
      const instance = rowInstance(tool);
      return {
        tool: [tool.name, copies(tool)].filter(Boolean).join(" "),
        version: versionText(instance),
        source: [sourceName(instance), note(tool, instance)].filter(Boolean).join(t("note.separator")),
      };
    }),
  );
  const method = (entry: Tool) => {
    const recipe = recipeHere(entry);
    const source = recipe?.method.source;
    if (!source || source === "unsupported" || source === "unavailable") return t("available.unsupported");
    if (recipe.withdrawn) return t("available.withdrawn");
    if (byHand(recipe)) return t("available.by_hand");
    return source === "needsnewerapp" ? t("available.newer_app") : t(`source.${source as Source}`);
  };
  const availableRows = computed(() =>
    shownAvailable().map((entry) => ({ tool: entry.name, method: method(entry), description: local(entry.description) })),
  );
  const foundRows = computed(() =>
    shownFound().map(({ finding, tool }) => ({ finding: t(`diagnostics.${finding.kind}`), tool: tool.name, installations: findingText(finding, tool) })),
  );
  const otherRows = computed(() =>
    shownOthers().map((other) => ({ package: other.name, version: other.version ?? "", source: sourceName(other) })),
  );

  const summary = () => {
    const found = scanned();
    if (failure()) return t("installed.failed", { error: failure()! });
    if (!found) return t("installed.scanning");
    const text = t("installed.summary", {
      tools: tools().length,
      instances: tools().reduce((count, tool) => count + tool.instances.length, 0),
      seconds: (found.report.elapsed_ms / 1000).toFixed(1),
    });
    return checking() ? `${text}${t("note.separator")}${t("installed.checking")}` : text;
  };

  // Every update Toolup can run, in one question.
  async function updateAll() {
    const current = report();
    if (!current) return;
    const requests = views().updates.flatMap((tool) =>
      tool.instances.flatMap((instance, index) => (updatable(instance) ? [{ action: "update" as const, tool: tool.id, instance: index }] : [])),
    );
    const offers = (await Promise.all(requests.map((request) => offer(current, request)))).filter((offer): offer is Offer => offer !== null);
    if (offers.length > 0) ask.set({ title: t("confirm.update_all", { count: offers.length }), offers });
  }

  // The core keeps the rule and gives the report back with it. A scan that ended meanwhile has
  // a report from before the rule: scan again.
  async function rule(tool: string, instance: number, choice: Choice) {
    const found = scanned();
    if (!found) return;
    ruleFailure.set(null);
    try {
      const report = await setRule(found.report, tool, instance, choice);
      if (scanned() === found) scanned.set({ ...found, report });
      else void refresh();
    } catch (error) {
      ruleFailure.set(String(error));
    }
  }

  // `path`: the user's answer to the offer to put the bin directory on PATH, for the plans that made it.
  function confirmed(path: boolean | null) {
    const asked = ask();
    const current = report();
    ask.set(null);
    if (!asked || !current) return;
    view.set("tasks");
    const answered = (offer: Offer) => (offer.plan.path && path !== null ? { ...offer, request: { ...offer.request, path } } : offer);
    void tasks.run(current, asked.offers.map(answered));
  }

  // What a view is called with its count: a tab's text in a terminal, what a screen reader says
  // of a line of the sidebar in a window.
  const labels: Record<ViewName, () => string> = {
    all: () => t("view.all", { count: tools().length }),
    updates: () => t("view.updates", { count: views().updates.length }),
    other_source: () => t("view.other_source", { count: views().other_source.length }),
    diagnostics: () => t("view.diagnostics", { count: found().length }),
    available: () => t("view.available", { count: available().length }),
    outside: () => t("view.outside", { count: others().length }),
    tasks: () => (tasks.active().length > 0 ? t("view.tasks", { count: tasks.active().length }) : t("view.tasks_idle")),
    settings: () => t("view.settings"),
  };
  const counts: Record<ViewName, () => number | null> = {
    all: () => tools().length,
    updates: () => views().updates.length,
    other_source: () => views().other_source.length,
    diagnostics: () => found().length,
    available: () => available().length,
    outside: () => others().length,
    tasks: () => (tasks.active().length > 0 ? tasks.active().length : null),
    settings: () => null,
  };
  // The counts of what waits for the user stand on the accent: updates to run, tasks running.
  const waits = (name: ViewName) => (name === "updates" || name === "tasks") && (counts[name]() ?? 0) > 0;
  // A view's texts are read inside its tab: a scan that changes a count changes the text and
  // keeps the tab's view, so a press on its way to the tab when the scan ends still lands.
  const tab = (name: ViewName) => (
    <Tab selected={view() === name} onPress={() => view.set(name)} class="px-3 py-1" testID={`view-${name}`}>
      <Text class="text-foreground" style={{ fontWeight: view() === name ? "700" : "400" }}>{labels[name]()}</Text>
    </Tab>
  );
  const item = (name: ViewName) => (
    <Tab
      selected={view() === name}
      onPress={() => view.set(name)}
      accessibilityLabel={labels[name]()}
      class="flex-row items-center rounded-md selected:bg-sidebar-accent"
      style={{ height: 30, paddingLeft: 8, paddingRight: 6, gap: 8 }}
      testID={`view-${name}`}
    >
      <Image src={icons[name]} style={{ width: 16, height: 16, tintColor: token(view() === name ? "sidebar-foreground" : "muted-foreground") }} />
      <Text class="text-sidebar-foreground" style={{ flex: 1, numberOfLines: 1, fontWeight: view() === name ? "600" : "400" }}>
        {t(`nav.${name}`)}
      </Text>
      <View class={waits(name) ? "bg-sidebar-primary rounded-full" : ""} style={{ minWidth: 22, paddingHorizontal: 6, alignItems: "center" }}>
        <Text class={waits(name) ? "text-sidebar-primary-foreground" : "text-muted-foreground"} style={{ ...figures, fontSize: 12, fontWeight: waits(name) ? "600" : "400" }}>
          {counts[name]() ?? ""}
        </Text>
      </View>
    </Tab>
  );
  const divider = () => <View class="bg-sidebar-border" style={{ height: 1, marginVertical: 8, marginHorizontal: 6 }} />;
  // The cells of the tools' table. The name leads, with the tool's mark in a window, the version is
  // figures, and the rest is quiet: the one color is on the part of a version that an update changes.
  const cell = (value: DataTableCell) => {
    const tool = shown()[value.row];
    if (!tool) return <Text class="text-foreground">{value.text}</Text>;
    const instance = rowInstance(tool);
    if (value.key === "tool") {
      return (
        <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
          {terminal ? null : <ToolIcon id={tool.id} name={tool.name} size={16} />}
          <Text class="text-foreground" style={{ fontWeight: "600", numberOfLines: 1 }}>{tool.name}</Text>
          {copies(tool) ? <Text class="text-muted-foreground" style={{ numberOfLines: 1 }}>{copies(tool)}</Text> : null}
        </View>
      );
    }
    if (value.key === "version") {
      return (
        <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
          <Lane from={instance.version ?? ""} to={target(instance)} marked={instance.standing !== "read-only"} />
          {hold(instance) ? <Text class="text-muted-foreground" style={{ numberOfLines: 1 }}>{hold(instance)}</Text> : null}
        </View>
      );
    }
    return <Text class="text-muted-foreground" style={{ numberOfLines: 1 }}>{value.text}</Text>;
  };
  // The cells of the table of the tools not installed, in a window: the name as in the tools' table.
  const availableCell = (value: DataTableCell) => {
    const entry = shownAvailable()[value.row];
    if (!entry || value.key !== "tool") return <Text class="text-muted-foreground" style={{ numberOfLines: 1 }}>{value.text}</Text>;
    return (
      <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
        <ToolIcon id={entry.id} name={entry.name} size={16} />
        <Text class="text-foreground" style={{ fontWeight: "600", numberOfLines: 1 }}>{entry.name}</Text>
      </View>
    );
  };
  const empty = () => <Text class="text-muted-foreground">{scanned() ? t("installed.empty") : ""}</Text>;
  const select = (ids: string[]) => (event: { selection?: { row?: number | null } | null }) => {
    const row = event.selection?.row;
    selected.set(row == null ? null : (ids[row] ?? null));
  };

  const lists = () => view() !== "tasks" && view() !== "settings";
  const search = () => (
    <Input
      value={query()}
      onChange={(event) => query.set(event.value)}
      placeholder={t("installed.search")}
      class={inputClass}
      style={terminal ? { flex: 1, minWidth: 160 } : { width: 260 }}
    />
  );
  const rescan = () => (
    <Button onPress={() => void refresh()} disabled={scanning() || checking()} class={buttonClass} testID="rescan">
      <Text class={scanning() || checking() ? "text-muted-foreground" : "text-foreground"}>{t("installed.rescan")}</Text>
    </Button>
  );
  // The one act of the Updates view.
  const all = () => (
    <Button
      onPress={() => void updateAll()}
      disabled={tasks.active().length > 0}
      class={tasks.active().length > 0 ? idleButtonClass : primaryButtonClass}
      testID="update-all"
    >
      <Text class={tasks.active().length > 0 ? "text-muted-foreground" : primaryTextClass} style={{ fontWeight: "700" }}>
        {t("updates.all")}
      </Text>
    </Button>
  );
  // A scan gives the selected tool a new value. The inspector is built once per selected tool,
  // so that the end of a scan changes its texts and keeps where the user scrolled it to.
  const picked = computed(() => detail()?.id ?? detailEntry()?.id ?? null);
  const inspector = () => (
    <View style={{ flex: 1 }}>
      {picked() !== null ? (
        <Scroll style={{ flex: 1 }}>
          <Detail
            entry={detailEntry() ?? scanned()?.catalog.get(detail()?.id ?? "")}
            tool={detail()}
            finding={detailFinding()}
            scanned={scanned()!}
            busy={tasks.active().some((task) => task.plan.tool === selected())}
            recent={tasks.of(selected() ?? "")}
            onAsk={(asked) => ask.set(asked)}
            onRule={(instance, choice) => {
              const tool = detail();
              if (tool) void rule(tool.id, instance, choice);
            }}
            onOpenTask={(key) => {
              tasks.pick(key);
              view.set("tasks");
            }}
          />
        </Scroll>
      ) : (
        <Text class="text-muted-foreground">{t("installed.pick")}</Text>
      )}
    </View>
  );

  return (
    <View
      class="flex-1 bg-background"
      style={{
        paddingTop: "env(safe-area-inset-top)",
        paddingRight: "env(safe-area-inset-right)",
        paddingBottom: "env(safe-area-inset-bottom)",
        paddingLeft: "env(safe-area-inset-left)",
      }}
    >
      <View class="flex-1" style={{ flexDirection: terminal ? "column" : "row" }}>
        {!terminal && (
          // The views down the left of a window: what is on this machine, what the catalog adds,
          // and at the foot the app's own two.
          <View class="bg-sidebar border-sidebar-border" style={{ width: 212, padding: 12, borderRightWidth: 1 }}>
            <Text class="text-sidebar-foreground" style={{ fontSize: 17, fontWeight: "700", paddingHorizontal: 10, paddingTop: 4, paddingBottom: 12 }}>
              Toolup
            </Text>
            <Tabs orientation="vertical" accessibilityLabel={t("installed.views")} style={{ flex: 1, gap: 2 }}>
              {item("all")}
              {item("updates")}
              {item("other_source")}
              {item("diagnostics")}
              {divider()}
              {item("available")}
              {item("outside")}
              <View style={{ flex: 1 }} />
              {selfUpdate.found() ? <UpdateCard update={selfUpdate} /> : null}
              {item("tasks")}
              {item("settings")}
            </Tabs>
          </View>
        )}
        <View class="flex-1" style={{ padding: terminal ? 0 : 16, gap: terminal ? 0 : 12 }}>
          {terminal ? (
            <View style={{ flexDirection: "row", alignItems: "center", gap: 16 }}>
              <Text class="text-foreground" style={{ fontSize: 20, fontWeight: "700" }}>Toolup</Text>
              <Text class="text-muted-foreground" style={{ flex: 1, numberOfLines: 1 }}>{summary()}</Text>
              {rescan()}
            </View>
          ) : (
            <View style={{ flexDirection: "row", alignItems: "baseline", gap: 12 }}>
              <Text class="text-foreground" style={{ fontSize: 20, fontWeight: "700" }}>{t(`nav.${view()}`)}</Text>
              <Text class={failure() ? "text-destructive" : "text-muted-foreground"} style={{ flex: 1, numberOfLines: 1 }}>
                {lists() || failure() ? summary() : ""}
              </Text>
            </View>
          )}

          {terminal ? (
            <View style={{ flexDirection: "row", alignItems: "center", gap: 16, flexWrap: "wrap" }}>
              <Tabs orientation="horizontal" accessibilityLabel={t("installed.views")} class="flex-row" style={{ gap: 4, flexWrap: "wrap" }}>
                {tab("all")}
                {tab("updates")}
                {tab("other_source")}
                {tab("diagnostics")}
                {tab("available")}
                {tab("outside")}
                {tab("tasks")}
                {tab("settings")}
              </Tabs>
              {lists() && search()}
            </View>
          ) : (
            lists() && (
              <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
                {search()}
                <View style={{ flex: 1 }} />
                {view() === "updates" && views().updates.length > 0 && all()}
                {rescan()}
              </View>
            )
          )}

          {view() === "updates" && (
            <View style={{ gap: 0 }}>
              <View style={{ flexDirection: "row", alignItems: "center", gap: 16 }}>
                <Text class="text-muted-foreground" style={{ flex: 1, numberOfLines: 1 }}>
                  {checking() ? t("installed.checking") : report()?.checked ? t("updates.hint") : ""}
                </Text>
                {terminal && views().updates.length > 0 && all()}
              </View>
              {[...(report()?.problems ?? []), ...(checkFailure() ? [checkFailure()!] : [])].map((problem) => (
                <Text class="text-destructive" style={{ userSelect: "text" }}>{t("updates.problem", { problem })}</Text>
              ))}
            </View>
          )}
          {view() === "diagnostics" && scanned() ? (
            <Text class="text-muted-foreground" style={{ numberOfLines: 1 }}>{t(found().length > 0 ? "diagnostics.hint" : "diagnostics.none")}</Text>
          ) : null}
          {tasks.failure() ? <Text class="text-destructive">{t("tasks.failure", { error: tasks.failure()! })}</Text> : null}
          {ruleFailure() ? <Text class="text-destructive" style={{ userSelect: "text" }}>{t("rules.failure", { error: ruleFailure()! })}</Text> : null}

          {view() === "tasks" ? (
            <TaskPanel tasks={tasks} home={home()} report={report()} onAsk={(asked) => ask.set(asked)} />
          ) : view() === "settings" ? (
            <Settings home={home()} update={selfUpdate} onChanged={() => void refresh()} />
          ) : (
            <View class="flex-1">
              {view() === "outside" ? (
                <DataTable
                  columns={[
                    { key: "package", title: t("column.package"), width: 240, grow: 1 },
                    { key: "version", title: t("column.version"), width: 140, cellClass: "text-muted-foreground" },
                    { key: "source", title: t("column.source"), width: 140, cellClass: "text-muted-foreground" },
                  ]}
                  data={otherRows()}
                  classes={tableClasses}
                  rowHeight={ROW}
                  testID="others"
                  accessibilityLabel={t("view.outside", { count: others().length })}
                  empty={empty()}
                  style={tableStyle}
                />
              ) : view() === "diagnostics" ? (
                <DataTable
                  columns={[
                    { key: "finding", title: t("column.finding"), width: 200 },
                    { key: "tool", title: t("column.tool"), width: 120 },
                    { key: "installations", title: t("detail.installations"), width: 200, grow: 1, cellClass: "text-muted-foreground" },
                  ]}
                  data={foundRows()}
                  classes={tableClasses}
                  rowHeight={ROW}
                  columnSelectable={false}
                  selection={detail() ? { row: shownFound().findIndex((entry) => entry.tool === detail()) } : null}
                  onSelectionChange={select(shownFound().map((entry) => entry.tool.id))}
                  testID="findings"
                  accessibilityLabel={t("view.diagnostics", { count: found().length })}
                  empty={found().length > 0 ? empty() : <Text class="text-muted-foreground" />}
                  style={tableStyle}
                />
              ) : view() === "available" ? (
                <DataTable
                  columns={[
                    { key: "tool", title: t("column.tool"), width: terminal ? 132 : 164 },
                    { key: "method", title: t("column.method"), width: 144, cellClass: "text-muted-foreground" },
                    { key: "description", title: t("column.description"), width: 220, grow: 1, cellClass: "text-muted-foreground" },
                  ]}
                  data={availableRows()}
                  classes={tableClasses}
                  rowHeight={ROW}
                  renderCell={terminal ? undefined : availableCell}
                  columnSelectable={false}
                  selection={detailEntry() ? { row: shownAvailable().indexOf(detailEntry()!) } : null}
                  onSelectionChange={select(shownAvailable().map((entry) => entry.id))}
                  testID="available"
                  accessibilityLabel={t("view.available", { count: available().length })}
                  empty={empty()}
                  style={tableStyle}
                />
              ) : (
                <DataTable
                  columns={[
                    { key: "tool", title: t("column.tool"), width: 180, grow: 1 },
                    { key: "version", title: t("column.version"), width: 168 },
                    { key: "source", title: t("column.source"), width: 160, grow: 1 },
                  ]}
                  data={rows()}
                  classes={tableClasses}
                  rowHeight={ROW}
                  renderCell={cell}
                  columnSelectable={false}
                  selection={detail() ? { row: shown().indexOf(detail()!) } : null}
                  onSelectionChange={select(shown().map((tool) => tool.id))}
                  testID="tools"
                  accessibilityLabel={t("installed.title")}
                  empty={empty()}
                  style={tableStyle}
                />
              )}
              {terminal && view() !== "outside" && (
                // In a terminal the selected tool is under the table: half the height once one is selected.
                <View class="rounded-md border border-border" style={{ flex: picked() !== null ? 1 : undefined, padding: 12 }}>
                  {inspector()}
                </View>
              )}
            </View>
          )}
        </View>
        {!terminal && lists() && view() !== "outside" && (
          // In a window the selected tool has the right of it, top to bottom.
          <View class="bg-card border-border" style={{ width: 340, padding: 16, borderLeftWidth: 1 }}>
            {inspector()}
          </View>
        )}
      </View>
      <Confirm ask={ask()} home={home()} onConfirm={confirmed} onCancel={() => ask.set(null)} />
      <MirrorQuestion onAnswer={() => void refresh()} />
    </View>
  );
}
