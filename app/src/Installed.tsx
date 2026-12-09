// The Installed page: what the scan found, one row per tool, and where each tool is installed.
import { computed, platform, resource, Scroll, signal, Text, View } from "nsh";
import { Button, DataTable, Input, Link, Tab, Tabs } from "nsh/base";
import { t } from "nsh/i18n";
import { fromOtherSource, leading, scan } from "./core";
import type { Instance, Recipe, Scan, Source, Text2, ToolReport } from "./core";

type ViewName = "all" | "other_source" | "several" | "outside";

const terminal = platform.idiom === "terminal";

/** A text of the catalog in the language the app shows. */
function local(text: Text2): string {
  return t("lang") === "zh" ? text.zh : text.en;
}

function sourceName(instance: { source: Source; manager?: string | null }): string {
  return instance.manager ?? t(`source.${instance.source}`);
}

function note(tool: ToolReport, instance: Instance): string {
  if (fromOtherSource(tool, instance)) return t("note.other_source");
  return instance.standing === "read-only" ? t("note.read_only") : "";
}

/** `path` with the home directory written as `~`. */
function short(path: string, home: string): string {
  const inside = path.startsWith(home) && /^[\\/]/.test(path.slice(home.length));
  return inside ? `~${path.slice(home.length)}` : path;
}

// The table's texts take the theme's colors: its own default is dark text, on any background.
const tableClasses = {
  headerCell: "text-muted-foreground",
  cell: "text-foreground",
  rowSelected: "bg-accent",
};

function matches(name: string, query: string): boolean {
  return name.toLowerCase().includes(query.trim().toLowerCase());
}

export function Installed() {
  const found = resource(scan);
  const view = signal<ViewName>("all");
  const query = signal("");
  const selected = signal<string | null>(null);

  const tools = computed(() => found()?.report.tools ?? []);
  const others = computed(() => found()?.report.others ?? []);
  const views = computed(() => ({
    all: tools(),
    other_source: tools().filter((tool) => tool.instances.some((instance) => fromOtherSource(tool, instance))),
    several: tools().filter((tool) => tool.instances.length > 1),
  }));
  const shown = computed(() => {
    const name = view();
    return name === "outside" ? [] : views()[name].filter((tool) => matches(tool.name, query()));
  });
  const shownOthers = computed(() => others().filter((other) => matches(other.name, query())));
  const detail = computed(() => shown().find((tool) => tool.id === selected()) ?? null);

  const home = () => found()?.report.home ?? "";
  const rows = computed(() =>
    shown().map((tool) => {
      const instance = leading(tool);
      const more = tool.instances.length - 1;
      return {
        tool: tool.name,
        version: instance.version ?? "",
        source: sourceName(instance),
        note: [note(tool, instance), more > 0 ? t("note.more", { count: more }) : ""].filter(Boolean).join(t("note.separator")),
        path: instance.path ? short(instance.path, home()) : t("detail.not_on_path"),
      };
    }),
  );
  const otherRows = computed(() =>
    shownOthers().map((other) => ({ package: other.name, version: other.version ?? "", source: sourceName(other) })),
  );

  const summary = () => {
    const scanned = found();
    if (!scanned) return found.error() ? t("installed.failed", { error: String(found.error()) }) : t("installed.scanning");
    return t("installed.summary", {
      tools: tools().length,
      instances: tools().reduce((count, tool) => count + tool.instances.length, 0),
      seconds: (scanned.report.elapsed_ms / 1000).toFixed(1),
    });
  };

  const tab = (name: ViewName, count: number) => (
    <Tab selected={view() === name} onPress={() => view.set(name)} class="px-3 py-1">
      <Text class="text-foreground" style={{ fontWeight: view() === name ? "700" : "400" }}>
        {t(`view.${name}`, { count })}
      </Text>
    </Tab>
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
      <View class="flex-1" style={{ padding: terminal ? 0 : 16, gap: terminal ? 0 : 12 }}>
        <View style={{ flexDirection: "row", alignItems: "center", gap: 16 }}>
          <Text class="text-foreground" style={{ fontSize: 20, fontWeight: "700" }}>{t("installed.title")}</Text>
          <Text class="text-muted-foreground" style={{ flex: 1, numberOfLines: 1 }}>{summary()}</Text>
          <Button onPress={() => found.refetch()} disabled={found.loading()} class="px-3 py-1 rounded-md border border-border">
            <Text class="text-foreground">{t("installed.rescan")}</Text>
          </Button>
        </View>

        <View style={{ flexDirection: "row", alignItems: "center", gap: 16, flexWrap: "wrap" }}>
          <Tabs orientation="horizontal" accessibilityLabel={t("installed.views")} class="flex-row" style={{ gap: 4 }}>
            {tab("all", tools().length)}
            {tab("other_source", views().other_source.length)}
            {tab("several", views().several.length)}
            {tab("outside", others().length)}
          </Tabs>
          <Input
            value={query()}
            onChange={(event) => query.set(event.value)}
            placeholder={t("installed.search")}
            class="px-2 py-1 rounded-md border border-border text-foreground"
            style={{ flex: 1, minWidth: 160 }}
          />
        </View>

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
              empty={<Text class="text-muted-foreground">{t("installed.empty")}</Text>}
              style={{ flex: 1 }}
            />
          ) : (
            <DataTable
              columns={[
                { key: "tool", title: t("column.tool"), width: 132 },
                { key: "version", title: t("column.version"), width: 104 },
                { key: "source", title: t("column.source"), width: 136 },
                { key: "note", title: t("column.note"), width: 168 },
                { key: "path", title: t("column.path"), width: 200, grow: 1 },
              ]}
              data={rows()}
              classes={tableClasses}
              columnSelectable={false}
              selection={detail() ? { row: shown().indexOf(detail()!) } : null}
              onSelectionChange={(event) => {
                const row = event.selection?.row;
                selected.set(row == null ? null : (shown()[row]?.id ?? null));
              }}
              testID="tools"
              accessibilityLabel={t("installed.title")}
              empty={<Text class="text-muted-foreground">{found() ? t("installed.empty") : ""}</Text>}
              style={{ flex: terminal ? 1 : 2 }}
            />
          )}
          {view() !== "outside" && (
            // Beside the table in a window. In a terminal, under it: half the height once a tool is selected.
            <View class="rounded-md border border-border" style={{ flex: terminal ? (detail() ? 1 : undefined) : 1, padding: 12 }}>
              {detail() ? (
                <Scroll style={{ flex: 1 }}>
                  <Detail tool={detail()!} scanned={found()!} />
                </Scroll>
              ) : (
                <Text class="text-muted-foreground">{t("installed.pick")}</Text>
              )}
            </View>
          )}
        </View>
      </View>
    </View>
  );
}

/** Where one tool is installed, and how Toolup would install it here. */
function Detail(props: { tool: ToolReport; scanned: Scan }) {
  const entry = () => props.scanned.catalog.get(props.tool.id);
  const recipe = (): Recipe | undefined =>
    entry()?.recipes.find((recipe) => recipe.platforms.includes(props.scanned.report.platform));
  const where = (instance: Instance) => {
    if (!instance.path) return t("detail.not_on_path");
    return instance.active ? t("detail.active") : t("detail.shadowed");
  };

  return (
    <View style={{ gap: 8 }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: 16 }}>
        <Text class="text-foreground" style={{ fontSize: 16, fontWeight: "700" }}>{props.tool.name}</Text>
        {entry() && (
          <Link href={entry()!.homepage}>
            <Text class="text-primary underline">{t("detail.homepage")}</Text>
          </Link>
        )}
      </View>
      {entry() && <Text class="text-muted-foreground">{local(entry()!.description)}</Text>}

      <Text class="text-foreground" style={{ fontWeight: "700" }}>{t("detail.installations")}</Text>
      {props.tool.instances.map((instance) => (
        <View style={{ gap: 0 }}>
          <Text class="text-foreground" style={{ numberOfLines: 1 }}>
            {[instance.version ?? "?", sourceName(instance), where(instance), note(props.tool, instance)].filter(Boolean).join("  ·  ")}
          </Text>
          <Text class="text-muted-foreground" style={{ numberOfLines: 1, textOverflow: "ellipsis-middle", userSelect: "text" }}>
            {instance.path ? short(instance.path, props.scanned.report.home) : (instance.package ?? "")}
          </Text>
        </View>
      ))}

      <RecipeNote recipe={recipe()} />
    </View>
  );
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
