// The Tasks view: the tasks of this run and of earlier ones, and what the selected one ran and
// printed. A failed task that nothing has answered yet stays at the top, and can be asked for
// once more. A failed task's report for a coding agent goes on the clipboard with one press.
import { Clipboard, computed, effect, platform, resource, Scroll, signal, Text, View } from "nsh";
import type { ClipboardWrite, ScrollRef } from "nsh";
import { Button, DataTable } from "nsh/base";
import { t } from "nsh/i18n";
import type { Ask } from "./Confirm";
import { again, preferences } from "./core";
import type { Report } from "./core";
import { isOver } from "./tasks";
import type { Tasks } from "./tasks";
import { troubleshooting } from "./troubleshoot";
import { buttonClass, mono, ROW, short, shortLine, sourceName, statusName, tableClasses, tableStyle, when } from "./text";

const terminal = platform.idiom === "terminal";
/** The interface draws the end of a long output: a package manager may print thousands of lines. */
const SHOWN_LINES = 400;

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

  return (
    // The tasks over the selected one's output: a line of a command's output is long.
    <View class="flex-1" style={{ gap: terminal ? 0 : 12 }}>
      <DataTable
        columns={[
          { key: "tool", title: t("column.tool"), width: 132, grow: 1, cellClass: "font-semibold" },
          { key: "action", title: t("column.action"), width: 96 },
          { key: "source", title: t("column.source"), width: 128, cellClass: "text-muted-foreground" },
          { key: "status", title: t("column.status"), width: 104 },
          { key: "ended", title: t("column.ended"), width: 144, cellClass: "text-muted-foreground" },
        ]}
        data={rows()}
        classes={tableClasses}
        rowHeight={ROW}
        columnSelectable={false}
        selection={task() ? { row: list().indexOf(task()!) } : null}
        onSelectionChange={(event) => {
          const row = event.selection?.row;
          props.tasks.pick(row == null ? null : (list()[row]?.key ?? null));
        }}
        testID="tasks"
        accessibilityLabel={t("tasks.title")}
        empty={<Text class="text-muted-foreground">{t("tasks.empty")}</Text>}
        style={tableStyle}
      />
      <View class={terminal ? "rounded-md border border-border" : "rounded-md border border-border bg-card"} style={{ flex: some() ? 2 : undefined, padding: terminal ? 12 : 14, gap: terminal ? 0 : 8 }}>
        {some() ? (
          <>
            <View style={{ flexDirection: "row", alignItems: "center", gap: 16 }}>
              <Text class="text-foreground" style={{ flex: 1, fontSize: 15, fontWeight: "600", numberOfLines: 1 }}>
                {t("tasks.heading", { action: t(`action.${task()!.plan.action}`), tool: task()!.plan.name, status: statusName(task()!.status) })}
              </Text>
              {!isOver(task()!.status) && task()!.id !== null && (
                <Button onPress={() => props.tasks.cancel(task()!.id!)} class={buttonClass} testID="task-cancel">
                  <Text class="text-foreground">{t("tasks.cancel")}</Text>
                </Button>
              )}
              {offered() && (
                <Button
                  onPress={() => props.onAsk({ title: t(`confirm.${offered()!.plan.action}`, { tool: offered()!.plan.name }), offers: [offered()!] })}
                  disabled={busy()}
                  class={buttonClass}
                  testID="task-retry"
                >
                  <Text class={busy() ? "text-muted-foreground" : "text-foreground"}>{t("tasks.retry")}</Text>
                </Button>
              )}
              {task()!.status === "failed" && (
                <Button onPress={copy} class={buttonClass} testID="task-copy" accessibilityHint={t("tasks.copy_hint")}>
                  <Text class="text-foreground">{copyResult() === "written" || copyResult() === "requested" ? t("tasks.copied") : t("tasks.copy")}</Text>
                </Button>
              )}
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
            {/* The output in its own frame: a long one starts above the frame's edge. */}
            <View class={terminal ? "" : "bg-background border border-border rounded-md"} style={{ flex: 1, padding: terminal ? 0 : 10 }}>
              <Scroll ref={(node) => (log = node)} style={{ flex: 1 }}>
                <Text class="text-foreground" testID="task-output" style={{ ...mono, fontSize: 12, userSelect: "text" }}>
                  {output() || (task()!.status === "queued" ? t("tasks.waiting") : "")}
                </Text>
              </Scroll>
            </View>
          </>
        ) : (
          <Text class="text-muted-foreground">{t("tasks.none")}</Text>
        )}
      </View>
    </View>
  );
}
