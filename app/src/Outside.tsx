// What is installed beside the catalog's tools: the packages the user (or an agent for the user)
// asked a package manager for, the ones that came in with them, and commands of unknown origin.
// Each list has a card with its count, which picks the list. The newest installs come first: what
// somebody installed without telling the user is among them.
import { computed, signal, Text, View } from "nsh";
import { DataTable, Tab, Tabs } from "nsh/base";
import type { DataTableCell } from "nsh/base";
import { t } from "nsh/i18n";
import { packageAsTool, updatable } from "./core";
import { NotOnList } from "./List";
import type { OtherPackage, Report, Stray, ToolReport } from "./core";
import { day, matches, mono, short, sourceName, when } from "./text";
import { Badge } from "./ui/badge";
import { Row, Section, small } from "./ui/section";
import { CELL_TEXT, cellMuted, cellText, fitTable, TABLE_HEADER, TABLE_ROW, tableClasses } from "./ui/table";
import { Chevron, headerTitle, TableCard } from "./ui/table-card";
import { terminal } from "./ui/utils";
import { figures, hold, Lane, target, versionText } from "./Version";

const LISTS = ["packages", "dependencies", "strays"] as const;
export type OutsideList = (typeof LISTS)[number];

/** The width of a row's label in the details of a package or a command. */
export const LABEL = 76;

/** The lists of the page, and which one it shows. */
export function createOutside(report: () => Report | undefined, query: () => string) {
  const list = signal<OutsideList>("packages");
  const newest = (a: OtherPackage, b: OtherPackage) => (b.installed_at ?? 0) - (a.installed_at ?? 0) || a.name.localeCompare(b.name);
  const others = () => report()?.others ?? [];
  const packages = computed(() => others().filter((other) => !other.dependency).sort(newest));
  const dependencies = computed(() => others().filter((other) => other.dependency).sort(newest));
  // The core has the ones that changed last first.
  const strays = computed(() => report()?.strays ?? []);
  // One value for a package as long as the report is the same: the details plan by it.
  const tools = computed(() => new Map(others().map((other) => [other.id, packageAsTool(other)])));
  const shownPackages = computed(() => {
    if (list() === "strays") return [];
    const all = list() === "packages" ? packages() : dependencies();
    return all.filter((other) => [other.name, ...other.bins].some((name) => matches(name, query())));
  });
  const shownStrays = computed(() => (list() === "strays" ? strays().filter((stray) => matches(stray.name, query())) : []));
  return {
    list,
    count: (name: OutsideList) => ({ packages, dependencies, strays })[name]().length,
    shownPackages,
    shownStrays,
    /** The ids down the table: a command of unknown origin goes by its path. */
    ids: () => (list() === "strays" ? shownStrays().map((stray) => stray.path) : shownPackages().map((other) => other.id)),
    package: (id: string | null) => shownPackages().find((other) => other.id === id) ?? null,
    stray: (id: string | null) => shownStrays().find((stray) => stray.path === id) ?? null,
    tool: (id: string | null) => (id === null ? null : (tools().get(id) ?? null)),
    /** The packages the user asked for that have an update. A dependency moves with what needs it. */
    updates: computed((): ToolReport[] =>
      packages().filter((other) => other.instances.some(updatable)).map((other) => tools().get(other.id)!),
    ),
  };
}

export type Outside = ReturnType<typeof createOutside>;

/** The counts of the three lists, each a card (in a terminal a tab) that shows its list. */
export function OutsideFigures(props: { outside: Outside }) {
  const label = (name: OutsideList) => t(`outside.${name}`);
  const selected = (name: OutsideList) => props.outside.list() === name;
  return (
    <Tabs
      orientation="horizontal"
      accessibilityLabel={t("nav.outside")}
      class="flex-row"
      style={terminal ? { gap: 4, flexWrap: "wrap" } : { gap: 12, marginBottom: 8 }}
    >
      {LISTS.map((name) => (
        <Tab
          selected={selected(name)}
          onPress={() => props.outside.list.set(name)}
          accessibilityLabel={`${label(name)} ${props.outside.count(name)}`}
          class={
            terminal ? "px-3 py-1" : "flex-1 bg-card rounded-[14px] border-[0.5px] border-border px-4 py-3 gap-1 hover:bg-card/60 selected:border-foreground"
          }
          testID={`outside-${name}`}
        >
          {terminal ? (
            <Text class="text-foreground" style={{ fontWeight: selected(name) ? "700" : "400" }}>{`${label(name)} ${props.outside.count(name)}`}</Text>
          ) : (
            <>
              <Text class="text-sm font-light text-foreground" style={{ numberOfLines: 1 }}>{label(name)}</Text>
              <Text class="text-2xl font-light text-foreground" style={figures}>{String(props.outside.count(name))}</Text>
            </>
          )}
        </Tab>
      ))}
    </Tabs>
  );
}

/** Where a command is, without its name. A directory of commands is its own place. */
function place(stray: Stray, home: string): string {
  const path = short(stray.path, home);
  return stray.commands == null ? path.replace(/[\\/][^\\/]*$/, "") || "/" : path;
}

function strayName(stray: Stray): string {
  return stray.commands == null ? stray.name : t("outside.commands_in", { count: stray.commands });
}

/** `extra`: whether the package is not on the user's list. */
type TableProps = { outside: Outside; home: string; extra: (id: string) => boolean; chosen: string | null; onSelect: (id: string | null) => void };

/** The table of the list the page shows. Each list has a table of its own: a table keeps the columns it started with. */
export function OutsideTable(props: TableProps) {
  const table = (list: OutsideList) => (
    <ListTable list={list} outside={props.outside} home={props.home} extra={props.extra} chosen={props.chosen} onSelect={props.onSelect} />
  );
  return (
    <>{props.outside.list() === "packages" ? table("packages") : props.outside.list() === "dependencies" ? table("dependencies") : table("strays")}</>
  );
}

function ListTable(props: TableProps & { list: OutsideList }) {
  const list = () => props.list;
  // Together 431 points in a window at the least, as the other tables' columns.
  const columns = () => {
    const date = { width: terminal ? 80 : 74 };
    const go = terminal ? [] : [{ key: "go", title: "", width: 32 }];
    if (list() === "strays") {
      return [
        { key: "name", title: t("column.command"), width: terminal ? 176 : 145, grow: 1 },
        { key: "place", title: t("column.place"), width: terminal ? 240 : 180, grow: 1 },
        { key: "date", title: t("column.changed"), ...date },
        ...go,
      ];
    }
    return [
      { key: "name", title: t("column.package"), width: terminal ? 176 : list() === "packages" ? 111 : 105, grow: 1 },
      { key: "version", title: t("column.version"), width: terminal ? 168 : 130, grow: 1 },
      list() === "packages"
        ? { key: "source", title: t("column.source"), width: 84 }
        : { key: "needed", title: t("column.needed_by"), width: 90, grow: 1 },
      { key: "date", title: t("column.installed_at"), ...date },
      ...go,
    ];
  };
  const date = (seconds: number | null | undefined) => (seconds == null ? "" : day(seconds));
  const rows = computed((): Record<string, string>[] =>
    list() === "strays"
      ? props.outside.shownStrays().map((stray) => ({ name: strayName(stray), place: place(stray, props.home), date: date(stray.changed_at) }))
      : props.outside.shownPackages().map((other) => ({
          name: other.name,
          version: versionText(other.instances[0]),
          source: sourceName(other.instances[0]),
          needed: neededBy(other),
          date: date(other.installed_at),
        })),
  );
  const cell = (value: DataTableCell) => {
    if (value.key === "go") return <Chevron />;
    const instance = value.key === "version" ? props.outside.shownPackages()[value.row]?.instances[0] : undefined;
    const named = value.key === "name" ? props.outside.shownPackages()[value.row] : undefined;
    if (named && props.extra(named.id)) {
      return (
        <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
          <Text class={cellText} style={{ numberOfLines: 1, flexShrink: 1 }}>{value.text}</Text>
          <NotOnList />
        </View>
      );
    }
    if (instance) {
      return (
        <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
          <Lane from={instance.version ?? ""} to={target(instance)} marked quiet={!terminal} size={terminal ? undefined : CELL_TEXT} />
          {hold(instance) ? <Text class={cellMuted} style={{ numberOfLines: 1 }}>{hold(instance)}</Text> : null}
        </View>
      );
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
        selection={{ row: props.chosen !== null && props.outside.ids().includes(props.chosen) ? props.outside.ids().indexOf(props.chosen) : null }}
        onSelectionChange={(event) => {
          const row = event.selection?.row;
          props.onSelect(row == null ? null : (props.outside.ids()[row] ?? null));
        }}
        testID="others"
        accessibilityLabel={`${t(`outside.${list()}`)} ${props.outside.count(list())}`}
        empty={<Text class="text-muted-foreground">{t(props.outside.count(list()) > 0 ? "installed.empty" : "outside.none")}</Text>}
        style={fitTable(rows().length)}
      />
    </TableCard>
  );
}

function neededBy(other: OtherPackage): string {
  const names = other.needed_by ?? [];
  return names.length > 0 ? names.join(t("note.separator")) : t("outside.needed_by_none");
}

/** What the scan knows of a package beside its installations: its commands, what needs it, when it came. */
export function AboutPackage(props: { other: OtherPackage }) {
  const text = (value: string) => <Text class={`${small} text-foreground`} style={{ userSelect: "text" }}>{value}</Text>;
  const needed = () => (props.other.needed_by ?? []).length > 0;
  return (
    <Section title={t("outside.about")}>
      <View style={{ gap: terminal ? 0 : 8 }} testID="about-package">
        <Row label={t("outside.bins")} width={LABEL}>
          {text(props.other.bins.length > 0 ? props.other.bins.join(t("note.separator")) : t("outside.no_bins"))}
        </Row>
        {props.other.dependency || needed() ? (
          <Row label={t("column.needed_by")} width={LABEL}>
            {text(neededBy(props.other))}
            {needed() ? <Text class={`${small} text-muted-foreground`}>{t("outside.needed_why")}</Text> : null}
          </Row>
        ) : null}
        {props.other.installed_at == null ? null : (
          <Row label={t("column.installed_at")} width={LABEL}>{text(when(props.other.installed_at))}</Row>
        )}
        {props.other.problem ? (
          <Row label={t("outside.update_check")} width={LABEL}>
            <Text class={`${small} text-destructive`} style={{ userSelect: "text" }}>{t("updates.problem", { problem: props.other.problem })}</Text>
          </Row>
        ) : null}
      </View>
    </Section>
  );
}

/** The details of a command of unknown origin. Toolup changes nothing about it. */
export function StrayDetail(props: { stray: Stray; home: string }) {
  const path = (value: string) => <Text class="text-xs leading-[18px] text-foreground" style={{ ...mono, userSelect: "text" }}>{short(value, props.home)}</Text>;
  const where = () => t(props.stray.on_path ? "detail.active_directory" : "detail.not_on_path");
  return (
    <View style={{ gap: terminal ? 8 : 24 }} testID="stray">
      <View class="flex-row items-center gap-3" style={{ minHeight: terminal ? undefined : 32 }}>
        <Text class={terminal ? "text-lg text-foreground" : "text-sm text-foreground"} style={{ flex: 1, numberOfLines: 1, paddingLeft: terminal ? 0 : 16.5 }}>
          {strayName(props.stray)}
        </Text>
        {terminal ? <Text class="text-muted-foreground">{where()}</Text> : <Badge variant="secondary">{where()}</Badge>}
      </View>
      <Section title={t("outside.origin")}>
        <View style={{ gap: terminal ? 0 : 8 }}>
          <Text class={`${small} text-foreground`}>{t(props.stray.commands == null ? "outside.stray_why" : "outside.stray_directory")}</Text>
          <Row label={t("column.place")} width={LABEL}>{path(props.stray.path)}</Row>
          {props.stray.real_path ? <Row label={t("outside.links_to")} width={LABEL}>{path(props.stray.real_path)}</Row> : null}
          {props.stray.changed_at == null ? null : (
            <Row label={t("column.changed")} width={LABEL}>
              <Text class={`${small} text-foreground`}>{when(props.stray.changed_at)}</Text>
            </Row>
          )}
        </View>
      </Section>
    </View>
  );
}
