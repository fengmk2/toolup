// Toolup's own updates, through NSH's updater. `updater` in nsh.json names the GitHub repository
// and the public key: the app reads `latest.json` of the latest release, checks its signature,
// and NSH's prompt shows the new version and its notes and installs it.
import { locale, platform } from "nsh";
import { promptForUpdate, shellInfo } from "nsh/updater";

const DAY = 24 * 60 * 60 * 1000;

/** The installed app's version and build. `null` in a development run, which never updates itself. */
export function appVersion(): { version: string; build: number | null } | null {
  const shell = shellInfo();
  return shell.version ? { version: shell.version, build: shell.build ?? null } : null;
}

/** Whether this app updates itself: a packaged windowed app. Homebrew installs and updates the terminal app. */
export const updatesItself = () => platform.idiom !== "terminal" && appVersion() !== null;

/** The user asked: the prompt says what it found, an update, none or a failure. */
export function checkForUpdate(): void {
  void promptForUpdate({ locale: locale() });
}

/** At start and once a day, the prompt shows only when there is a version the user did not skip. */
export function checkForUpdatesDaily(): void {
  if (!updatesItself()) return;
  const quietly = () => void promptForUpdate({ quiet: true, locale: locale() });
  quietly();
  setInterval(quietly, DAY);
}
