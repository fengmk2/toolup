// Toolup's own updates, through NSH's updater. `updater` in nsh.json names the GitHub repository
// and the public key: the app reads `latest.json` of the latest release and checks its signature.
// The app shows each stage itself, in the sidebar and in the settings: the version it found, the
// download as it runs, then the restart. NSH 0.9.0's own prompt shows an alert in a TSX app, with
// nothing on screen while the download runs.
import { computed, locale, platform, signal, untracked } from "nsh";
import { checkForUpdate as check, downloadUpdate, installAndRestart, installOnQuit, shellInfo } from "nsh/updater";
import type { AppUpdate } from "nsh/updater";
import { installedBy } from "./core";

const DAY = 24 * 60 * 60 * 1000;

/** The installed app's version and build. `null` in a development run, which never updates itself. */
export function appVersion(): { version: string; build: number | null } | null {
  const shell = shellInfo();
  return shell.version ? { version: shell.version, build: shell.build ?? null } : null;
}

/** Whether this app updates itself: a packaged windowed app, which Scoop did not install (`by`).
 * The terminal app updates the way it was installed. */
export const updatesItself = (by: string | null) => platform.idiom !== "terminal" && appVersion() !== null && by !== "scoop";

const RELEASES = "https://github.com/fengmk2/toolup/releases/latest/download";

/** The command that updates a copy that `by` installed: Homebrew, Scoop or an install script.
 * `null`: a copy from a release, which the user replaces with the next one. */
export function updateCommand(by: string | null, terminal: boolean, windows: boolean): string | null {
  if (by === "homebrew" && terminal) return "brew upgrade toolup";
  if (by === "scoop") return terminal ? "scoop update toolup" : "scoop update toolup-app";
  if (by === "script" && terminal) return windows ? `irm ${RELEASES}/install.ps1 | iex` : `curl -fsSL ${RELEASES}/install.sh | sh`;
  return null;
}

/** Where the app's own update stands. */
export type Stage =
  /** No check found anything yet, or a check the user did not ask for failed. */
  | { stage: "idle" }
  /** The user asked, and the check runs. */
  | { stage: "checking" }
  /** The user asked, and this version is the newest. */
  | { stage: "latest" }
  | { stage: "available"; update: AppUpdate }
  /** `total` is null while the server has not said the size. */
  | { stage: "downloading"; update: AppUpdate; received: number; total: number | null }
  /** Downloaded and checked: it installs when the app quits, or at once with a restart. */
  | { stage: "ready"; update: AppUpdate }
  | { stage: "restarting"; update: AppUpdate }
  /** `update` is null when the check failed, else the download or the install did. */
  | { stage: "failed"; update: AppUpdate | null; reason: string };

export type SelfUpdate = ReturnType<typeof createSelfUpdate>;

const reason = (error: unknown) => (error instanceof Error ? error.message : String(error));

/** The app's update, for the sidebar and the settings to show: one per app, made as it starts. */
export function createSelfUpdate() {
  const stage = signal<Stage>({ stage: "idle" });
  let download: AbortController | null = null;

  // The actions read the stage without tracking it: one runs as a view starts (the check at start),
  // and a tracked read there would start the view again at each change of the stage.
  const current = () => untracked(stage);
  const busy = () => ["downloading", "ready", "restarting"].includes(current().stage);

  // The views follow these two: they change with the step, not with each byte of the download, so
  // a button stays the same view while the download runs and a click on it lands.
  /** The step the update is at. */
  const kind = computed(() => stage().stage);
  /** The update the steps are about; null before a check finds one. */
  const found = computed(() => {
    const now = stage();
    return "update" in now ? now.update : null;
  });

  /** Asks for a newer version. `asked`: the user pressed the button, and hears every outcome; the
   * checks at start and each day show only an update. A download under way or done stays as it is. */
  async function checkForUpdate(asked = true): Promise<void> {
    if (busy() || current().stage === "checking") return;
    if (asked) stage.set({ stage: "checking" });
    try {
      const update = await check({ locale: locale() });
      if (busy()) return;
      if (update) stage.set({ stage: "available", update });
      else if (asked) stage.set({ stage: "latest" });
    } catch (error) {
      if (asked) stage.set({ stage: "failed", update: null, reason: reason(error) });
    }
  }

  /** At start and once a day, unless Scoop installed the app. */
  async function checkDaily(): Promise<void> {
    if (!updatesItself(await installedBy().catch(() => null))) return;
    void checkForUpdate(false);
    setInterval(() => void checkForUpdate(false), DAY);
  }

  /** Downloads the update the check found, then has it install when the app quits. */
  async function install(): Promise<void> {
    const now = current();
    const update = now.stage === "available" || now.stage === "failed" ? now.update : null;
    if (!update) return;
    // A cancelled download may take a while to end: what it does then is no longer this one's.
    const mine = new AbortController();
    const live = () => download === mine;
    download = mine;
    stage.set({ stage: "downloading", update, received: 0, total: null });
    try {
      await downloadUpdate(
        (progress) => live() && stage.set({ stage: "downloading", update, received: progress.received, total: progress.total ?? null }),
        { signal: mine.signal },
      );
      if (!live()) return;
      await installOnQuit();
      if (live()) stage.set({ stage: "ready", update });
    } catch (error) {
      if (live()) stage.set({ stage: "failed", update, reason: reason(error) });
    } finally {
      if (live()) download = null;
    }
  }

  /** Stops the download: the update is offered again, and the next download starts over. */
  function cancel(): void {
    const now = current();
    if (now.stage !== "downloading") return;
    download?.abort();
    download = null;
    stage.set({ stage: "available", update: now.update });
  }

  /** Installs the downloaded update now: the app quits and the new version starts. */
  async function restart(): Promise<void> {
    const now = current();
    if (now.stage !== "ready") return;
    stage.set({ stage: "restarting", update: now.update });
    try {
      // It settles only when the install fails: the app quits otherwise.
      await installAndRestart();
    } catch (error) {
      stage.set({ stage: "failed", update: now.update, reason: reason(error) });
    }
  }

  return { stage, kind, found, checkForUpdate, checkDaily, install, cancel, restart };
}

/** Bytes in megabytes, as the download shows them. */
export const megabytes = (bytes: number) => `${(bytes / 1_000_000).toFixed(1)} MB`;
