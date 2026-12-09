// The tasks the core runs, as the interface follows them, after the tasks of earlier runs.
import { computed, signal } from "nsh";
import { cancel, events, history, start } from "./core";
import type { Offer, Past, Plan, Report, Status, TaskEvent } from "./core";

export type Task = {
  /** Tells the task from every other one, of this run and of earlier runs. */
  key: string;
  /** Its number in this run's queue. `null` for a task of an earlier run. */
  id: number | null;
  plan: Plan;
  /** The plan's steps as text. */
  steps: string[];
  status: Status;
  /** Why it failed. */
  message: string | null;
  /** The commands it ran and what they printed. Of an earlier run's task, the end of that. */
  lines: string[];
  /** How many lines before `lines` are left out. */
  earlier: number;
  /** When it ended, in seconds since 1970. */
  ended: number | null;
  /** The file in the history that has all of it. */
  file: string | null;
};

export function isOver(status: Status): boolean {
  return status !== "queued" && status !== "running";
}

function fromHistory(past: Past): Task {
  const { plan, steps, status, message, output, ended } = past.record;
  return { key: `past:${past.file}`, id: null, plan, steps, status, message, lines: output, earlier: past.earlier, ended, file: past.file };
}

/**
 * A failed task is open while no later task of its tool succeeded or failed: nothing has
 * answered the failure yet.
 */
function isOpen(tasks: Task[], index: number): boolean {
  const task = tasks[index];
  if (task.status !== "failed") return false;
  const answers = (later: Task) => later.plan.tool === task.plan.tool && (later.status === "succeeded" || later.status === "failed");
  return !tasks.slice(index + 1).some(answers);
}

/**
 * The tasks of earlier runs and of this one. `onOver` runs when a task of this run ends, whatever
 * way: the machine may have changed.
 */
export function createTasks(onOver: () => void) {
  // In the order they were added: the history, then this run.
  const tasks = signal<Task[]>([]);
  const failure = signal<string | null>(null);
  const picked = signal<string | null>(null);
  let cursor = 0;
  let following = false;

  history().then(
    (past) => tasks.set([...past.map(fromHistory), ...tasks()]),
    (error) => failure.set(String(error)),
  );

  function apply(batch: TaskEvent[]): boolean {
    const next = tasks().map((task) => ({ ...task }));
    let ended = false;
    for (const event of batch) {
      if (event.event === "task") {
        next.push({
          key: `run:${event.id}`,
          id: event.id,
          plan: event.plan,
          steps: event.lines,
          status: "queued",
          message: null,
          lines: [],
          earlier: 0,
          ended: null,
          file: null,
        });
        continue;
      }
      const task = next.find((task) => task.id === event.id);
      if (!task) continue;
      if (event.event === "line") task.lines = [...task.lines, event.text];
      else {
        task.status = event.status;
        task.message = event.message;
        if (isOver(event.status)) {
          task.ended = event.at;
          task.file = event.file ?? null;
          ended = true;
        }
      }
    }
    tasks.set(next);
    return ended;
  }

  // Reads the events while a task is waiting or running.
  async function follow() {
    if (following) return;
    following = true;
    try {
      do {
        const batch = await events(cursor);
        cursor = batch.cursor;
        if (batch.events.length > 0 && apply(batch.events)) onOver();
      } while (tasks().some((task) => !isOver(task.status)));
    } catch (error) {
      failure.set(String(error));
    } finally {
      following = false;
    }
  }

  // The open failures first, then the others. Each group has its newest task first.
  const listed = computed(() => {
    const all = tasks();
    const open = new Set(all.filter((_, index) => isOpen(all, index)));
    const newestFirst = [...all].reverse();
    return [...newestFirst.filter((task) => open.has(task)), ...newestFirst.filter((task) => !open.has(task))];
  });

  return {
    tasks,
    listed,
    /** The task to show: the one the user picked, else the newest. */
    current: computed(() => tasks().find((task) => task.key === picked()) ?? tasks().at(-1) ?? null),
    pick: (key: string | null) => picked.set(key),
    /** Why the tasks could not be read, started or followed, when that happened. */
    failure,
    active: () => tasks().filter((task) => !isOver(task.status)),
    /** The tasks of one tool, newest first. */
    of: (tool: string) => tasks().filter((task) => task.plan.tool === tool).reverse(),
    /** Starts one task per offer, in order, and shows the newest. */
    async run(report: Report, offers: Offer[]) {
      failure.set(null);
      picked.set(null);
      try {
        for (const offer of offers) await start(report, offer.request);
      } catch (error) {
        failure.set(String(error));
      }
      await follow();
    },
    cancel,
  };
}

export type Tasks = ReturnType<typeof createTasks>;
