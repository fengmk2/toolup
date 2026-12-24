// The user's list beside this machine: what the list names and is missing, what is installed and
// not on it, what is on it, and the entries that need a look. Each of the four has a card with its
// count, which picks it. "Install" asks one question about all that can be installed now; what
// waits for another tool (an npm package for Node.js) comes after the next scan.
import { computed, signal, Text, View } from "nsh";
import { DataTable, Tab, Tabs } from "nsh/base";
import type { DataTableCell } from "nsh/base";
import { t } from "nsh/i18n";
import type { Ask } from "./Confirm";
import { leading, listing, offer, packageAsTool, refreshList, setList } from "./core";
import type { ListFault, Listing, ListRow, ListStatus, Needed, Offer, Preferences, RefusedPath, Scan, Source, Tool, ToolReport, Unreadable } from "./core";
import notOnListIcon from "./icons/not-on-list.svg";
import { day, matches, short, sourceName, when } from "./text";
import { ToolIcon } from "./ToolIcon";
import { Badge } from "./ui/badge";
import { Icon } from "./ui/icon";
import { Section, small } from "./ui/section";
import { CELL_TEXT, cellMuted, cellText, fitTable, TABLE_HEADER, TABLE_ROW, tableClasses } from "./ui/table";
import { Chevron, headerTitle, TableCard } from "./ui/table-card";
import { terminal } from "./ui/utils";
import { figures, Lane, target, versionText } from "./Version";

const PARTS = ["missing", "extra", "listed", "others"] as const;
export type Part = (typeof PARTS)[number];

/** How many of the entries that need a tool its note names. Homebrew may have fifty. */
const NAMED = 3;

/** A row of one of the four tables. `tool`: the installation in the report, for what is installed. */
type Line = { id: string; name: string; tool: ToolReport | null; row: ListRow | null; needed: Needed | null; fault: ListFault | null };

type Key<Kind extends string> = Kind extends `${infer First}-${infer Rest}` ? `${First}_${Key<Rest>}` : Kind;
/** A key of the texts: `needs-newer-app` is `needs_newer_app` there. */
const key = <Kind extends string>(kind: Kind) => kind.replace(/-/g, "_") as Key<Kind>;

/** Why an address or a path is of no use, for the line under its field. */
export function refusedText(refused: RefusedPath): string {
  return t(`list.refused_${key(refused.kind)}`, { detail: refused.kind === "not-written" ? refused.detail : "" });
}

/** Why the link or the file gave no list. */
function unreadableText(problem: Unreadable): string {
  return t(`list.unreadable_${key(problem.kind)}`, { detail: "detail" in problem ? problem.detail : "" });
}

/** What is wrong with the list, and what Toolup works with meanwhile. `null`: nothing. */
export function listProblem(status: ListStatus, home: string): string | null {
  if (!status.problem) return null;
  const problem = t("list.problem", { address: short(status.shown, home), why: unreadableText(status.problem) });
  const meanwhile = status.in_force && status.fetched !== null ? t("list.kept", { at: when(status.fetched) }) : t("list.none_in_force");
  return `${problem} ${meanwhile}`;
}

/** A package the catalog does not have, in the shape of a tool with the one method its registry gives. */
function packageEntry(row: ListRow, platform: Scan["report"]["platform"]): Tool {
  return {
    id: row.id,
    name: row.name,
    description: { en: "", zh: "" },
    homepage: row.page ?? "",
    category: "",
    bins: [],
    recipes: [
      {
        platforms: [platform],
        reason: { en: t("list.package_why"), zh: t("list.package_why") },
        docs: "",
        requires: [],
        method: { source: row.source ?? "unknown", package: row.name },
      },
    ],
  };
}

/** The list, its four tables, and which one the page shows. */
export function createList(scanned: () => Scan | null, query: () => string) {
  const answer = signal<Listing | null>(null);
  const failure = signal<string | null>(null);
  const looking = signal(false);
  const part = signal<Part>("missing");

  // Each comparison answers with the status too. The same one again changes nothing on the page.
  const status = computed(() => answer()?.status ?? null, { equals: (one, other) => JSON.stringify(one) === JSON.stringify(other) });
  const compared = () => answer()?.compared ?? null;

  // Reads the list and compares it with the last scan. A comparison that starts later takes over.
  let latest = 0;
  async function compare() {
    const mine = ++latest;
    try {
      const next = await listing(scanned()?.report ?? null);
      if (mine !== latest) return;
      answer.set(next);
      failure.set(null);
    } catch (error) {
      if (mine === latest) failure.set(String(error));
    }
  }
  // Asks the link, then compares with what it gave.
  async function look(ask: "start" | "daily" | "manual") {
    if (ask === "manual") looking.set(true);
    try {
      await refreshList(ask);
      await compare();
    } catch (error) {
      failure.set(String(error));
    } finally {
      if (ask === "manual") looking.set(false);
    }
  }
  /** Keeps the address and the switch. Another address is asked at once. */
  async function keep(source: string, auto: boolean): Promise<{ preferences: Preferences } | { refused: RefusedPath }> {
    const before = status()?.source ?? "";
    const kept = await setList(source, auto);
    if ("preferences" in kept) {
      const now = kept.preferences.settings.list.source;
      if (now !== before && now !== "") void look("manual");
      else void compare();
    }
    return kept;
  }

  const installed = computed(() => {
    const report = scanned()?.report;
    const packages = (report?.others ?? []).map(packageAsTool);
    return new Map([...(report?.tools ?? []), ...packages].map((tool) => [tool.id, tool]));
  });
  const others = computed(() => new Map((scanned()?.report.others ?? []).map((other) => [other.id, other])));
  const line = (id: string, name: string, more: Partial<Line> = {}): Line => ({
    id,
    name,
    tool: installed().get(id) ?? null,
    row: null,
    needed: null,
    fault: null,
    ...more,
  });
  const lines = computed((): Record<Part, Line[]> => {
    const found = compared();
    if (!found) return { missing: [], extra: [], listed: [], others: [] };
    const rows = (state: ListRow["state"]) => found.rows.filter((row) => row.state === state).map((row) => line(row.id, row.name, { row }));
    const needed = (there: boolean) => found.needed.filter((one) => one.installed === there).map((one) => line(one.id, one.name, { needed: one }));
    // What somebody installed without telling the user is among the newest. A tool of the catalog has no date.
    const at = (one: Line) => others().get(one.id)?.installed_at ?? 0;
    return {
      missing: [...needed(false), ...rows("missing")],
      // An uninstall takes a tool away before the next comparison knows.
      extra: found.extra
        .map((id) => line(id, installed().get(id)?.name ?? id))
        .filter((one) => one.tool !== null)
        .sort((a, b) => at(b) - at(a) || a.name.localeCompare(b.name)),
      listed: [...rows("installed"), ...needed(true)],
      others: [
        ...rows("by-hand"),
        ...rows("unknown"),
        ...rows("not-here"),
        ...found.faults.map((fault, index) => line(`fault:${index}`, fault.entry, { fault })),
      ],
    };
  });
  const shown = computed(() => lines()[part()].filter((one) => matches(one.name, query())));
  const find = (id: string | null) => (id === null ? null : (Object.values(lines()).flat().find((one) => one.id === id) ?? null));
  const extra = computed(() => new Set(compared()?.extra ?? []));

  // What one question can install now: first the tools other entries need.
  const round = computed(() =>
    lines().missing.filter((one) => (one.needed ? one.needed.installs : one.row?.state === "missing" && one.row.after.length === 0)),
  );
  /** The question about every missing entry that can be installed now. `null`: none can. */
  async function installMissing(): Promise<Ask | null> {
    const report = scanned()?.report;
    if (!report) return null;
    const planned = await Promise.all(
      round().map(async (one) => ({ one, offer: await offer(report, { action: "install", tool: one.id }) })),
    );
    const offered = planned.filter((entry): entry is { one: Line; offer: Offer } => entry.offer !== null);
    if (offered.length === 0) return null;
    // A tool the user installs by hand, such as Homebrew, is missing too, and waits for none of these.
    const waiting = lines().missing.filter((one) => one.row?.state === "missing" && one.row.after.length > 0).length;
    return {
      title: t("confirm.install_missing", { count: offered.length }),
      offers: offered.map((entry) => entry.offer),
      picks: Object.fromEntries(offered.map(({ one }) => [one.id, noteOf(one)])),
      note: waiting > 0 ? t("confirm.waiting", { count: waiting }) : undefined,
    };
  }
  const names = (ids: string[]) => ids.map((id) => scanned()?.catalog.get(id)?.name ?? id).join(t("note.separator"));
  // What a missing or installed entry has to say beside its name: who needs it, what it waits for, when it came.
  const noteOf = (one: Line): string => {
    if (one.needed) {
      const by = one.needed.by;
      const some = by.slice(0, NAMED).join(t("note.separator"));
      return by.length > NAMED ? t("list.needed_by_more", { names: some, count: by.length - NAMED }) : t("list.needed_by", { names: some });
    }
    const waits = one.row?.state === "missing" && one.row.after.length > 0 ? t("list.after", { tools: names(one.row.after) }) : "";
    const added = one.row?.added ? t("list.added", { date: when(one.row.added).slice(0, 10) }) : "";
    return [waits, added].filter(Boolean).join(t("note.separator"));
  };

  return {
    status,
    failure,
    looking,
    part,
    /** The user has a list, readable or not: the view shows. */
    isSet: () => (status()?.source ?? "") !== "",
    count: (name: Part) => lines()[name].length,
    lines: shown,
    ids: () => shown().map((one) => one.id),
    round,
    installMissing,
    noteOf,
    compare,
    look,
    keep,
    /** Whether the tool or the package is installed and not on the list in force. */
    isExtra: (id: string) => extra().has(id),
    /** The installation the page shows for a row. */
    tool: (id: string | null) => find(id)?.tool ?? null,
    /** What the page shows of a row that is not installed and that Toolup can say something about. */
    entry: (id: string | null): Tool | undefined => {
      const one = find(id);
      if (!one || one.tool || one.fault) return undefined;
      if (one.row && one.row.state !== "missing" && one.row.state !== "by-hand") return undefined;
      const known = scanned()?.catalog.get(one.id);
      return known ?? (one.row ? packageEntry(one.row, scanned()!.report.platform) : undefined);
    },
    /** A row with nothing to install or uninstall: the page says why. */
    other: (id: string | null) => {
      const one = find(id);
      return one && (one.fault || one.row?.state === "unknown" || one.row?.state === "not-here") ? one : null;
    },
    /** The line under the name of a tool or a package on its page, in each view. */
    mark: (id: string): string => {
      if (extra().has(id)) return t("list.not_on_list");
      const one = find(id);
      return one ? noteOf(one) : "";
    },
  };
}

export type List = ReturnType<typeof createList>;

/** In a table, after the name of what is not on the list: a sign in a window, words in a terminal. */
export function NotOnList() {
  return terminal ? (
    <Text class={cellMuted} style={{ numberOfLines: 1 }}>{t("list.mark")}</Text>
  ) : (
    <View role="image" accessible accessibilityLabel={t("list.not_on_list")} style={{ flexShrink: 0 }}>
      <Icon src={notOnListIcon} size={14} color="muted-foreground" />
    </View>
  );
}

/** The counts of the four parts, each a card (in a terminal a tab) that shows its table. */
export function ListFigures(props: { list: List }) {
  const label = (name: Part) => t(`list.${name}`);
  const selected = (name: Part) => props.list.part() === name;
  // The others are none on most machines, and then have no card.
  const others = computed(() => props.list.count("others") > 0 || selected("others"));
  const parts = () => PARTS.filter((name) => name !== "others" || others());
  return (
    <Tabs
      orientation="horizontal"
      accessibilityLabel={t("nav.list")}
      class="flex-row"
      style={terminal ? { gap: 4, flexWrap: "wrap" } : { gap: 12, marginBottom: 8 }}
    >
      {parts().map((name) => (
        <Tab
          selected={selected(name)}
          onPress={() => props.list.part.set(name)}
          accessibilityLabel={`${label(name)} ${props.list.count(name)}`}
          class={
            terminal ? "px-3 py-1" : "bg-card rounded-[14px] border-[0.5px] border-border px-4 py-3 gap-1 hover:bg-card/60 selected:border-foreground"
          }
          // Four cards in the middle column at its least: a longer name gets a wider card.
          style={terminal ? undefined : { flexGrow: 1, flexShrink: 1, flexBasis: "auto" }}
          testID={`list-${name}`}
        >
          {terminal ? (
            <Text class="text-foreground" style={{ fontWeight: selected(name) ? "700" : "400" }}>{`${label(name)} ${props.list.count(name)}`}</Text>
          ) : (
            <>
              <Text class="text-sm font-light text-foreground" style={{ numberOfLines: 1 }}>{label(name)}</Text>
              <Text class="text-2xl font-light text-foreground" style={figures}>{String(props.list.count(name))}</Text>
            </>
          )}
        </Tab>
      ))}
    </Tabs>
  );
}

/** Why the entry of a row is in "Other", in a few words. */
function stateText(one: Line): string {
  if (one.fault) return t(`list.fault_${key(one.fault.why)}`);
  if (one.row?.state === "by-hand") return t("list.by_hand");
  return t(one.row?.state === "unknown" ? "list.unknown" : "list.not_here");
}

type TableProps = {
  list: List;
  /** How Toolup installs a tool of the catalog here, by its id. */
  method: (id: string) => string;
  installedAt: (id: string) => number | null;
  chosen: string | null;
  onSelect: (id: string | null) => void;
};

/** The table of the part the page shows. Each part has a table of its own: a table keeps the columns it started with. */
export function ListTable(props: TableProps) {
  const table = (part: Part) => (
    <PartTable part={part} list={props.list} method={props.method} installedAt={props.installedAt} chosen={props.chosen} onSelect={props.onSelect} />
  );
  return (
    <>
      {props.list.part() === "missing" ? table("missing") : props.list.part() === "extra" ? table("extra") : props.list.part() === "listed" ? table("listed") : table("others")}
    </>
  );
}

function PartTable(props: TableProps & { part: Part }) {
  // Together 431 points in a window at the least, as the other tables' columns.
  const columns = () => {
    const go = terminal ? [] : [{ key: "go", title: "", width: 32 }];
    const name = (width: number) => ({ key: "name", title: t("column.tool"), width: terminal ? 176 : width, grow: 1 });
    const version = { key: "version", title: t("column.version"), width: terminal ? 168 : 130 };
    if (props.part === "missing") {
      return [name(140), { key: "source", title: t("column.source"), width: terminal ? 120 : 108 }, { key: "note", title: t("column.note"), width: terminal ? 200 : 151, grow: 1 }, ...go];
    }
    if (props.part === "extra") {
      return [name(111), version, { key: "source", title: t("column.source"), width: 84 }, { key: "date", title: t("column.installed_at"), width: terminal ? 80 : 74 }, ...go];
    }
    if (props.part === "listed") return [name(139), version, { key: "source", title: t("column.source"), width: 130, grow: 1 }, ...go];
    return [name(139), { key: "note", title: t("column.note"), width: 260, grow: 1 }, ...go];
  };
  const source = (one: Line) => {
    if (one.tool) return sourceName(leading(one.tool));
    return one.row?.source ? sourceName({ source: one.row.source as Source }) : props.method(one.id);
  };
  const rows = computed((): Record<string, string>[] =>
    props.list.lines().map((one) => {
      const at = props.part === "extra" ? props.installedAt(one.id) : null;
      const note = props.list.noteOf(one);
      return {
        name: one.name,
        version: one.tool ? versionText(leading(one.tool)) : "",
        source: props.part === "listed" ? [source(one), note].filter(Boolean).join(t("note.separator")) : props.part === "others" ? "" : source(one),
        note: props.part === "others" ? stateText(one) : note,
        date: at === null ? "" : day(at),
      };
    }),
  );
  const cell = (value: DataTableCell) => {
    if (value.key === "go") return <Chevron />;
    const one = props.list.lines()[value.row];
    // Four columns leave no room for an icon beside the name, as in the view of packages outside.
    if (value.key === "name" && one && !terminal && props.part !== "extra") {
      return (
        <View style={{ flexDirection: "row", alignItems: "center", gap: 10 }}>
          <View style={{ flexShrink: 0 }}><ToolIcon id={one.id} name={one.name} size={24} /></View>
          <Text class={cellText} style={{ numberOfLines: 1, flexShrink: 1 }}>{value.text}</Text>
        </View>
      );
    }
    if (value.key === "version" && one?.tool) {
      const instance = leading(one.tool);
      return <Lane from={instance.version ?? ""} to={target(instance)} marked={instance.standing !== "read-only"} quiet={!terminal} size={terminal ? undefined : CELL_TEXT} />;
    }
    const style = value.key === "date" ? { ...figures, numberOfLines: 1 } : { numberOfLines: 1 };
    return <Text class={value.key === "name" ? cellText : cellMuted} style={style}>{value.text}</Text>;
  };
  return (
    <TableCard>
      <DataTable
        columns={columns()}
        data={rows()}
        classes={tableClasses}
        renderHeaderCell={terminal ? undefined : headerTitle}
        renderCell={cell}
        rowHeight={terminal ? undefined : TABLE_ROW}
        headerHeight={terminal ? undefined : TABLE_HEADER}
        columnSelectable={false}
        selection={{ row: props.chosen !== null && props.list.ids().includes(props.chosen) ? props.list.ids().indexOf(props.chosen) : null }}
        onSelectionChange={(event) => {
          const row = event.selection?.row;
          props.onSelect(row == null ? null : (props.list.ids()[row] ?? null));
        }}
        testID="list"
        accessibilityLabel={`${t(`list.${props.part}`)} ${props.list.count(props.part)}`}
        empty={<Text class="text-muted-foreground">{t(props.list.count(props.part) > 0 ? "installed.empty" : `list.none_${props.part}`)}</Text>}
        style={fitTable(rows().length)}
      />
    </TableCard>
  );
}

/** The page of an entry with nothing to install: it is not understood, not for this platform, or nobody knows. */
export function OtherDetail(props: { one: Line }) {
  const why = () => {
    if (props.one.fault) return t(`list.fault_${key(props.one.fault.why)}_why`);
    return t(props.one.row?.state === "unknown" ? "list.unknown_why" : "list.not_here_why", { source: props.one.row?.source ? sourceName({ source: props.one.row.source }) : "" });
  };
  return (
    <View style={{ gap: terminal ? 8 : 24 }} testID="list-other">
      <View class="flex-row items-center gap-3" style={{ minHeight: terminal ? undefined : 32 }}>
        <Text class={terminal ? "text-lg text-foreground" : "text-sm text-foreground"} style={{ flex: 1, numberOfLines: 1, paddingLeft: terminal ? 0 : 16.5 }}>
          {props.one.name}
        </Text>
        {terminal ? null : <Badge variant="secondary">{stateText(props.one)}</Badge>}
      </View>
      <Section title={t("list.entry")}>
        <Text class={`${small} text-foreground`} style={{ userSelect: "text" }}>{why()}</Text>
      </Section>
    </View>
  );
}
