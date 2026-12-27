// The app's one page: what the scan found, what can be updated or installed, what is wrong with
// the installations, how they stand to the user's list, the tasks, and the settings.
import { computed, platform, Scroll, signal, Storage, Text, View } from "nsh";
import type { ScrollRef } from "nsh";
import { windowState } from "nsh/desktop";
import { DataTable, ResizablePanel, ResizablePanelGroup, Tab, Tabs, TitleBar } from "nsh/base";
import type { JSX } from "nsh/jsx-runtime";
import type { DataTableCell, DataTableRef } from "nsh/base";
import { t } from "nsh/i18n";
import { Confirm } from "./Confirm";
import type { Ask } from "./Confirm";
import { byHand, check, fromOtherSource, leading, lookForCatalog, offer, scan, setRule, updatable } from "./core";
import { createSelfUpdate } from "./selfUpdate";
import { UpdateCard } from "./AppUpdate";
import type { Choice, Finding, Instance, Offer, Scan, Source, Tool, ToolReport } from "./core";
import { Detail } from "./Detail";
import { createOutside, OutsideFigures, OutsideTable, StrayDetail } from "./Outside";
import iconAll from "./icons/all.svg";
import iconAvailable from "./icons/available.svg";
import iconDiagnostics from "./icons/diagnostics.svg";
import iconOtherSource from "./icons/other_source.svg";
import iconOutside from "./icons/outside.svg";
import iconSettings from "./icons/settings.svg";
import iconTasks from "./icons/tasks.svg";
import iconUpdates from "./icons/updates.svg";
import iconList from "./icons/list.svg";
import { createList, ListFigures, listProblem, ListTable, NotOnList, OtherDetail } from "./List";
import { MirrorQuestion } from "./MirrorQuestion";
import { Settings } from "./Settings";
import { TaskPanel } from "./TaskPanel";
import { createTasks } from "./tasks";
import { findingText, local, matches, note, sourceName } from "./text";
import { ToolIcon } from "./ToolIcon";
import { Badge } from "./ui/badge";
import { Button, buttonVariants } from "./ui/button";
import { Input } from "./ui/input";
import { HAIRLINE } from "./ui/separator";
import { Icon } from "./ui/icon";
import refreshIcon from "./icons/refresh-cw.svg";
import searchIcon from "./icons/search.svg";
import groupIcon from "./icons/list-tree.svg";
import { DropdownMenu, DropdownMenuItem } from "./ui/dropdown-menu";
import { Sidebar, SIDEBAR_WIDTH, SidebarMenuButton, SidebarSeparator } from "./ui/sidebar";
import { CELL_TEXT, cellMuted, cellText, fitTable, TABLE_HEADER, TABLE_ROW, tableClasses } from "./ui/table";
import { Chevron, headerTitle, RowsOverTable, TableCard } from "./ui/table-card";
import { SectionTitle } from "./ui/section-title";
import { DetailSkeleton, FiguresSkeleton, TableSkeleton } from "./ui/skeleton";
import { figures, hold, Lane, target, versionText } from "./Version";

// The room inside the inspector, and either side of the middle column.
const PANE_PADDING = 16;
// The middle column and the details keep 12 points from their sides; their tops stay 16 down.
const MIDDLE_PADDING = 12;
const DETAILS_PADDING = 12;
// The inspector's width in a window: the user drags the line before it, and the app keeps the width.
const INSPECTOR_WIDTH = 480;
// The least width of each column. The middle one's fits a table's columns at their starting widths
// (431 points inside its card) and the three figures; the window is never narrower than the three
// together, so none is squeezed below its least.
const SIDEBAR_MIN = 200;
const MIDDLE_MIN = 480;
const INSPECTOR_MIN = 300;
export const WINDOW_MIN = { width: SIDEBAR_MIN + MIDDLE_MIN + INSPECTOR_MIN + 20, height: 600 };

/**
 * The widths of the sidebar and the details in a window `width` points wide (none: as chosen): the
 * chosen ones while the middle column keeps its least beside them; else the details give way
 * first, then the sidebar, each down to its own least.
 */
export function fitColumns(width: number | undefined, side: number, details: number, detailsShown: boolean) {
  if (!width) return { side, details };
  let over = side + MIDDLE_MIN + (detailsShown ? details + HAIRLINE : 0) + HAIRLINE - width;
  if (over > 0 && detailsShown) {
    const give = Math.min(over, details - INSPECTOR_MIN);
    details -= give;
    over -= give;
  }
  if (over > 0) side -= Math.min(over, side - SIDEBAR_MIN);
  return { side, details };
}
// A new name when the default changed: a width kept under the old one is left behind.
const INSPECTOR_WIDTH_KEY = "details-width";
const SIDEBAR_WIDTH_KEY = "sidebar-width";
// How each list is grouped, kept apart: Installed by source at first, Other source in one table.
const GROUPING_KEYS = { all: "group-by", other_source: "group-by-other" } as const;
const GROUPING_DEFAULTS = { all: "source", other_source: "none" } as const;
// The search field in a window: as wide as this, and how long it takes to grow out or back (ms).
const SEARCH_WIDTH = 220;
const SEARCH_MOTION = 200;
type Grouping = "none" | "status" | "source";

type ToolView = "all" | "updates" | "other_source";
type ViewName = ToolView | "diagnostics" | "available" | "outside" | "list" | "tasks" | "settings";

const terminal = platform.idiom === "terminal";
const icons = {
  all: iconAll,
  updates: iconUpdates,
  other_source: iconOtherSource,
  diagnostics: iconDiagnostics,
  available: iconAvailable,
  outside: iconOutside,
  list: iconList,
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
  // In a window the search field shows once its icon is pressed, and goes again, emptied, on the next press.
  const searching = signal(false);
  // How a window groups the tools of Installed and Other source, kept across launches: one table a
  // group, under its title; by source at first.
  const groupings = { all: signal<Grouping>(GROUPING_DEFAULTS.all), other_source: signal<Grouping>(GROUPING_DEFAULTS.other_source) };
  for (const list of ["all", "other_source"] as const) {
    void Storage.getItem(GROUPING_KEYS[list]).then((saved) => {
      if (saved === "none" || saved === "status" || saved === "source") groupings[list].set(saved);
    });
  }
  const groupedList = () => (view() === "other_source" ? "other_source" : "all");
  const grouping = () => groupings[groupedList()]();
  const groupBy = (value: Grouping) => {
    groupings[groupedList()].set(value);
    void Storage.setItem(GROUPING_KEYS[groupedList()], value);
  };
  const selected = signal<string | null>(null);
  // The widths the user dragged the sidebar and the inspector to, kept across launches. The panels
  // are given a width once, the one kept from the last launch; a drag then only keeps its width,
  // whole points and when it changed. Passing each drag's width back to its panel made the macOS
  // window report a resize again, without end.
  const sidebarWidth = signal(SIDEBAR_WIDTH);
  const inspectorWidth = signal(INSPECTOR_WIDTH);
  const kept: Record<string, number> = {};
  const restore = (width: typeof sidebarWidth, key: string) =>
    void Storage.getItem(key).then((saved) => {
      const value = Number(saved);
      if (!saved || !Number.isFinite(value)) return;
      kept[key] = value;
      width.set(value);
    });
  const save = (key: string, value: number) => {
    const width = Math.round(value);
    if (kept[key] === width) return;
    kept[key] = width;
    void Storage.setItem(key, String(width));
  };
  restore(sidebarWidth, SIDEBAR_WIDTH_KEY);
  restore(inspectorWidth, INSPECTOR_WIDTH_KEY);
  // The widths the panels get: the ones the user chose, while the window has room for them and the
  // middle column's least. In a narrower window the inspector gives way first, then the sidebar,
  // each down to its own least; a wider window gives the chosen widths back. The sidebar and the
  // inspector keep their widths as the window changes (they are fixed), so without this they stay
  // as wide in a narrow window and the columns go past its edge.
  const inspectorShown = () => view() !== "tasks" && view() !== "settings";
  const fitted = computed(() => {
    let side = sidebarWidth();
    let details = inspectorWidth();
    side = kept[SIDEBAR_WIDTH_KEY] ?? side;
    details = kept[INSPECTOR_WIDTH_KEY] ?? details;
    return fitColumns(windowState()?.contentBounds.size.width, side, details, inspectorShown());
  });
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
    void list.compare();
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
  // The user's list of tools, beside the last scan.
  const list = createList(scanned, query);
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
  void list.look("start");
  // The core asks each address when its last look is a day old.
  setInterval(() => {
    lookFor("daily");
    void list.look("daily");
  }, HOUR);
  // A newer Toolup: the card at the foot of the sidebar shows it.
  const selfUpdate = createSelfUpdate();
  selfUpdate.checkDaily();
  // A task changes what is installed, however it ends.
  const tasks = createTasks(() => void refresh());

  const report = () => scanned()?.report;
  const home = () => report()?.home ?? "";
  const tools = computed(() => report()?.tools ?? []);
  // The packages the catalog does not list, and the commands of unknown origin.
  const outside = createOutside(report, query);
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
  // The tools shown, in groups, when the window groups them: those with an update first, or each
  // source by name. Null when the view is one table.
  type Group = { title: string; tools: ToolReport[] };
  const groups = computed((): Group[] | null => {
    const by = grouping();
    if (terminal || by === "none" || (view() !== "all" && view() !== "other_source") || shown().length === 0) return null;
    if (by === "status") {
      const has = (tool: ToolReport) => tool.instances.some(updatable);
      return [
        { title: t("installed.group_has_update"), tools: shown().filter(has) },
        { title: t("installed.group_up_to_date"), tools: shown().filter((tool) => !has(tool)) },
      ].filter((group) => group.tools.length > 0);
    }
    const sources = new Map<string, ToolReport[]>();
    for (const tool of shown()) {
      const name = sourceName(leading(tool));
      sources.set(name, [...(sources.get(name) ?? []), tool]);
    }
    return [...sources].sort(([a], [b]) => a.localeCompare(b)).map(([title, tools]) => ({ title, tools }));
  });
  // Each group's table is built once per place, and a scan gives it new rows.
  const groupCount = computed(() => groups()?.length ?? 0);
  // The page the groups are in, and how far it is scrolled.
  let groupsPage: ScrollRef | undefined;
  let groupsAt = 0;
  const groupAt = (index: number) => computed<Group>((before) => groups()?.[index] ?? before!);
  const shownAvailable = computed(() => available().filter((entry) => matches(entry.name, query())));
  const shownFound = computed(() => (view() === "diagnostics" ? found().filter((entry) => matches(entry.tool.name, query())) : []));
  // The ids down the table of the view: in a window, a list opens with its first row selected.
  const listed = (): string[] => {
    if (view() === "available") return shownAvailable().map((entry) => entry.id);
    if (view() === "diagnostics") return shownFound().map((entry) => entry.tool.id);
    if (view() === "outside") return outside.ids();
    if (view() === "list") return list.ids();
    return (groups()?.flatMap((group) => group.tools) ?? shown()).map((tool) => tool.id);
  };
  const chosen = computed(() => {
    const id = selected();
    if (terminal) return id;
    const ids = listed();
    return id !== null && ids.includes(id) ? id : (ids[0] ?? null);
  });
  // The package outside the catalog, or the command of unknown origin, that is selected.
  const detailPackage = computed(() => {
    if (view() === "list") return report()?.others.find((other) => other.id === chosen()) ?? null;
    return view() === "outside" ? outside.package(chosen()) : null;
  });
  const detailStray = computed(() => (view() === "outside" ? outside.stray(chosen()) : null));
  const detail = computed(
    () =>
      outside.tool(detailPackage()?.id ?? null) ??
      (view() === "list" ? list.tool(chosen()) : null) ??
      [...shown(), ...shownFound().map((entry) => entry.tool)].find((tool) => tool.id === chosen()) ??
      null,
  );
  // The finding about the selected tool, in every view that shows the tool.
  const detailFinding = computed(() => found().find((entry) => entry.tool.id === detail()?.id)?.finding ?? null);
  const detailEntry = computed(() => {
    if (view() === "list") return list.entry(chosen());
    return view() === "available" ? shownAvailable().find((entry) => entry.id === chosen()) : undefined;
  });
  // An entry of the list with nothing to install.
  const detailOther = computed(() => (view() === "list" ? list.other(chosen()) : null));

  // The installation a row is about: in Updates the one to update, else the one PATH resolves to.
  const rowInstance = (tool: ToolReport): Instance => (view() === "updates" && tool.instances.find(updatable)) || leading(tool);
  // How many times the tool is installed, when more than once.
  const copies = (tool: ToolReport) => (tool.instances.length > 1 ? t("note.copies", { count: tool.instances.length }) : "");
  const toolRows = (tools: ToolReport[]) =>
    tools.map((tool) => {
      const instance = rowInstance(tool);
      return {
        tool: [tool.name, copies(tool), list.isExtra(tool.id) ? t("list.mark") : ""].filter(Boolean).join(" "),
        version: versionText(instance),
        source: [sourceName(instance), note(tool, instance)].filter(Boolean).join(t("note.separator")),
      };
    });
  const rows = computed(() => toolRows(shown()));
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

  // Installed's figures, each on a card of its own right under the title, in place of the line.
  const stats = () => view() === "all" && !terminal && scanned() && !failure();
  // A condition of the layout that depends on the scan is a value of its own, here and in the
  // details. Read in place, each result of a scan, a check or a comparison would build the views
  // under it again: that closes an open menu, scrolls back to the top, and loses a press whose
  // button is down.
  // While a scan runs, at launch or again, a window draws the shapes of what it will show.
  const loading = computed(() => !terminal && !failure() && (!scanned() || scanning()));
  const settled = computed(() => Boolean(scanned()) && !loading() && !failure());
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

  const stat = (label: string, value: number, testID: string) => (
    <View class="flex-1 bg-card rounded-[14px] border-[0.5px] border-border px-4 py-3 gap-1" accessible accessibilityLabel={`${label} ${value}`} testID={testID}>
      <Text class="text-sm font-light text-foreground" style={{ numberOfLines: 1 }}>{label}</Text>
      <Text class="text-2xl font-light text-foreground" style={figures}>{String(value)}</Text>
    </View>
  );
  const figuresRow = () => (
    <View class="flex-row gap-3" style={{ marginBottom: 8 }}>
      {stat(t("installed.stat_tools"), tools().length, "stat-tools")}
      {stat(t("installed.stat_installations"), tools().reduce((count, tool) => count + tool.instances.length, 0), "stat-installations")}
      {stat(t("installed.stat_updates"), views().updates.length, "stat-updates")}
    </View>
  );

  // Every update Toolup can run for `tools`, in one question.
  async function updateAll(tools: ToolReport[]) {
    const current = report();
    if (!current) return;
    const requests = tools.flatMap((tool) =>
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
  function confirmed(agreed: Offer[], path: boolean | null) {
    const current = report();
    ask.set(null);
    if (!current) return;
    view.set("tasks");
    const answered = (offer: Offer) => (offer.plan.path && path !== null ? { ...offer, request: { ...offer.request, path } } : offer);
    void tasks.run(current, agreed.map(answered));
  }

  // What a view is called with its count: a tab's text in a terminal, what a screen reader says
  // of a line of the sidebar in a window.
  const labels: Record<ViewName, () => string> = {
    all: () => t("view.all", { count: tools().length }),
    updates: () => t("view.updates", { count: views().updates.length }),
    other_source: () => t("view.other_source", { count: views().other_source.length }),
    diagnostics: () => t("view.diagnostics", { count: found().length }),
    available: () => t("view.available", { count: available().length }),
    outside: () => t("view.outside", { count: outside.count("packages") }),
    list: () => t("view.list", { count: list.count("missing") }),
    tasks: () => (tasks.active().length > 0 ? t("view.tasks", { count: tasks.active().length }) : t("view.tasks_idle")),
    settings: () => t("view.settings"),
  };
  const counts: Record<ViewName, () => number | null> = {
    all: () => tools().length,
    updates: () => views().updates.length,
    other_source: () => views().other_source.length,
    diagnostics: () => found().length,
    available: () => available().length,
    // What the user asked for. The dependencies and the commands of unknown origin have their counts on the page.
    outside: () => outside.count("packages"),
    // What is missing, which one press installs.
    list: () => list.count("missing"),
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
    <SidebarMenuButton
      selected={view() === name}
      onPress={() => view.set(name)}
      icon={icons[name]}
      label={t(`nav.${name}`)}
      accessibilityLabel={labels[name]()}
      badge={counts[name]()}
      highlight={waits(name)}
      testID={`view-${name}`}
    />
  );
  // The cells of the tools' table. The name leads, with the tool's mark in a window, the version is
  // figures, and the rest is quiet: the one color is on the part of a version that an update changes.
  const toolCell = (rows: () => ToolReport[]) => (value: DataTableCell) => {
    if (value.key === "go") return <Chevron />;
    const tool = rows()[value.row];
    if (!tool) return <Text class={cellText}>{value.text}</Text>;
    const instance = rowInstance(tool);
    if (value.key === "tool") {
      return (
        <View style={{ flexDirection: "row", alignItems: "center", gap: terminal ? 8 : 10 }}>
          {terminal ? null : <View style={{ flexShrink: 0 }}><ToolIcon id={tool.id} name={tool.name} size={24} /></View>}
          {/* In a narrow column the name gives way, with an ellipsis; the mark and the copies stay whole. */}
          <Text class={cellText} style={{ numberOfLines: 1, flexShrink: 1 }}>{tool.name}</Text>
          {copies(tool) ? (
            terminal ? (
              <Text class={cellMuted} style={{ numberOfLines: 1 }}>{copies(tool)}</Text>
            ) : (
              <View style={{ flexShrink: 0 }}>
                <Badge variant="secondary">{copies(tool)}</Badge>
              </View>
            )
          ) : null}
          {list.isExtra(tool.id) ? <NotOnList /> : null}
        </View>
      );
    }
    if (value.key === "version") {
      return (
        <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
          <Lane from={instance.version ?? ""} to={target(instance)} marked={instance.standing !== "read-only"} quiet={!terminal} size={terminal ? undefined : CELL_TEXT} />
          {hold(instance) ? <Text class={cellMuted} style={{ numberOfLines: 1 }}>{hold(instance)}</Text> : null}
        </View>
      );
    }
    return <Text class={cellMuted} style={{ numberOfLines: 1 }}>{value.text}</Text>;
  };
  const cell = toolCell(shown);
  const toolColumns = () => [
    // Together 431 points in a window, the table's width at the middle column's least.
    { key: "tool", title: t("column.tool"), width: terminal ? 200 : 169, grow: 1 },
    { key: "version", title: t("column.version"), width: terminal ? 168 : 130 },
    { key: "source", title: t("column.source"), width: terminal ? 160 : 100, grow: 1 },
    ...(terminal ? [] : [go]),
  ];
  // The chevron at the end of a row.
  const go = { key: "go", title: "", width: 32 };
  // The other tables' cells: the name with the tool's mark, the rest in grey.
  const plainCell = (icon: (row: number) => { id: string; name: string } | undefined, named: string) => (value: DataTableCell) => {
    if (value.key === "go") return <Chevron />;
    const tool = icon(value.row);
    if (value.key === named && tool && !terminal) {
      return (
        <View style={{ flexDirection: "row", alignItems: "center", gap: 10 }}>
          <ToolIcon id={tool.id} name={tool.name} size={24} />
          <Text class={cellText} style={{ numberOfLines: 1 }}>{value.text}</Text>
        </View>
      );
    }
    return <Text class={value.key === named ? cellText : cellMuted} style={{ numberOfLines: 1 }}>{value.text}</Text>;
  };
  const empty = () => <Text class="text-muted-foreground">{scanned() ? t("installed.empty") : ""}</Text>;
  const select = (ids: string[]) => (event: { selection?: { row?: number | null } | null }) => {
    const row = event.selection?.row;
    selected.set(row == null ? null : (ids[row] ?? null));
  };

  const lists = () => view() !== "tasks" && view() !== "settings";
  // The sources whose packages may be missing from the list. A scan that runs asks them again.
  const unanswered = () => (lists() && !scanning() && !failure() ? (report()?.unanswered ?? []) : []);
  // A page's note under its title, in a window as small and light as the title and in line with it.
  const pageNote = "text-sm font-light text-muted-foreground";
  const notePadding = terminal ? 0 : 16.5;
  // A terminal's search field, always there.
  const field = () => (
    <Input
      value={query()}
      onChange={(event) => query.set(event.value)}
      placeholder={t("installed.search")}
      style={{ flex: 1, minWidth: 160 }}
    />
  );
  // In a window the search button itself opens out to the left into the field, its icon staying at
  // the end, and closes back into the button: one pill, cut to the button's circle and then let out
  // to its whole width. It is shown (`searching`), then opened (`opened`) a moment later, so the
  // change animates; closed, it goes once it has shrunk.
  const opened = signal(false);
  const toggleSearch = () => {
    if (!searching()) {
      searching.set(true);
      setTimeout(() => opened.set(true), 0);
      return;
    }
    opened.set(false);
    setTimeout(() => {
      if (opened()) return;
      searching.set(false);
      query.set("");
    }, SEARCH_MOTION);
  };
  const searchButton = (variant: "surface" | "ghost") => (
    <Button variant={variant} size="icon" selected={variant === "surface" ? false : undefined} onPress={toggleSearch} accessibilityLabel={t("installed.search")} testID="search">
      <Icon src={searchIcon} />
    </Button>
  );
  const search = () =>
    terminal ? (
      field()
    ) : searching() ? (
      <View
        class="flex-row items-center bg-card border-[0.5px] border-border rounded-full"
        style={{
          width: SEARCH_WIDTH,
          height: 32,
          paddingLeft: 12,
          clipPath: opened() ? "inset(0 0 0 0 round 16px)" : `inset(0 0 0 ${SEARCH_WIDTH - 32}px round 16px)`,
          transitionProperty: "clip-path",
          transitionDuration: SEARCH_MOTION,
          transitionTimingFunction: "ease-out",
        }}
      >
        <Input
          value={query()}
          onChange={(event) => query.set(event.value)}
          placeholder={t("installed.search")}
          autoFocus
          bare
          style={{ flex: 1 }}
        />
        {searchButton("ghost")}
      </View>
    ) : (
      searchButton("surface")
    );
  // The menu that groups the tools, in a window's header.
  const surfaceIcon = buttonVariants({ variant: "surface", size: "icon" });
  const grouper = () => (
    <DropdownMenu
      trigger={
        <View role="button" accessibilityLabel={t("installed.group_by")} class={surfaceIcon.box} testID="group-by">
          <Icon src={groupIcon} />
        </View>
      }
    >
      {(["none", "status", "source"] as const).map((by) => (
        <DropdownMenuItem onSelect={() => groupBy(by)} checked={grouping() === by} testID={`group-${by}`}>
          {t(`installed.group_${by}`)}
        </DropdownMenuItem>
      ))}
    </DropdownMenu>
  );
  const rescan = () =>
    terminal ? (
      <Button variant="outline" onPress={() => void refresh()} disabled={scanning() || checking()} testID="rescan">
        {t("installed.rescan")}
      </Button>
    ) : (
      <Button
        variant="surface"
        size="icon"
        onPress={() => void refresh()}
        disabled={scanning() || checking()}
        accessibilityLabel={t("installed.rescan")}
        testID="rescan"
      >
        <Icon src={refreshIcon} />
      </Button>
    );
  // What "Update all" updates in the view: the catalog's tools in Updates, and outside the catalog
  // the packages the user asked for.
  const allUpdates = (): ToolReport[] => {
    if (view() === "updates") return views().updates;
    return view() === "outside" && outside.list() === "packages" ? outside.updates() : [];
  };
  const canUpdateAll = computed(() => allUpdates().length > 0);
  const all = () => (
    <Button onPress={() => void updateAll(allUpdates())} disabled={tasks.active().length > 0} testID="update-all">
      {t("updates.all")}
    </Button>
  );
  // The list's button: one question about every missing entry that can be installed now.
  const installMissing = () => (
    <Button
      onPress={() => void list.installMissing().then((asked) => asked && ask.set(asked))}
      disabled={tasks.active().length > 0 || scanning()}
      testID="install-missing"
    >
      {t("list.install", { count: list.round().length })}
    </Button>
  );
  const canInstallMissing = computed(() => view() === "list" && list.part() === "missing" && list.round().length > 0);
  // A scan gives the selected tool a new value. The inspector is built once per selected tool,
  // so that the end of a scan changes its texts and keeps where the user scrolled it to.
  const picked = computed(() => detail()?.id ?? detailEntry()?.id ?? detailStray()?.path ?? detailOther()?.id ?? null);
  const inspector = () => (
    <View style={{ flex: 1 }}>
      {loading() ? (
        <DetailSkeleton label={t("installed.scanning")} />
      ) : detailStray() ? (
        <Scroll style={{ flex: 1 }}>
          <StrayDetail stray={detailStray()!} home={home()} />
        </Scroll>
      ) : detailOther() ? (
        <Scroll style={{ flex: 1 }}>
          <OtherDetail one={detailOther()!} />
        </Scroll>
      ) : picked() !== null ? (
        <Scroll style={{ flex: 1 }}>
          <Detail
            entry={detailEntry() ?? scanned()?.catalog.get(detail()?.id ?? "")}
            tool={detail()}
            outside={detailPackage()}
            mark={list.mark(picked() ?? "")}
            finding={detailFinding()}
            scanned={scanned()!}
            busy={tasks.active().some((task) => task.plan.tool === chosen())}
            recent={tasks.of(chosen() ?? "")}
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

  // The sidebar, the middle column and the selected tool side by side, with lines between them that
  // the user drags. The sidebar and the inspector keep their widths as the window changes, across launches.
  const beside = (side: () => JSX.Element, middle: JSX.Element) =>
    terminal ? (
      middle
    ) : (
      <ResizablePanelGroup
        class="flex-1"
        handleClass="bg-border"
        handleStyle={{ width: HAIRLINE }}
        handleAccessibilityLabel={t("installed.panel_width")}
        onResize={(event) => {
          const [left, , right] = event.sizes;
          if (left !== undefined) save(SIDEBAR_WIDTH_KEY, left);
          if (right !== undefined) save(INSPECTOR_WIDTH_KEY, right);
        }}
      >
        <ResizablePanel fixed size={fitted().side} minSize={SIDEBAR_MIN} maxSize={400}>
          {side()}
        </ResizablePanel>
        <ResizablePanel minSize={MIDDLE_MIN}>{middle}</ResizablePanel>
        <ResizablePanel
          fixed
          size={fitted().details}
          minSize={INSPECTOR_MIN}
          maxSize={720}
          visible={inspectorShown()}
          class="bg-background"
        >
          {/* No title bar of its own: the tool's name and its button start 16 points down, level with
              the middle column's buttons, and a title bar would take their presses. */}
          <View style={{ flex: 1, paddingHorizontal: DETAILS_PADDING, paddingTop: PANE_PADDING, paddingBottom: PANE_PADDING }}>{inspector()}</View>
        </ResizablePanel>
      </ResizablePanelGroup>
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
        {beside(
          // The views down the left of a window: what is on this machine, what the catalog adds,
          // and at the foot the app's own two.
          () => (
          <Sidebar>
            <Tabs orientation="vertical" accessibilityLabel={t("installed.views")} class="flex-1 gap-0.5">
              {item("all")}
              {item("updates")}
              {item("other_source")}
              {item("diagnostics")}
              <SidebarSeparator />
              {item("available")}
              {item("outside")}
              {list.isSet() ? item("list") : null}
              <View style={{ flex: 1 }} />
              {selfUpdate.found() ? <UpdateCard update={selfUpdate} /> : null}
              {item("tasks")}
              {item("settings")}
            </Tabs>
          </Sidebar>
          ),
        <View class="flex-1" style={terminal ? { gap: 0 } : { paddingHorizontal: MIDDLE_PADDING, paddingBottom: PANE_PADDING, gap: 12 }}>
          {terminal ? (
            <View style={{ flexDirection: "row", alignItems: "center", gap: 16 }}>
              <Text class="text-foreground" style={{ fontSize: 20, fontWeight: "700" }}>Toolup</Text>
              <Text class="text-muted-foreground" style={{ flex: 1, numberOfLines: 1 }}>{summary()}</Text>
              {rescan()}
            </View>
          ) : (
            <>
              {/* The window's title bar, room to drag the window, holds the page's title, as small as a
                  group's and in line with the text in the cards, and the list's buttons, 16 points
                  from the top and the side. */}
              {/* As tall as the window's title bar (48) on every page, buttons or none: the first card
                  starts 56 points down, 8 under it. */}
              <TitleBar class="flex-row items-center gap-1" style={{ height: 48, paddingTop: 16, marginBottom: -4 }}>
                <View style={{ flex: 1 }}>
                  {/* Settings has no title: its column in the middle says what it is. */}
                  {view() === "settings" ? null : <SectionTitle>{t(`nav.${view()}`)}</SectionTitle>}
                </View>
                {lists() ? search() : null}
                {lists() && (view() === "all" || view() === "other_source") ? grouper() : null}
                {lists() ? rescan() : null}
                {canUpdateAll() ? <View style={{ marginLeft: 4 }}>{all()}</View> : null}
                {canInstallMissing() ? <View style={{ marginLeft: 4 }}>{installMissing()}</View> : null}
              </TitleBar>
              {/* The figures of the scan are Installed's (its cards): other pages say only that it runs,
                  or why it failed. */}
              {failure() ? (
                <Text
                  class="text-sm font-light text-destructive"
                  style={{ paddingLeft: 16.5, numberOfLines: 1, marginBottom: 8 }}
                >
                  {summary()}
                </Text>
              ) : null}
            </>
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
                {list.isSet() ? tab("list") : null}
                {tab("tasks")}
                {tab("settings")}
              </Tabs>
              {lists() && search()}
            </View>
          ) : null}

          {loading() && (view() === "all" || view() === "outside" || view() === "list") ? <FiguresSkeleton /> : stats() ? figuresRow() : null}
          {view() === "outside" && settled() ? (
            <View style={terminal ? { flexDirection: "row", alignItems: "center", gap: 16 } : undefined}>
              <OutsideFigures outside={outside} />
              {terminal && canUpdateAll() ? all() : null}
            </View>
          ) : null}
          {view() === "list" && settled() ? (
            <>
              {list.status()?.in_force ? (
                <View style={terminal ? { flexDirection: "row", alignItems: "center", gap: 16 } : undefined}>
                  <ListFigures list={list} />
                  {terminal && canInstallMissing() ? installMissing() : null}
                </View>
              ) : null}
              {[list.status() ? listProblem(list.status()!, home()) : null, list.failure()].map((problem) =>
                problem ? (
                  <Text class={terminal ? "text-destructive" : "text-sm font-light text-destructive"} style={{ userSelect: "text", paddingLeft: notePadding }} testID="list-problem">
                    {problem}
                  </Text>
                ) : null,
              )}
            </>
          ) : null}
          {/* Only when there is something to say: an empty line would push the table down. */}
          {view() === "updates" && (terminal || checking() || (report()?.problems ?? []).length > 0 || checkFailure()) && (
            <View style={{ gap: 0 }}>
              <View style={{ flexDirection: "row", alignItems: "center", gap: 16 }}>
                {/* In a window the page says only that it is checking; a terminal keeps its hint too. */}
                {terminal || checking() ? (
                  <Text class={terminal ? "text-muted-foreground" : pageNote} style={{ flex: 1, numberOfLines: 1, paddingLeft: notePadding }}>
                    {checking() ? t("installed.checking") : report()?.checked ? t("updates.hint") : ""}
                  </Text>
                ) : null}
                {terminal && canUpdateAll() && all()}
              </View>
              {[...(report()?.problems ?? []), ...(checkFailure() ? [checkFailure()!] : [])].map((problem) => (
                <Text class={terminal ? "text-destructive" : "text-sm font-light text-destructive"} style={{ userSelect: "text", paddingLeft: notePadding }}>
                  {t("updates.problem", { problem })}
                </Text>
              ))}
            </View>
          )}
          {terminal && view() === "diagnostics" && scanned() ? (
            <Text class="text-muted-foreground" style={{ numberOfLines: 1 }}>
              {t(found().length > 0 ? "diagnostics.hint" : "diagnostics.none")}
            </Text>
          ) : null}
          {unanswered().map((source) => (
            <Text class={terminal ? "text-destructive" : "text-sm font-light text-destructive"} style={{ userSelect: "text", paddingLeft: notePadding }} testID="unanswered">
              {t("installed.unanswered", { source: sourceName({ source }) })}
            </Text>
          ))}
          {tasks.failure() ? <Text class="text-destructive">{t("tasks.failure", { error: tasks.failure()! })}</Text> : null}
          {ruleFailure() ? <Text class="text-destructive" style={{ userSelect: "text" }}>{t("rules.failure", { error: ruleFailure()! })}</Text> : null}

          {view() === "tasks" ? (
            <TaskPanel tasks={tasks} home={home()} report={report()} onAsk={(asked) => ask.set(asked)} />
          ) : view() === "settings" ? (
            <Settings home={home()} update={selfUpdate} list={list} report={report} onChanged={() => void refresh()} />
          ) : loading() ? (
            <View class="flex-1">
              <TableSkeleton rows={8} label={t("installed.scanning")} />
            </View>
          ) : (
            <View class="flex-1">
              {view() === "outside" ? (
                <OutsideTable outside={outside} home={home()} extra={list.isExtra} chosen={chosen()} onSelect={(id) => selected.set(id)} />
              ) : view() === "list" ? (
                list.status()?.in_force ? (
                  <ListTable
                    list={list}
                    method={(id) => {
                      const entry = scanned()?.catalog.get(id);
                      return entry ? method(entry) : "";
                    }}
                    installedAt={(id) => report()?.others.find((other) => other.id === id)?.installed_at ?? null}
                    chosen={chosen()}
                    onSelect={(id) => selected.set(id)}
                  />
                ) : null
              ) : view() === "diagnostics" ? (
                <TableCard>
                  <DataTable
                    columns={[
                      { key: "finding", title: t("column.finding"), width: terminal ? 200 : 150 },
                      { key: "tool", title: t("column.tool"), width: terminal ? 120 : 110 },
                      { key: "installations", title: t("detail.installations"), width: terminal ? 200 : 139, grow: 1, cellClass: "text-muted-foreground" },
                      ...(terminal ? [] : [go]),
                    ]}
                    renderCell={terminal ? undefined : plainCell((row) => shownFound()[row]?.tool, "tool")}
                    data={foundRows()}
                    classes={tableClasses}
                    renderHeaderCell={terminal ? undefined : headerTitle}
                    rowHeight={terminal ? undefined : TABLE_ROW}
                    headerHeight={terminal ? undefined : TABLE_HEADER}
                    columnSelectable={false}
                    selection={detail() ? { row: shownFound().findIndex((entry) => entry.tool === detail()) } : null}
                    onSelectionChange={select(shownFound().map((entry) => entry.tool.id))}
                    testID="findings"
                    accessibilityLabel={t("view.diagnostics", { count: found().length })}
                    empty={found().length > 0 ? empty() : <Text class="text-muted-foreground">{terminal ? "" : t("diagnostics.none")}</Text>}
                    style={fitTable(shownFound().length)}
                  />
                </TableCard>
              ) : view() === "available" ? (
                <TableCard>
                  <DataTable
                    columns={[
                      { key: "tool", title: t("column.tool"), width: terminal ? 132 : 140 },
                      { key: "method", title: t("column.method"), width: terminal ? 144 : 110, cellClass: "text-muted-foreground" },
                      { key: "description", title: t("column.description"), width: terminal ? 220 : 149, grow: 1, cellClass: "text-muted-foreground" },
                      ...(terminal ? [] : [go]),
                    ]}
                    renderCell={terminal ? undefined : plainCell((row) => shownAvailable()[row], "tool")}
                    data={availableRows()}
                    classes={tableClasses}
                    renderHeaderCell={terminal ? undefined : headerTitle}
                    rowHeight={terminal ? undefined : TABLE_ROW}
                    headerHeight={terminal ? undefined : TABLE_HEADER}
                    columnSelectable={false}
                    selection={detailEntry() ? { row: shownAvailable().indexOf(detailEntry()!) } : null}
                    onSelectionChange={select(shownAvailable().map((entry) => entry.id))}
                    testID="available"
                    accessibilityLabel={t("view.available", { count: available().length })}
                    empty={empty()}
                    style={fitTable(shownAvailable().length)}
                  />
                </TableCard>
              ) : groupCount() > 0 ? (
                <Scroll
                  ref={(made: ScrollRef | undefined) => {
                    groupsPage = made;
                    groupsAt = 0;
                  }}
                  onScroll={(event) => {
                    groupsAt = event.offset.y;
                  }}
                  onScrollEnd={(event) => {
                    groupsAt = event.offset.y;
                  }}
                  style={{ flex: 1 }}
                  testID="groups"
                >
                  <View style={{ gap: 20 }}>
                    {Array.from({ length: groupCount() }, (_, index) => groupAt(index)).map((group, index) => {
                      // A group without the selected tool says so, `null`: a table given null keeps its own.
                      const row = () => (detail() && group().tools.includes(detail()!) ? group().tools.indexOf(detail()!) : null);
                      // Only a row chosen here: the other groups' tables let theirs go.
                      const choose = (row: number | null | undefined) => {
                        if (row != null && group().tools[row]) selected.set(group().tools[row].id);
                      };
                      let table: DataTableRef | undefined;
                      return (
                        <View style={{ gap: 8 }}>
                          <SectionTitle>{group().title}</SectionTitle>
                          <TableCard>
                            <DataTable
                              ref={(made: DataTableRef | undefined) => {
                                table = made;
                              }}
                              columns={toolColumns()}
                              data={toolRows(group().tools)}
                              classes={tableClasses}
                              renderHeaderCell={headerTitle}
                              rowHeight={TABLE_ROW}
                              headerHeight={TABLE_HEADER}
                              renderCell={toolCell(() => group().tools)}
                              columnSelectable={false}
                              selection={{ row: row() }}
                              onSelectionChange={(event) => choose(event.selection?.row)}
                              testID={`tools-${index}`}
                              accessibilityLabel={group().title}
                              style={fitTable(group().tools.length)}
                            />
                            <RowsOverTable
                              rows={group().tools.length}
                              selected={row()}
                              onPress={(pressed) => {
                                // As a press on the table does: it takes the keyboard, the arrow keys go on from
                                // the row, and a row that Escape let go is selected again.
                                table?.focus();
                                table?.select({ row: pressed });
                                choose(pressed);
                                // The focus scrolls a table that is partly out of view into it: the row would
                                // leave the pointer.
                                groupsPage?.scrollTo({ y: groupsAt, animated: false });
                              }}
                              testID={`tools-${index}-row`}
                            />
                          </TableCard>
                        </View>
                      );
                    })}
                  </View>
                </Scroll>
              ) : (
                <TableCard>
                  <DataTable
                    columns={toolColumns()}
                    data={rows()}
                    classes={tableClasses}
                    renderHeaderCell={terminal ? undefined : headerTitle}
                    rowHeight={terminal ? undefined : TABLE_ROW}
                    headerHeight={terminal ? undefined : TABLE_HEADER}
                    renderCell={cell}
                    columnSelectable={false}
                    selection={detail() ? { row: shown().indexOf(detail()!) } : null}
                    onSelectionChange={select(shown().map((tool) => tool.id))}
                    testID="tools"
                    accessibilityLabel={t("installed.title")}
                    empty={empty()}
                    style={fitTable(shown().length)}
                  />
                </TableCard>
              )}
              {terminal && (
                // In a terminal the selected tool is under the table: half the height once one is selected.
                <View class="rounded-md border border-border" style={{ flex: picked() !== null ? 1 : undefined, padding: 12 }}>
                  {inspector()}
                </View>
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
