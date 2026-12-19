// The Tasks view: the tasks of this run and of earlier ones, and what the selected one ran and
// printed. A failed task that nothing has answered yet stays at the top, and can be asked for
// once more. A failed task's report for a coding agent goes on the clipboard with one press.
import { Clipboard, computed, effect, platform, resource, Scroll, signal, Text, View } from "nsh";
import type { ClipboardWrite, ScrollRef } from "nsh";
import { DataTable } from "nsh/base";
import { t } from "nsh/i18n";
import type { Ask } from "./Confirm";
import { again, preferences } from "./core";
import type { Report } from "./core";
import { isOver } from "./tasks";
import type { Tasks } from "./tasks";
import { troubleshooting } from "./troubleshoot";
import { mono, short, shortLine, sourceName, statusName, when } from "./text";
import { colorLine } from "./outputColors";
import type { Ink } from "./outputColors";

/** The class of each color of the output: the theme's terminal colors. */
const INKS: Record<Ink, string | undefined> = {
  plain: undefined,
  muted: "text-muted-foreground",
  command: "text-term-command",
  success: "text-term-success",
  warning: "text-term-warning",
  error: "text-term-error",
  link: "text-term-link",
  number: "text-term-number",
};
import { Button } from "./ui/button";
import { Card } from "./ui/card";
import { fitTable, TABLE_HEADER, TABLE_ROW, tableClasses } from "./ui/table";
import { headerTitle, TableCard } from "./ui/table-card";
import { Icon } from "./ui/icon";
import { HAIRLINE } from "./ui/separator";
import { TITLE_CLASS } from "./ui/section-title";
import chevronIcon from "./icons/chevron-right.svg";

const terminal = platform.idiom === "terminal";
/** The interface draws the end of a long output: a package manager may print thousands of lines. */
const SHOWN_LINES = 400;
/** In a window, the height of the output under its open row: a long one scrolls inside it. */
const OUTPUT_HEIGHT = 360;

export function TaskPanel(props: { tasks: Tasks; home: string; report: Report | undefined; onAsk: (ask: Ask) => void }) {
  const list = props.tasks.listed;
  const task = props.tasks.current;
  // Every event gives the task a new value. The panel is built once per answer to "is there a
  // task", so that an event does not build it again and put its scroll view back at the top.
  const some = computed(() => task() !== null);
  const rows = computed(() =>
    list().map((task) => ({
      tool: task.plan.name,
      action: t(`action.${task.plan.action}`),
      source: sourceName({ source: task.plan.source }),
      status: statusName(task.status),
      ended: task.ended === null ? "" : when(task.ended),
    })),
  );
  const output = computed(() => {
    const lines = task()?.lines ?? [];
    const cut = Math.max(0, lines.length - SHOWN_LINES);
    const hidden = cut + (task()?.earlier ?? 0);
    const shown = lines.slice(cut).map((line) => shortLine(line, props.home));
    return (hidden > 0 ? [t("tasks.earlier", { count: hidden }), ...shown] : shown).join("\n");
  });
  // What asking once more for the failed task would run on the machine as it is now. The plan of
  // a task stays the same value from event to event, so this asks the core once per task.
  const failed = computed(() => (task()?.status === "failed" ? task()!.plan : null));
  const retry = resource(
    () => ({ plan: failed(), report: props.report }),
    (asked) => (asked.plan && asked.report ? again(asked.report, asked.plan) : Promise.resolve(null)),
  );
  const offered = () => (failed() && !retry.loading() ? (retry() ?? null) : null);
  const busy = () => props.tasks.active().some((active) => active.plan.tool === task()?.plan.tool);
  // What became of the last copy, and of which task's report.
  const copied = signal<{ key: string; result: ClipboardWrite | "error" } | null>(null);
  const copy = async () => {
    const shown = task();
    if (!shown) return;
    // The settings change what a command does, so the report has them when the core answers.
    const settings = await preferences().catch(() => undefined);
    const text = troubleshooting(shown, props.home, props.report, settings);
    const result = await Clipboard.writeText(text).catch((): "error" => "error");
    copied.set({ key: shown.key, result });
  };
  const copyResult = () => (copied()?.key === task()?.key ? copied()!.result : null);

  // Follow the output as it grows.
  let log: ScrollRef | undefined;
  effect(() => {
    output();
    log?.scrollToEnd({ animated: false });
  });

  // What the shown task ran and printed: its heading and buttons, its notes, its output.
  // What can be done with the shown task: stop it, ask for it once more, copy its report.
  const buttons = () => (
    <>
              {!isOver(task()!.status) && task()!.id !== null && (
                <Button variant="outline" size="sm" onPress={() => props.tasks.cancel(task()!.id!)} testID="task-cancel">
                  {t("tasks.cancel")}
                </Button>
              )}
              {offered() && (
                <Button
                  variant="outline"
                  size="sm"
                  onPress={() => props.onAsk({ title: t(`confirm.${offered()!.plan.action}`, { tool: offered()!.plan.name }), offers: [offered()!] })}
                  disabled={busy()}
                  testID="task-retry"
                >
                  {t("tasks.retry")}
                </Button>
              )}
              {task()!.status === "failed" && (
                <Button variant="outline" size="sm" onPress={copy} testID="task-copy" accessibilityHint={t("tasks.copy_hint")}>
                  {copyResult() === "written" || copyResult() === "requested" ? t("tasks.copied") : t("tasks.copy")}
                </Button>
              )}
    </>
  );
  const heading = () => t("tasks.heading", { action: t(`action.${task()!.plan.action}`), tool: task()!.plan.name, status: statusName(task()!.status) });
  // The output, colored in a window as a terminal colors it (outputColors).
  const outputText = () => (
    <Text class="text-foreground" testID="task-output" style={{ ...mono, fontSize: 12, lineHeight: 18, userSelect: "text" }}>
      {output()
        ? terminal
          ? output()
          : output()
              .split("\n")
              .map((line, index) =>
                colorLine(line).map((piece, at) => <Text class={INKS[piece.ink]}>{index > 0 && at === 0 ? `\n${piece.text}` : piece.text}</Text>),
              )
        : task()!.status === "queued"
          ? t("tasks.waiting")
          : ""}
    </Text>
  );
  const follow = (node: ScrollRef | undefined) => {
    log = node;
    // A row opened on a task that is over: its output starts at its end too.
    setTimeout(() => node?.scrollToEnd({ animated: false }), 0);
  };
  // In a window, under the open row's line in its grey frame: the file with all of the output and
  // the buttons, then why it failed, then the output. The row says what the task is and how it
  // stands; its text and this are in line.
  const windowDetail = () => (
    <View style={{ height: OUTPUT_HEIGHT }} testID="task-detail" accessibilityLabel={heading()}>
      {/* A faint line under the row's, from where its text starts to where it ends. */}
      <View class="bg-foreground/[0.08]" style={{ height: HAIRLINE, marginHorizontal: 8 }} testID="task-rule" />
      <View class="flex-row items-center gap-2 px-2" style={{ minHeight: 32 }}>
        <Text class="text-xs text-muted-foreground" style={{ flex: 1, numberOfLines: 1, textOverflow: "ellipsis-middle", userSelect: "text" }}>
          {task()!.file ? t("tasks.file", { path: short(task()!.file!, props.home) }) : ""}
        </Text>
        {buttons()}
      </View>
      {copyResult() === "failed" || copyResult() === "error" ? (
        <Text class="text-xs text-destructive px-2" style={{ paddingBottom: 6 }}>{t("tasks.copy_failed")}</Text>
      ) : null}
      {task()!.message ? (
        <Text class="text-xs text-destructive px-2" style={{ paddingBottom: 6, userSelect: "text" }}>{shortLine(task()!.message!, props.home)}</Text>
      ) : null}
      <Scroll ref={follow} style={{ flex: 1 }}>
        <View class="px-2" style={{ paddingTop: 4, paddingBottom: 12 }}>{outputText()}</View>
      </Scroll>
    </View>
  );

  const detail = () => (
    <>
            <View style={{ flexDirection: "row", alignItems: "center", gap: 16 }}>
              <Text class="text-base text-card-foreground" style={{ flex: 1, numberOfLines: 1 }}>
                {heading()}
              </Text>
              {buttons()}
            </View>
            {copyResult() === "failed" || copyResult() === "error" ? (
              <Text class="text-destructive">{t("tasks.copy_failed")}</Text>
            ) : null}
            {task()!.message ? (
              <Text class="text-destructive" style={{ userSelect: "text" }}>{shortLine(task()!.message!, props.home)}</Text>
            ) : null}
            {task()!.file ? (
              <Text class="text-muted-foreground" style={{ numberOfLines: 1, textOverflow: "ellipsis-middle", userSelect: "text" }}>
                {t("tasks.file", { path: short(task()!.file!, props.home) })}
              </Text>
            ) : null}
            <View style={{ flex: 1 }}>
              <Scroll ref={follow} style={{ flex: 1 }}>
                {outputText()}
              </Scroll>
            </View>
    </>
  );

  // ---- In a window: one list. A row opens under itself to what its task ran and printed; the
  // newest opens by itself, so a task that runs is open, and a press on the open row closes it.
  // The shown task's row is open unless the user closed it. Computed, so that an event of the
  // task, which gives it a new value, does not build its output again.
  const closedKey = signal<string | null>(null);
  const openKey = computed(() => {
    const key = task()?.key ?? null;
    return key === closedKey() ? null : key;
  });
  const press = (key: string) => {
    if (key === openKey()) {
      closedKey.set(key);
      return;
    }
    props.tasks.pick(key);
    closedKey.set(null);
  };
  // The list is built again only when a task comes or goes, not on each line a task prints.
  const keys = computed(() => list().map((one) => one.key).join("\n"));
  // The columns, as wide as the table's were; the tool's takes the room left.
  const COLUMNS = [
    { key: "tool", width: 132, grow: true, muted: false },
    { key: "action", width: 96, grow: false, muted: false },
    { key: "source", width: 128, grow: false, muted: true },
    { key: "status", width: 104, grow: false, muted: false },
    { key: "ended", width: 144, grow: false, muted: true },
  ] as const;
  const cellStyle = (column: (typeof COLUMNS)[number]) =>
    column.grow ? { flexGrow: 1, flexShrink: 1, flexBasis: column.width, minWidth: 0 } : { width: column.width, flexShrink: 0 };
  const header = () => (
    // The card gives the 8 points in, as it does a table's.
    <View class="flex-row items-center" style={{ height: TABLE_HEADER }}>
      {COLUMNS.map((column) => (
        <View class="px-2" style={cellStyle(column)}>
          <Text class={TITLE_CLASS} style={{ numberOfLines: 1 }}>{t(`column.${column.key}`)}</Text>
        </View>
      ))}
      <View style={{ width: 32 }} />
    </View>
  );
  const row = (key: string, index: number) => {
    const open = () => openKey() === key;
    const text = (column: (typeof COLUMNS)[number]) => rows()[index]?.[column.key] ?? "";
    // An open row and what its task printed are one grey frame, the row its first line.
    return (
      <View class="rounded-lg border-y border-card" classList={{ "bg-foreground/[0.06]": open(), "hover:bg-foreground/[0.03]": !open() }}>
      <View
        class="flex-row items-center"
        style={{ height: TABLE_ROW - 2 }}
        onPress={() => press(key)}
        accessible
        role="button"
        accessibilityLabel={COLUMNS.map(text).filter((one) => one !== "").join(" ")}
        accessibilityState={{ expanded: open() }}
        testID={`task-${index}`}
      >
        {COLUMNS.map((column) => (
          <View class="px-2" style={cellStyle(column)}>
            <Text class={column.muted ? "text-[13px] text-muted-foreground" : "text-[13px] text-foreground"} style={{ numberOfLines: 1 }}>
              {text(column)}
            </Text>
          </View>
        ))}
        <View class="items-center justify-center" style={{ width: 32, transform: [{ rotate: open() ? "90deg" : "0deg" }], transitionProperty: "transform", transitionDuration: 150 }}>
          <Icon src={chevronIcon} color="muted-foreground" />
        </View>
      </View>
      {open() ? windowDetail() : null}
      </View>
    );
  };
  const windowList = () => (
    <Scroll style={{ flex: 1 }}>
      <TableCard>
        <View testID="tasks" accessibilityLabel={t("tasks.title")}>
          {header()}
          {keys() === "" ? (
            <Text class="text-[13px] text-muted-foreground" style={{ paddingHorizontal: 8, paddingVertical: 14 }}>{t("tasks.empty")}</Text>
          ) : null}
          {(keys() === "" ? [] : keys().split("\n")).map((key, index) => (
            row(key, index)
          ))}
        </View>
      </TableCard>
    </Scroll>
  );

  return terminal ? (
    // In a terminal: the tasks over the selected one's output: a line of a command's output is long.
    <View class="flex-1" style={{ gap: 0 }}>
      <TableCard>
        <DataTable
          columns={[
            { key: "tool", title: t("column.tool"), width: 132, grow: 1 },
            { key: "action", title: t("column.action"), width: 96 },
            { key: "source", title: t("column.source"), width: 128, cellClass: "text-muted-foreground" },
            { key: "status", title: t("column.status"), width: 104 },
            { key: "ended", title: t("column.ended"), width: 144, cellClass: "text-muted-foreground" },
          ]}
          data={rows()}
          classes={tableClasses}
          renderHeaderCell={terminal ? undefined : headerTitle}
          rowHeight={terminal ? undefined : TABLE_ROW}
          headerHeight={terminal ? undefined : TABLE_HEADER}
          columnSelectable={false}
          selection={task() ? { row: list().indexOf(task()!) } : null}
          onSelectionChange={(event) => {
            const row = event.selection?.row;
            props.tasks.pick(row == null ? null : (list()[row]?.key ?? null));
          }}
          testID="tasks"
          accessibilityLabel={t("tasks.title")}
          empty={<Text class="text-muted-foreground">{t("tasks.empty")}</Text>}
          style={fitTable(list().length)}
        />
      </TableCard>
      <Card class="" style={{ flex: some() ? 2 : undefined }}>
        {some() ? (
          detail()
        ) : (
          <Text class="text-muted-foreground">{t("tasks.none")}</Text>
        )}
      </Card>
    </View>
  ) : (
    windowList()
  );
}
