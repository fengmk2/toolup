// The Settings view: the language and the appearance, the proxy, the mirrors of the package
// registries, the catalog the app works with, and where the bin directory of official binaries
// stands with PATH. A change is kept at once, in the file the view names at its end.
import { cleanup, platform, Scroll, signal, Text, View } from "nsh";
import { Button, Checkbox, Input, Radio, RadioGroup } from "nsh/base";
import { t } from "nsh/i18n";
import { configure, display, lookForCatalog, onLook, preferences, setPath } from "./core";
import type { Appearance, CatalogStatus, Language, Mirror, Mirrors, Preferences } from "./core";
import { dot, mark } from "./Check";
import { appVersion, updateCommand, updatesItself } from "./selfUpdate";
import type { SelfUpdate } from "./selfUpdate";
import { Notes, UpdateSteps } from "./AppUpdate";
import { buttonClass, inputClass, mono, short, when } from "./text";

const terminal = platform.idiom === "terminal";
// A part of the settings under the one before it: a hairline apart in a window.
const part = terminal ? {} : { borderTopWidth: 1, paddingTop: 16 };

/** One option of a choice, and its name as the app shows it now. */
type Option<T extends string> = { value: T; name: () => string };

// Each language by its own name, so a user who cannot read the language shown still finds theirs.
const LANGUAGES: Option<Language>[] = [
  { value: "system", name: () => t("settings.system") },
  { value: "en", name: () => "English" },
  { value: "zh", name: () => "中文" },
];
const APPEARANCES: Option<Appearance>[] = [
  { value: "system", name: () => t("settings.system") },
  { value: "light", name: () => t("settings.light") },
  { value: "dark", name: () => t("settings.dark") },
];

/** What went wrong, without the name of the error's kind. */
export const reason = (error: unknown) => (error instanceof Error ? error.message : String(error));

/** `onChanged`: the update check asks other registries or goes another way from now on, or the app works with another catalog.
 * `update`: the app's own update. */
export function Settings(props: { home: string; update: SelfUpdate; onChanged: () => void }) {
  const { stage, found } = props.update;
  const prefs = signal<Preferences | null>(null);
  /** The command that updates an app that does not update itself; null for a copy from a release. */
  const command = () => updateCommand(prefs()?.installed_by ?? null, terminal, platform.os === "windows");
  const proxy = signal("");
  const failure = signal<string | null>(null);
  const pathFailure = signal<string | null>(null);
  const looking = signal(false);
  const catalogFailure = signal<string | null>(null);
  const displayFailure = signal<string | null>(null);

  const took = (next: Preferences) => {
    prefs.set(next);
    proxy.set(next.settings.proxy);
  };
  void preferences().then(took, (error) => failure.set(reason(error)));
  // Every look for a newer catalog ends with the preferences: the button's, and the app's own at
  // start and each day, which can end while the page is open. What the user is still typing into
  // the proxy box stays there.
  cleanup(onLook((next) => prefs.set(next)));

  async function keep(typed: string, mirrors: Mirrors) {
    failure.set(null);
    try {
      took(await configure(typed, mirrors));
      props.onChanged();
    } catch (error) {
      failure.set(reason(error));
    }
  }
  // The proxy as it is kept goes with a change of the mirrors: what the user is still typing is not kept yet.
  const setMirrors = (change: Partial<Mirrors>) => {
    const now = prefs()?.settings;
    if (now) void keep(now.proxy, { ...now.mirrors, ...change, asked: true });
  };
  // What the user is still typing into the proxy box stays there.
  async function setAuto(auto: boolean) {
    const now = prefs()?.settings;
    if (!now) return;
    catalogFailure.set(null);
    try {
      prefs.set(await configure(now.proxy, now.mirrors, { auto }));
    } catch (error) {
      catalogFailure.set(reason(error));
    }
  }
  async function look() {
    looking.set(true);
    catalogFailure.set(null);
    try {
      const looked = await lookForCatalog("manual");
      if (looked.updated) props.onChanged();
    } catch (error) {
      catalogFailure.set(reason(error));
    } finally {
      looking.set(false);
    }
  }
  // What the user is still typing into the proxy box stays there.
  async function setDisplay(change: { language?: Language; appearance?: Appearance }) {
    const now = prefs()?.settings;
    if (!now) return;
    displayFailure.set(null);
    try {
      prefs.set(await display(change.language ?? now.language, change.appearance ?? now.appearance));
    } catch (error) {
      displayFailure.set(reason(error));
    }
  }
  async function path(add: boolean) {
    pathFailure.set(null);
    try {
      prefs.set(await setPath(add));
    } catch (error) {
      pathFailure.set(reason(error));
    }
  }

  // What the user's own check found, when it found no update.
  const checkFailure = () => {
    const now = stage();
    return now.stage === "failed" && !now.update ? t("self_update.check_failed", { reason: now.reason }) : null;
  };
  const checked = () => {
    const now = stage();
    if (now.stage === "checking") return t("self_update.checking");
    if (now.stage === "latest") return t("self_update.latest", { version: appVersion()?.version ?? "" });
    return checkFailure();
  };

  const heading = (text: string) => (
    <Text class="text-foreground" style={{ fontSize: 15, fontWeight: "600" }}>{text}</Text>
  );
  const muted = (text: string) => <Text class="text-muted-foreground">{text}</Text>;
  // A row of radios after its label: `id` names the group, and `id-<value>` each radio.
  const choice = <T extends string>(label: string, id: string, options: Option<T>[], now: T, pick: (value: T) => void) => (
    <View style={{ flexDirection: "row", alignItems: "center", gap: terminal ? 1 : 16 }}>
      <Text class="text-foreground" style={{ minWidth: 96 }}>{label}</Text>
      <RadioGroup axis="horizontal" accessibilityLabel={label} class="flex-row" style={{ gap: terminal ? 2 : 20 }} testID={id}>
        {options.map((option) => (
          <Radio
            checked={now === option.value}
            onChange={() => pick(option.value)}
            class="flex-row items-center"
            style={{ gap: terminal ? 0 : 8 }}
            testID={`${id}-${option.value}`}
          >
            {/* A terminal draws its own mark. */}
            {terminal ? null : dot(now === option.value)}
            <Text class="text-foreground">{option.name()}</Text>
          </Radio>
        ))}
      </RadioGroup>
    </View>
  );
  const mirror = (entry: Mirror, mirrors: Mirrors) => (
    <Checkbox
      checked={mirrors[entry.source]}
      disabled={!mirrors.on}
      onChange={(event) => setMirrors({ [entry.source]: event.checked })}
      testID={`mirror-${entry.source}`}
      style={{ flexDirection: "row", gap: 8 }}
      indicator={mark(mirrors[entry.source], mirrors.on)}
    >
      <Text class={mirrors.on ? "text-foreground" : "text-muted-foreground"}>
        {t("settings.mirror", { source: t(`source.${entry.source}`), url: entry.url, by: entry.by })}
      </Text>
    </Checkbox>
  );
  // A catalog is known by the minute it was published. A build from a source without its history knows none.
  const catalogVersion = (info: CatalogStatus["info"]) => {
    const at = info.at === null ? String(info.version) : when(info.at);
    if (info.source !== null) return t("settings.catalog_fetched", { at, source: info.source });
    return info.at === null ? t("settings.catalog_builtin_undated") : t("settings.catalog_builtin", { at });
  };
  const catalogWhy = (catalog: CatalogStatus) =>
    catalog.mirror === null
      ? t("settings.catalog_why", { address: catalog.address! })
      : t("settings.catalog_why_mirror", { address: catalog.address!, mirror: catalog.mirror });
  // npm's own registry gave no catalog, and the app asks no other: the mirror is one switch away.
  const mirrorWouldHelp = (now: Preferences) =>
    now.catalog.checked.error !== null && now.catalog.mirror === null && now.settings.catalog.url === "";
  // The last look for a newer catalog. `null`: it failed, and `checked.error` says why.
  const lastLook = (checked: CatalogStatus["checked"]) => {
    if (looking()) return t("settings.catalog_checking");
    if (checked.at === null) return t("settings.catalog_never");
    return checked.error === null ? t("settings.catalog_checked", { at: when(checked.at) }) : null;
  };
  const pathStatus = (state: Preferences["path"]) => {
    const dir = short(state.dir, props.home);
    if (state.on_path) return t("settings.path_on", { dir });
    if (state.added && state.file) return t("settings.path_added", { dir, file: short(state.file, props.home) });
    if (state.added && state.account) return t("settings.path_added_account", { dir });
    return t("settings.path_off", { dir });
  };

  return (
    <Scroll style={{ flex: 1 }} testID="settings">
      {prefs() ? (
        // A column a line of the explanations fits in.
        <View style={{ gap: 16, maxWidth: terminal ? undefined : 720 }}>
          <View style={{ gap: terminal ? 0 : 8 }} testID="display">
            {heading(t("settings.display"))}
            {choice(t("settings.language"), "language", LANGUAGES, prefs()!.settings.language, (language) => void setDisplay({ language }))}
            {choice(t("settings.appearance"), "appearance", APPEARANCES, prefs()!.settings.appearance, (appearance) => void setDisplay({ appearance }))}
            {displayFailure() ? <Text class="text-destructive" style={{ userSelect: "text" }}>{displayFailure()!}</Text> : null}
            {muted(t("settings.display_why"))}
          </View>

          <View class="border-border" style={{ ...part, gap: terminal ? 0 : 6 }}>
            {heading(t("settings.proxy"))}
            <View style={{ flexDirection: "row", alignItems: "center", gap: 16 }}>
              <Input
                value={proxy()}
                onChange={(event) => proxy.set(event.value)}
                placeholder={t("settings.proxy_placeholder")}
                class={inputClass}
                style={{ ...mono, flex: 1, maxWidth: 480 }}
                testID="proxy"
              />
              <Button
                onPress={() => void keep(proxy(), prefs()!.settings.mirrors)}
                disabled={proxy().trim() === prefs()!.settings.proxy}
                class={buttonClass}
                testID="proxy-save"
              >
                <Text class="text-foreground">{t("settings.save")}</Text>
              </Button>
            </View>
            {failure() ? <Text class="text-destructive" style={{ userSelect: "text" }}>{failure()!}</Text> : null}
            {muted(t("settings.proxy_why"))}
            {muted(
              prefs()!.settings.proxy !== ""
                ? t("settings.proxy_set")
                : prefs()!.inherited_proxy
                  ? t("settings.proxy_inherited", { proxy: prefs()!.inherited_proxy! })
                  : t("settings.proxy_none"),
            )}
          </View>

          <View class="border-border" style={{ ...part, gap: terminal ? 0 : 6 }}>
            {heading(t("settings.mirrors"))}
            <Checkbox
              checked={prefs()!.settings.mirrors.on}
              onChange={(event) => setMirrors({ on: event.checked })}
              testID="mirrors-on"
              style={{ flexDirection: "row", gap: 8 }}
              indicator={mark(prefs()!.settings.mirrors.on)}
            >
              <Text class="text-foreground">{t("settings.mirrors_on")}</Text>
            </Checkbox>
            <View style={{ gap: 0, paddingLeft: 16 }}>{prefs()!.mirrors.map((entry) => mirror(entry, prefs()!.settings.mirrors))}</View>
            {muted(t("settings.mirrors_why"))}
            {muted(t("settings.mirrors_uv"))}
          </View>

          <View class="border-border" style={{ ...part, gap: terminal ? 0 : 6 }} testID="catalog">
            {heading(t("settings.catalog"))}
            <Text class="text-foreground">{catalogVersion(prefs()!.catalog.info)}</Text>
            {prefs()!.catalog.info.unread.length > 0 ? (
              <Text class="text-foreground">
                {t("settings.catalog_unread", { files: prefs()!.catalog.info.unread.join(", ") })}
              </Text>
            ) : null}
            {prefs()!.catalog.address === null ? (
              muted(t("settings.catalog_none"))
            ) : (
              <View style={{ gap: terminal ? 0 : 6 }}>
                <Checkbox
                  checked={prefs()!.settings.catalog.auto}
                  onChange={(event) => void setAuto(event.checked)}
                  testID="catalog-auto"
                  style={{ flexDirection: "row", gap: 8 }}
                  indicator={mark(prefs()!.settings.catalog.auto)}
                >
                  <Text class="text-foreground">{t("settings.catalog_auto")}</Text>
                </Checkbox>
                <View style={{ flexDirection: "row", alignItems: "center", gap: 16 }}>
                  <Button onPress={() => void look()} disabled={looking()} class={buttonClass} testID="catalog-check">
                    <Text class={looking() ? "text-muted-foreground" : "text-foreground"}>{t("settings.catalog_check")}</Text>
                  </Button>
                  {lastLook(prefs()!.catalog.checked) === null ? null : muted(lastLook(prefs()!.catalog.checked)!)}
                </View>
                {lastLook(prefs()!.catalog.checked) === null ? (
                  <Text class="text-destructive" style={{ userSelect: "text" }}>
                    {t("settings.catalog_failed", { at: when(prefs()!.catalog.checked.at!), error: prefs()!.catalog.checked.error! })}
                  </Text>
                ) : null}
                {!looking() && mirrorWouldHelp(prefs()!) ? muted(t("settings.catalog_mirror_hint")) : null}
                {muted(catalogWhy(prefs()!.catalog))}
              </View>
            )}
            {catalogFailure() ? <Text class="text-destructive" style={{ userSelect: "text" }}>{catalogFailure()!}</Text> : null}
          </View>

          <View class="border-border" style={{ ...part, gap: terminal ? 0 : 6 }}>
            {heading(t("settings.path"))}
            <Text class="text-foreground">{pathStatus(prefs()!.path)}</Text>
            {prefs()!.path.on_path && !prefs()!.path.ours ? null : prefs()!.path.account ? (
              <View style={{ gap: terminal ? 0 : 6 }}>
                {muted(t("settings.path_account"))}
                <View style={{ flexDirection: "row", gap: 12 }}>
                  {!prefs()!.path.added ? (
                    <Button onPress={() => void path(true)} class={buttonClass} testID="path-add">
                      <Text class="text-foreground">{t("settings.path_add_account")}</Text>
                    </Button>
                  ) : prefs()!.path.ours ? (
                    <Button onPress={() => void path(false)} class={buttonClass} testID="path-remove">
                      <Text class="text-foreground">{t("settings.path_remove_account")}</Text>
                    </Button>
                  ) : (
                    muted(t("settings.path_yours_account"))
                  )}
                </View>
              </View>
            ) : prefs()!.path.file && prefs()!.path.line ? (
              <View style={{ gap: terminal ? 0 : 6 }}>
                {muted(t("settings.path_line", { file: short(prefs()!.path.file!, props.home) }))}
                <Text class="text-foreground" style={{ ...mono, fontSize: 12, userSelect: "text" }}>{prefs()!.path.line!}</Text>
                <View style={{ flexDirection: "row", gap: 12 }}>
                  {!prefs()!.path.added ? (
                    <Button onPress={() => void path(true)} class={buttonClass} testID="path-add">
                      <Text class="text-foreground">{t("settings.path_add")}</Text>
                    </Button>
                  ) : prefs()!.path.ours ? (
                    <Button onPress={() => void path(false)} class={buttonClass} testID="path-remove">
                      <Text class="text-foreground">{t("settings.path_remove")}</Text>
                    </Button>
                  ) : (
                    muted(t("settings.path_yours"))
                  )}
                </View>
              </View>
            ) : (
              muted(t("settings.path_unknown"))
            )}
            {pathFailure() ? <Text class="text-destructive" style={{ userSelect: "text" }}>{pathFailure()!}</Text> : null}
          </View>

          <View class="border-border" style={{ ...part, gap: terminal ? 0 : 6 }} testID="app-version">
            {heading(t("settings.app"))}
            {appVersion() ? (
              <View style={{ gap: terminal ? 0 : 6 }}>
                <Text class="text-foreground" style={{ userSelect: "text" }}>
                  {t("settings.app_version", { version: appVersion()!.version, build: String(appVersion()!.build ?? "") })}
                </Text>
                {updatesItself(prefs()!.installed_by) ? (
                  <View style={{ gap: terminal ? 0 : 10 }}>
                    {found() ? (
                      // The steps of the update a check found, and its notes.
                      <View style={{ gap: 10, maxWidth: 560 }}>
                        <UpdateSteps update={props.update} notes={false} />
                        {found()!.notes ? (
                          <View class="border border-border rounded-md" style={{ padding: 12 }}>
                            <Notes markdown={found()!.notes!} height={280} />
                          </View>
                        ) : null}
                      </View>
                    ) : (
                      <View style={{ flexDirection: "row", alignItems: "center", gap: 12 }}>
                        <Button onPress={() => void props.update.checkForUpdate()} class={buttonClass} testID="app-update-check">
                          <Text class="text-foreground">{t("settings.app_update_check")}</Text>
                        </Button>
                        {checked() ? <Text class={checkFailure() ? "text-destructive" : "text-muted-foreground"} style={{ flex: 1, userSelect: "text" }}>{checked()!}</Text> : null}
                      </View>
                    )}
                    {muted(t("settings.app_update_why"))}
                  </View>
                ) : command() ? (
                  // The terminal app, and the desktop app from Scoop, update the way they were installed.
                  <View style={{ gap: terminal ? 0 : 6 }}>
                    {muted(t(terminal ? "settings.app_update_terminal" : "settings.app_update_scoop"))}
                    <Text class="text-foreground" style={{ ...mono, userSelect: "text" }} testID="app-update-command">
                      {command()!}
                    </Text>
                  </View>
                ) : terminal ? (
                  muted(t("settings.app_update_release"))
                ) : null}
              </View>
            ) : (
              muted(t("settings.app_development"))
            )}
          </View>

          <Text class="text-muted-foreground border-border" style={{ ...part, userSelect: "text" }}>
            {t("settings.file", { file: short(prefs()!.file, props.home) })}
          </Text>
        </View>
      ) : (
        <Text class={failure() ? "text-destructive" : "text-muted-foreground"}>{failure() ?? ""}</Text>
      )}
    </Scroll>
  );
}
