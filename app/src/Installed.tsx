// The app's one page: what the scan found, what can be updated or installed, what is wrong with
// the installations, the tasks, and the settings.
import { computed, platform, Scroll, signal, Text, View } from "nsh";
import { Button, DataTable, Input, Tab, Tabs } from "nsh/base";
import { t } from "nsh/i18n";
import { Confirm } from "./Confirm";
import type { Ask } from "./Confirm";
import { check, fromOtherSource, leading, lookForCatalog, offer, scan, setRule, updatable } from "./core";
import type { Choice, Instance, Offer, Scan, Source, Tool, ToolReport } from "./core";
import { Detail } from "./Detail";
import { MirrorQuestion } from "./MirrorQuestion";
import { Settings } from "./Settings";
import { TaskPanel } from "./TaskPanel";
import { createTasks } from "./tasks";
import { buttonClass, findingText, local, matches, note, short, sourceName, tableClasses } from "./text";

type ToolView = "all" | "updates" | "other_source";
type ViewName = ToolView | "diagnostics" | "available" | "outside" | "tasks" | "settings";

const terminal = platform.idiom === "terminal";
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
  // A task changes what is installed, however it ends.
  const tasks = createTasks(() => void refresh());

  const report = () => scanned()?.report;
  const home = () => report()?.home ?? "";
  const tools = computed(() => report()?.tools ?? []);
  const others = computed(() => report()?.others ?? []);
  const available = computed(() => {
    const installed = new Set(tools().map((tool) => tool.id));
    const entries = [...(scanned()?.catalog.values() ?? [])].filter((entry) => !installed.has(entry.id));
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
  const latestText = (instance: Instance) => {
    if (instance.held) return t("latest.held");
    if (instance.rule?.kind === "pin") return t("latest.pinned");
    if (instance.rule?.kind === "skip") return t("latest.skipped", { version: instance.rule.version });
    if (instance.outdated) return instance.latest ?? "";
    return instance.latest ? t("latest.current") : "";
  };
  const rows = computed(() =>
    shown().map((tool) => {
      const instance = rowInstance(tool);
      const more = tool.instances.length - 1;
      return {
        tool: tool.name,
        version: instance.version ?? "",
        latest: latestText(instance),
        source: sourceName(instance),
        note: [note(tool, instance), more > 0 ? t("note.more", { count: more }) : ""].filter(Boolean).join(t("note.separator")),
        path: instance.path ? short(instance.path, home()) : t("detail.not_on_path"),
      };
    }),
  );
  const method = (entry: Tool) => {
    const recipe = entry.recipes.find((recipe) => recipe.platforms.includes(report()!.platform));
    const source = recipe?.method.source;
    if (!source || source === "unsupported") return t("available.unsupported");
    if (recipe.withdrawn) return t("available.withdrawn");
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

  // `label` is read inside the tab: a scan that changes a count changes the tab's text and keeps
  // its view, so a press on its way to the tab when the scan ends still lands.
  const tab = (name: ViewName, label: () => string) => (
    <Tab selected={view() === name} onPress={() => view.set(name)} class="px-3 py-1">
      <Text class="text-foreground" style={{ fontWeight: view() === name ? "700" : "400" }}>{label()}</Text>
    </Tab>
  );
  const empty = () => <Text class="text-muted-foreground">{scanned() ? t("installed.empty") : ""}</Text>;
  const select = (ids: string[]) => (event: { selection?: { row?: number | null } | null }) => {
    const row = event.selection?.row;
    selected.set(row == null ? null : (ids[row] ?? null));
  };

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
      <View class="flex-1" style={{ padding: terminal ? 0 : 16, gap: terminal ? 0 : 12 }}>
        <View style={{ flexDirection: "row", alignItems: "center", gap: 16 }}>
          <Text class="text-foreground" style={{ fontSize: 20, fontWeight: "700" }}>Toolup</Text>
          <Text class="text-muted-foreground" style={{ flex: 1, numberOfLines: 1 }}>{summary()}</Text>
          <Button onPress={() => void refresh()} disabled={scanning() || checking()} class={buttonClass} testID="rescan">
            <Text class="text-foreground">{t("installed.rescan")}</Text>
          </Button>
        </View>

        <View style={{ flexDirection: "row", alignItems: "center", gap: 16, flexWrap: "wrap" }}>
          <Tabs orientation="horizontal" accessibilityLabel={t("installed.views")} class="flex-row" style={{ gap: 4, flexWrap: "wrap" }}>
            {tab("all", () => t("view.all", { count: tools().length }))}
            {tab("updates", () => t("view.updates", { count: views().updates.length }))}
            {tab("other_source", () => t("view.other_source", { count: views().other_source.length }))}
            {tab("diagnostics", () => t("view.diagnostics", { count: found().length }))}
            {tab("available", () => t("view.available", { count: available().length }))}
            {tab("outside", () => t("view.outside", { count: others().length }))}
            {tab("tasks", () => (tasks.active().length > 0 ? t("view.tasks", { count: tasks.active().length }) : t("view.tasks_idle")))}
            {tab("settings", () => t("view.settings"))}
          </Tabs>
          {view() !== "tasks" && view() !== "settings" && (
            <Input
              value={query()}
              onChange={(event) => query.set(event.value)}
              placeholder={t("installed.search")}
              class="px-2 py-1 rounded-md border border-border text-foreground"
              style={{ flex: 1, minWidth: 160 }}
            />
          )}
        </View>

        {view() === "updates" && (
          <View style={{ gap: 0 }}>
            <View style={{ flexDirection: "row", alignItems: "center", gap: 16 }}>
              <Text class="text-muted-foreground" style={{ flex: 1, numberOfLines: 1 }}>
                {checking() ? t("installed.checking") : report()?.checked ? t("updates.hint") : ""}
              </Text>
              {views().updates.length > 0 && (
                <Button onPress={() => void updateAll()} disabled={tasks.active().length > 0} class={buttonClass} testID="update-all">
                  <Text class="text-foreground">{t("updates.all")}</Text>
                </Button>
              )}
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
          <Settings home={home()} onChanged={() => void refresh()} />
        ) : (
          <View class="flex-1" style={{ flexDirection: terminal ? "column" : "row", gap: terminal ? 0 : 12 }}>
            {view() === "outside" ? (
              <DataTable
                columns={[
                  { key: "package", title: t("column.package"), width: 240, grow: 1 },
                  { key: "version", title: t("column.version"), width: 140 },
                  { key: "source", title: t("column.source"), width: 140 },
                ]}
                data={otherRows()}
                classes={tableClasses}
                testID="others"
                accessibilityLabel={t("view.outside", { count: others().length })}
                empty={empty()}
                style={{ flex: 1 }}
              />
            ) : view() === "diagnostics" ? (
              <DataTable
                columns={[
                  { key: "finding", title: t("column.finding"), width: 216 },
                  { key: "tool", title: t("column.tool"), width: 132 },
                  { key: "installations", title: t("detail.installations"), width: 240, grow: 1 },
                ]}
                data={foundRows()}
                classes={tableClasses}
                columnSelectable={false}
                selection={detail() ? { row: shownFound().findIndex((entry) => entry.tool === detail()) } : null}
                onSelectionChange={select(shownFound().map((entry) => entry.tool.id))}
                testID="findings"
                accessibilityLabel={t("view.diagnostics", { count: found().length })}
                empty={found().length > 0 ? empty() : <Text class="text-muted-foreground" />}
                style={{ flex: terminal ? 1 : 2 }}
              />
            ) : view() === "available" ? (
              <DataTable
                columns={[
                  { key: "tool", title: t("column.tool"), width: 132 },
                  { key: "method", title: t("column.method"), width: 144 },
                  { key: "description", title: t("column.description"), width: 240, grow: 1 },
                ]}
                data={availableRows()}
                classes={tableClasses}
                columnSelectable={false}
                selection={detailEntry() ? { row: shownAvailable().indexOf(detailEntry()!) } : null}
                onSelectionChange={select(shownAvailable().map((entry) => entry.id))}
                testID="available"
                accessibilityLabel={t("view.available", { count: available().length })}
                empty={empty()}
                style={{ flex: terminal ? 1 : 2 }}
              />
            ) : (
              <DataTable
                columns={[
                  { key: "tool", title: t("column.tool"), width: 132 },
                  { key: "version", title: t("column.version"), width: 96 },
                  { key: "latest", title: t("column.latest"), width: 96 },
                  { key: "source", title: t("column.source"), width: 128 },
                  { key: "note", title: t("column.note"), width: 152 },
                  { key: "path", title: t("column.path"), width: 200, grow: 1 },
                ]}
                data={rows()}
                classes={tableClasses}
                columnSelectable={false}
                selection={detail() ? { row: shown().indexOf(detail()!) } : null}
                onSelectionChange={select(shown().map((tool) => tool.id))}
                testID="tools"
                accessibilityLabel={t("installed.title")}
                empty={empty()}
                style={{ flex: terminal ? 1 : 2 }}
              />
            )}
            {view() !== "outside" && (
              // Beside the table in a window. In a terminal, under it: half the height once a tool is selected.
              <View
                class="rounded-md border border-border"
                style={{ flex: terminal ? (detail() || detailEntry() ? 1 : undefined) : 1, padding: 12 }}
              >
                {detail() || detailEntry() ? (
                  <Scroll style={{ flex: 1 }}>
                    <Detail
                      entry={detailEntry() ?? scanned()!.catalog.get(detail()!.id)}
                      tool={detail()}
                      finding={detailFinding()}
                      scanned={scanned()!}
                      busy={tasks.active().some((task) => task.plan.tool === selected())}
                      recent={tasks.of(selected() ?? "")}
                      onAsk={(asked) => ask.set(asked)}
                      onRule={(instance, choice) => void rule(detail()!.id, instance, choice)}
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
            )}
          </View>
        )}
      </View>
      <Confirm ask={ask()} home={home()} onConfirm={confirmed} onCancel={() => ask.set(null)} />
      <MirrorQuestion onAnswer={() => void refresh()} />
    </View>
  );
}
