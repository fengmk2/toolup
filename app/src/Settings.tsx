// The Settings view: the language and the appearance, the proxy, the mirrors of the package
// registries, the catalog the app works with, the user's list of tools, and where the bin directory
// of official binaries stands with PATH. A change is kept at once, in the file the view names at its
// end.
import { cleanup, Clipboard, platform, Scroll, signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { configure, display, exportList, lookForCatalog, onLook, preferences, saveList, setPath } from "./core";
import type { Appearance, CatalogStatus, Language, ListStatus, Mirror, Mirrors, Preferences, Report } from "./core";
import { listProblem, refusedText } from "./List";
import type { List } from "./List";
import { appVersion, updateCommand, updatesItself } from "./selfUpdate";
import type { SelfUpdate } from "./selfUpdate";
import { Notes, UpdateSteps } from "./AppUpdate";
import { mono, short, when } from "./text";
import { Button } from "./ui/button";
import { Checkbox } from "./ui/checkbox";
import { Input } from "./ui/input";
import { RadioGroup, RadioGroupItem } from "./ui/radio-group";
import { CARD_INSET, SectionTitle } from "./ui/section-title";
import type { JSX } from "nsh/jsx-runtime";
import { buttonVariants } from "./ui/button";
import { DropdownMenu, DropdownMenuItem } from "./ui/dropdown-menu";
import { Icon } from "./ui/icon";
import { HAIRLINE } from "./ui/separator";
import { Switch } from "./ui/switch";
import chevronDown from "./ui/chevron-down.svg";

// The line under a row's name in a window: small and grey.
const ROW_NOTE = "text-xs leading-[16px] text-muted-foreground";

const terminal = platform.idiom === "terminal";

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
 * `update`: the app's own update. `list`: the user's list of tools. `report`: the last scan, which a new list is made from. */
export function Settings(props: { home: string; update: SelfUpdate; list: List; report: () => Report | undefined; onChanged: () => void }) {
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
  // The address of the user's list as it is typed, and what is wrong with it.
  const listSource = signal("");
  const listFailure = signal<string | null>(null);
  // Where a list made from this machine goes, and what became of the last one.
  const listFile = signal("");
  const exported = signal<{ text: string; failed: boolean } | null>(null);

  const took = (next: Preferences) => {
    prefs.set(next);
    proxy.set(next.settings.proxy);
  };
  void preferences().then(
    (kept) => {
      took(kept);
      listSource.set(kept.settings.list.source);
    },
    (error) => failure.set(reason(error)),
  );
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
  // What the user is still typing into the proxy box stays there.
  async function keepList(source: string, auto: boolean) {
    listFailure.set(null);
    try {
      const kept = await props.list.keep(source, auto);
      if ("refused" in kept) {
        listFailure.set(refusedText(kept.refused));
        return;
      }
      prefs.set(kept.preferences);
      listSource.set(kept.preferences.settings.list.source);
    } catch (error) {
      listFailure.set(reason(error));
    }
  }
  // A list of what is on this machine, to the clipboard or into a new file.
  async function makeList(to: "clipboard" | "file") {
    const report = props.report();
    if (!report) return;
    try {
      const text = await exportList(report);
      if (to === "clipboard") {
        const written = await Clipboard.writeText(text);
        exported.set(written === "written" || written === "requested" ? { text: t("settings.list_copied"), failed: false } : { text: t("settings.list_not_copied"), failed: true });
        return;
      }
      const saved = await saveList(listFile(), text);
      exported.set("file" in saved ? { text: t("settings.list_saved", { file: short(saved.file, props.home) }), failed: false } : { text: refusedText(saved.refused), failed: true });
    } catch (error) {
      exported.set({ text: reason(error), failed: true });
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
    <Text class="text-base text-foreground">{text}</Text>
  );
  // A part of the settings: in a window its title above a card that holds it, as the other pages'
  // cards; in a terminal its heading, a line under the part before it.
  const section = (title: string, content: JSX.Element, testID?: string) =>
    terminal ? (
      <View style={{ gap: 0 }} testID={testID}>
        {heading(title)}
        {content}
      </View>
    ) : (
      <View style={{ gap: 8 }} testID={testID}>
        <SectionTitle>{title}</SectionTitle>
        <View class="bg-card rounded-[14px] border-[0.5px] border-border p-4" style={{ gap: 8 }}>
          {content}
        </View>
      </View>
    );
  const muted = (text: string) => <Text class="text-sm text-muted-foreground">{text}</Text>;
  // A row of radios after its label: `id` names the group, and `id-<value>` each radio.
  const choice = <T extends string>(label: string, id: string, options: Option<T>[], now: T, pick: (value: T) => void) => (
    <View style={{ flexDirection: "row", alignItems: "center", gap: terminal ? 1 : 16 }}>
      <Text class="text-sm text-foreground" style={{ minWidth: 96 }}>{label}</Text>
      <RadioGroup axis="horizontal" accessibilityLabel={label} class={terminal ? "gap-2" : "gap-5"} testID={id}>
        {options.map((option) => (
          <RadioGroupItem checked={now === option.value} onChange={() => pick(option.value)} testID={`${id}-${option.value}`}>
            {option.name()}
          </RadioGroupItem>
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
    >
      {t("settings.mirror", { source: t(`source.${entry.source}`), url: entry.url, by: entry.by })}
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
  // The list in force: its name, or where it is, and how much it names.
  const listName = (status: ListStatus) => {
    const name = status.name ?? short(status.shown, props.home);
    return status.in_force ? t("settings.list_is", { name, count: status.entries }) : name;
  };
  const listLook = (status: ListStatus) => {
    if (props.list.looking()) return t("settings.catalog_checking");
    if (!status.link) return t("settings.list_file");
    return status.checked === null ? t("settings.catalog_never") : t("settings.list_checked", { at: when(status.checked) });
  };
  const listTrouble = (status: ListStatus) => (props.list.looking() ? null : (listProblem(status, props.home) ?? props.list.failure()));
  const pathStatus = (state: Preferences["path"]) => {
    const dir = short(state.dir, props.home);
    if (state.on_path) return t("settings.path_on", { dir });
    if (state.added && state.file) return t("settings.path_added", { dir, file: short(state.file, props.home) });
    if (state.added && state.account) return t("settings.path_added_account", { dir });
    return t("settings.path_off", { dir });
  };


  // ---- In a window: each part is a title above a card of rows. A row has its name, under it one
  // short line of how it stands, and its control at the end; a hairline between rows. The long
  // explanations are a terminal's: a window says what is set and what can be done.
  const row = (title: string, description: JSX.Element | string | null, control: JSX.Element | null, testID?: string) => (
    <View class="flex-row items-center" style={{ gap: 16, paddingVertical: 12 }} testID={testID}>
      <View style={{ flex: 1, gap: 2 }}>
        <Text class="text-[13px] leading-[18px] text-foreground" style={{ userSelect: "text" }}>{title}</Text>
        {typeof description === "string" ? <Text class={ROW_NOTE} style={{ userSelect: "text" }}>{description}</Text> : description}
      </View>
      {control}
    </View>
  );
  const rule = () => <View class="bg-border" style={{ height: HAIRLINE }} />;
  // Rows on one card, a hairline between each two; `null`s left out.
  const card = (rows: (JSX.Element | null | false)[]) => {
    const shown = rows.filter((one): one is JSX.Element => Boolean(one));
    return (
      <View class="bg-card rounded-[14px] border-[0.5px] border-border" style={{ paddingHorizontal: 16, paddingVertical: 4 }}>
        {shown.flatMap((one, index) => (index === 0 ? [one] : [rule(), one]))}
      </View>
    );
  };
  const part = (title: string, cards: JSX.Element[], testID?: string) => (
    <View style={{ gap: 8 }} testID={testID}>
      <SectionTitle>{title}</SectionTitle>
      <View style={{ gap: 12 }}>{cards}</View>
    </View>
  );
  const problem = (text: string | null) => (text ? <Text class={`${ROW_NOTE} text-destructive`} style={{ userSelect: "text" }}>{text}</Text> : null);
  // A choice of a few: a button that names the one now, and a menu of them.
  const select = <T extends string>(label: string, id: string, options: Option<T>[], now: T, pick: (value: T) => void) => (
    <DropdownMenu
      trigger={
        <View
          class={`${buttonVariants({ variant: "outline", size: "sm" }).box} flex-row items-center gap-1.5`}
          accessible
          accessibilityLabel={`${label}: ${options.find((option) => option.value === now)?.name() ?? ""}`}
          testID={id}
        >
          <Text class="text-[13px] text-foreground">{options.find((option) => option.value === now)?.name() ?? ""}</Text>
          <Icon src={chevronDown} size={14} color="muted-foreground" />
        </View>
      }
    >
      {options.map((option) => (
        <DropdownMenuItem checked={now === option.value} onSelect={() => pick(option.value)} testID={`${id}-${option.value}`}>
          {option.name()}
        </DropdownMenuItem>
      ))}
    </DropdownMenu>
  );
  const proxyStatus = (now: Preferences) =>
    now.settings.proxy !== ""
      ? t("settings.proxy_set")
      : now.inherited_proxy
        ? t("settings.proxy_inherited", { proxy: now.inherited_proxy })
        : t("settings.proxy_none");
  // How the last look for a catalog went, and what is wrong with it, under the catalog's row.
  const catalogNotes = (now: Preferences) => (
    <>
      {lastLook(now.catalog.checked) !== null ? <Text class={ROW_NOTE}>{lastLook(now.catalog.checked)!}</Text> : null}
      {lastLook(now.catalog.checked) === null
        ? problem(t("settings.catalog_failed", { at: when(now.catalog.checked.at!), error: now.catalog.checked.error! }))
        : null}
      {!looking() && mirrorWouldHelp(now) ? <Text class={ROW_NOTE}>{t("settings.catalog_mirror_hint")}</Text> : null}
      {now.catalog.info.unread.length > 0 ? <Text class={ROW_NOTE}>{t("settings.catalog_unread", { files: now.catalog.info.unread.join(", ") })}</Text> : null}
      {problem(catalogFailure())}
    </>
  );
  const pathButton = (now: Preferences) =>
    now.path.on_path && !now.path.ours ? null : !now.path.added ? (
      now.path.account || (now.path.file && now.path.line) ? (
        <Button variant="outline" size="sm" onPress={() => void path(true)} testID="path-add">
          {t(now.path.account ? "settings.path_add_account" : "settings.path_add")}
        </Button>
      ) : null
    ) : now.path.ours ? (
      <Button variant="outline" size="sm" onPress={() => void path(false)} testID="path-remove">
        {t(now.path.account ? "settings.path_remove_account" : "settings.path_remove")}
      </Button>
    ) : null;
  // What else PATH's row says: where the line goes, or why there is no button.
  const pathNotes = (now: Preferences) => {
    if (now.path.on_path && !now.path.ours) return null;
    if (now.path.account) return <Text class={ROW_NOTE}>{t(now.path.added && !now.path.ours ? "settings.path_yours_account" : "settings.path_account")}</Text>;
    if (!now.path.file || !now.path.line) return <Text class={ROW_NOTE}>{t("settings.path_unknown")}</Text>;
    return (
      <>
        <Text class={ROW_NOTE}>{t("settings.path_line", { file: short(now.path.file, props.home) })}</Text>
        <Text class="text-xs text-muted-foreground" style={{ ...mono, userSelect: "text" }}>{now.path.line}</Text>
        {now.path.added && !now.path.ours ? <Text class={ROW_NOTE}>{t("settings.path_yours")}</Text> : null}
      </>
    );
  };

  const windowPage = (now: Preferences) => (
    // A column in the middle of the page, as wide as the page up to 720 points.
    <View style={{ gap: 20, width: "100%", maxWidth: 720, alignSelf: "center" }}>
      {part(
        t("settings.display"),
        [
          card([
            row(t("settings.language"), null, select(t("settings.language"), "language", LANGUAGES, now.settings.language, (language) => void setDisplay({ language }))),
            row(t("settings.appearance"), problem(displayFailure()), select(t("settings.appearance"), "appearance", APPEARANCES, now.settings.appearance, (appearance) => void setDisplay({ appearance }))),
          ]),
        ],
        "display",
      )}
      {part(t("settings.proxy"), [
        card([
          row(
            t("settings.proxy_address"),
            <>
              <Text class={ROW_NOTE} style={{ userSelect: "text" }}>{proxyStatus(now)}</Text>
              {problem(failure())}
            </>,
            <View class="flex-row items-center gap-2">
              <Input
                value={proxy()}
                onChange={(event) => proxy.set(event.value)}
                placeholder={t("settings.proxy_placeholder")}
                class="h-8 rounded-full bg-card dark:bg-card border-[0.5px] border-border shadow-none text-[13px]"
                style={{ ...mono, width: 220 }}
                testID="proxy"
              />
              <Button variant="outline" size="sm" onPress={() => void keep(proxy(), now.settings.mirrors)} disabled={proxy().trim() === now.settings.proxy} testID="proxy-save">
                {t("settings.save")}
              </Button>
            </View>,
          ),
        ]),
      ])}
      {part(t("settings.mirrors"), [
        card([
          row(t("settings.mirrors_on"), null, <Switch checked={now.settings.mirrors.on} onChange={(event) => setMirrors({ on: event.checked })} accessibilityLabel={t("settings.mirrors_on")} testID="mirrors-on" />),
          ...now.mirrors.map((entry) =>
            row(
              t(`source.${entry.source}`),
              `${entry.url} (${entry.by})`,
              <Switch
                checked={now.settings.mirrors[entry.source]}
                disabled={!now.settings.mirrors.on}
                onChange={(event) => setMirrors({ [entry.source]: event.checked })}
                accessibilityLabel={t(`source.${entry.source}`)}
                testID={`mirror-${entry.source}`}
              />,
            ),
          ),
        ]),
      ])}
      {part(
        t("settings.catalog"),
        [
          card(
            now.catalog.address === null
              ? [row(catalogVersion(now.catalog.info), t("settings.catalog_none"), null)]
              : [
                  row(
                    catalogVersion(now.catalog.info),
                    catalogNotes(now),
                    <Button variant="outline" size="sm" onPress={() => void look()} disabled={looking()} testID="catalog-check">
                      {t("settings.catalog_check")}
                    </Button>,
                  ),
                  row(t("settings.catalog_auto"), null, <Switch checked={now.settings.catalog.auto} onChange={(event) => void setAuto(event.checked)} accessibilityLabel={t("settings.catalog_auto")} testID="catalog-auto" />),
                ],
          ),
        ],
        "catalog",
      )}
      {part(
        t("settings.list"),
        [
          card([
            row(
              t("settings.list_address"),
              <>
                <Text class={ROW_NOTE}>{t("settings.list_why")}</Text>
                {problem(listFailure())}
              </>,
              <View class="flex-row items-center gap-2">
                <Input
                  value={listSource()}
                  onChange={(event) => listSource.set(event.value)}
                  placeholder={t("settings.list_placeholder")}
                  class="h-8 rounded-full bg-card dark:bg-card border-[0.5px] border-border shadow-none text-[13px]"
                  style={{ ...mono, width: 220 }}
                  testID="list-source"
                />
                <Button variant="outline" size="sm" onPress={() => void keepList(listSource(), now.settings.list.auto)} disabled={listSource().trim() === now.settings.list.source} testID="list-save">
                  {t("settings.save")}
                </Button>
              </View>,
            ),
            now.settings.list.source !== "" && props.list.status() ? (
              row(
                listName(props.list.status()!),
                <>
                  <Text class={ROW_NOTE}>{listLook(props.list.status()!)}</Text>
                  {problem(listTrouble(props.list.status()!))}
                </>,
                <Button variant="outline" size="sm" onPress={() => void props.list.look("manual")} disabled={props.list.looking()} testID="list-check">
                  {t("settings.catalog_check")}
                </Button>,
                "list-status",
              )
            ) : null,
            now.settings.list.source !== "" && props.list.status()?.link ? (
              row(t("settings.list_auto"), null, <Switch checked={now.settings.list.auto} onChange={(event) => void keepList(now.settings.list.source, event.checked)} accessibilityLabel={t("settings.list_auto")} testID="list-auto" />)
            ) : null,
          ]),
          card([
            row(
              t("settings.list_make"),
              <>
                <Text class={ROW_NOTE}>{t("settings.list_make_why")}</Text>
                {exported() ? <Text class={exported()!.failed ? `${ROW_NOTE} text-destructive` : `${ROW_NOTE} text-foreground`} style={{ userSelect: "text" }} testID="list-made">{exported()!.text}</Text> : null}
              </>,
              <Button variant="outline" size="sm" onPress={() => void makeList("clipboard")} disabled={!props.report()} testID="list-copy">
                {t("settings.list_copy")}
              </Button>,
            ),
            row(
              t("settings.list_to_file"),
              null,
              <View class="flex-row items-center gap-2">
                <Input
                  value={listFile()}
                  onChange={(event) => listFile.set(event.value)}
                  placeholder="~/tools.toml"
                  class="h-8 rounded-full bg-card dark:bg-card border-[0.5px] border-border shadow-none text-[13px]"
                  style={{ ...mono, width: 220 }}
                  testID="list-file"
                />
                <Button variant="outline" size="sm" onPress={() => void makeList("file")} disabled={!props.report() || listFile().trim() === ""} testID="list-write">
                  {t("settings.save")}
                </Button>
              </View>,
            ),
          ]),
        ],
        "list-settings",
      )}
      {part(t("settings.path"), [
        card([
          row(
            pathStatus(now.path),
            <>
              {pathNotes(now)}
              {problem(pathFailure())}
            </>,
            pathButton(now),
          ),
        ]),
      ])}
      {part(
        t("settings.app"),
        [
          card([
            appVersion()
              ? row(
                  t("settings.app_version", { version: appVersion()!.version, build: String(appVersion()!.build ?? "") }),
                  updatesItself(now.installed_by) ? (
                    !found() && checked() ? <Text class={checkFailure() ? `${ROW_NOTE} text-destructive` : ROW_NOTE} style={{ userSelect: "text" }}>{checked()!}</Text> : null
                  ) : command() ? (
                    <>
                      <Text class={ROW_NOTE}>{t("settings.app_update_scoop")}</Text>
                      <Text class="text-xs text-muted-foreground" style={{ ...mono, userSelect: "text" }} testID="app-update-command">{command()!}</Text>
                    </>
                  ) : null,
                  updatesItself(now.installed_by) && !found() ? (
                    <Button variant="outline" size="sm" onPress={() => void props.update.checkForUpdate()} testID="app-update-check">
                      {t("settings.app_update_check")}
                    </Button>
                  ) : null,
                )
              : row(t("settings.app"), t("settings.app_development"), null),
            appVersion() && updatesItself(now.installed_by) && found() ? (
              // The steps of the update a check found, and its notes.
              <View style={{ gap: 10, paddingVertical: 12 }}>
                <UpdateSteps update={props.update} notes={false} />
                {found()!.notes ? (
                  <View class="border-[0.5px] border-border rounded-[10px]" style={{ padding: 12 }}>
                    <Notes markdown={found()!.notes!} height={280} />
                  </View>
                ) : null}
              </View>
            ) : null,
          ]),
        ],
        "app-version",
      )}
      <Text class="text-xs text-muted-foreground" style={{ userSelect: "text", paddingLeft: CARD_INSET }}>
        {t("settings.file", { file: short(now.file, props.home) })}
      </Text>
    </View>
  );

  return (
    <Scroll style={{ flex: 1 }} testID="settings">
      {prefs() && !terminal ? (
        windowPage(prefs()!)
      ) : prefs() ? (
        // A column a line of the explanations fits in.
        <View style={{ gap: terminal ? 16 : 20, maxWidth: terminal ? undefined : 720 }}>
          {section(
            t("settings.display"),
            <>
            {choice(t("settings.language"), "language", LANGUAGES, prefs()!.settings.language, (language) => void setDisplay({ language }))}
            {choice(t("settings.appearance"), "appearance", APPEARANCES, prefs()!.settings.appearance, (appearance) => void setDisplay({ appearance }))}
            {displayFailure() ? <Text class="text-destructive" style={{ userSelect: "text" }}>{displayFailure()!}</Text> : null}
            {muted(t("settings.display_why"))}
          </>, "display")}

          {section(
            t("settings.proxy"),
            <>
            <View style={{ flexDirection: "row", alignItems: "center", gap: 16 }}>
              <Input
                value={proxy()}
                onChange={(event) => proxy.set(event.value)}
                placeholder={t("settings.proxy_placeholder")}
                style={{ ...mono, flex: 1, maxWidth: 480 }}
                testID="proxy"
              />
              <Button
                variant="outline"
                onPress={() => void keep(proxy(), prefs()!.settings.mirrors)}
                disabled={proxy().trim() === prefs()!.settings.proxy}
                testID="proxy-save"
              >
                {t("settings.save")}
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
          </>)}

          {section(
            t("settings.mirrors"),
            <>
            <Checkbox checked={prefs()!.settings.mirrors.on} onChange={(event) => setMirrors({ on: event.checked })} testID="mirrors-on">
              {t("settings.mirrors_on")}
            </Checkbox>
            <View style={{ gap: terminal ? 0 : 6, paddingLeft: terminal ? 16 : 24 }}>{prefs()!.mirrors.map((entry) => mirror(entry, prefs()!.settings.mirrors))}</View>
            {muted(t("settings.mirrors_why"))}
            {muted(t("settings.mirrors_uv"))}
          </>)}

          {section(
            t("settings.catalog"),
            <>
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
                <Checkbox checked={prefs()!.settings.catalog.auto} onChange={(event) => void setAuto(event.checked)} testID="catalog-auto">
                  {t("settings.catalog_auto")}
                </Checkbox>
                <View style={{ flexDirection: "row", alignItems: "center", gap: 16 }}>
                  <Button variant="outline" onPress={() => void look()} disabled={looking()} testID="catalog-check">
                    {t("settings.catalog_check")}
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
          </>, "catalog")}

          {section(
            t("settings.list"),
            <>
            <View style={{ flexDirection: "row", alignItems: "center", gap: 16 }}>
              <Input
                value={listSource()}
                onChange={(event) => listSource.set(event.value)}
                placeholder={t("settings.list_placeholder")}
                style={{ ...mono, flex: 1, maxWidth: 480 }}
                testID="list-source"
              />
              <Button
                variant="outline"
                onPress={() => void keepList(listSource(), prefs()!.settings.list.auto)}
                disabled={listSource().trim() === prefs()!.settings.list.source}
                testID="list-save"
              >
                {t("settings.save")}
              </Button>
            </View>
            {listFailure() ? <Text class="text-destructive" style={{ userSelect: "text" }}>{listFailure()!}</Text> : null}
            {muted(t("settings.list_why"))}
            {prefs()!.settings.list.source !== "" && props.list.status() ? (
              <View style={{ gap: 0 }} testID="list-status">
                <Text class="text-foreground">{listName(props.list.status()!)}</Text>
                {props.list.status()!.link ? (
                  <Checkbox checked={prefs()!.settings.list.auto} onChange={(event) => void keepList(prefs()!.settings.list.source, event.checked)} testID="list-auto">
                    {t("settings.list_auto")}
                  </Checkbox>
                ) : null}
                <View style={{ flexDirection: "row", alignItems: "center", gap: 16 }}>
                  <Button variant="outline" onPress={() => void props.list.look("manual")} disabled={props.list.looking()} testID="list-check">
                    {t("settings.catalog_check")}
                  </Button>
                  {muted(listLook(props.list.status()!))}
                </View>
                {listTrouble(props.list.status()!) ? (
                  <Text class="text-destructive" style={{ userSelect: "text" }}>{listTrouble(props.list.status()!)!}</Text>
                ) : null}
              </View>
            ) : null}
            <Text class="text-foreground">{t("settings.list_make")}</Text>
            <View style={{ flexDirection: "row", alignItems: "center", gap: 16 }}>
              <Button variant="outline" onPress={() => void makeList("clipboard")} disabled={!props.report()} testID="list-copy">
                {t("settings.list_copy")}
              </Button>
              <Input
                value={listFile()}
                onChange={(event) => listFile.set(event.value)}
                placeholder="~/tools.toml"
                style={{ ...mono, flex: 1, maxWidth: 320 }}
                testID="list-file"
              />
              <Button variant="outline" onPress={() => void makeList("file")} disabled={!props.report() || listFile().trim() === ""} testID="list-write">
                {t("settings.save")}
              </Button>
            </View>
            {exported() ? <Text class={exported()!.failed ? "text-destructive" : "text-foreground"} style={{ userSelect: "text" }} testID="list-made">{exported()!.text}</Text> : null}
            {muted(t("settings.list_make_why"))}
          </>, "list-settings")}

          {section(
            t("settings.path"),
            <>
            <Text class="text-foreground">{pathStatus(prefs()!.path)}</Text>
            {prefs()!.path.on_path && !prefs()!.path.ours ? null : prefs()!.path.account ? (
              <View style={{ gap: terminal ? 0 : 6 }}>
                {muted(t("settings.path_account"))}
                <View style={{ flexDirection: "row", gap: 12 }}>
                  {!prefs()!.path.added ? (
                    <Button variant="outline" onPress={() => void path(true)} testID="path-add">
                      {t("settings.path_add_account")}
                    </Button>
                  ) : prefs()!.path.ours ? (
                    <Button variant="outline" onPress={() => void path(false)} testID="path-remove">
                      {t("settings.path_remove_account")}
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
                    <Button variant="outline" onPress={() => void path(true)} testID="path-add">
                      {t("settings.path_add")}
                    </Button>
                  ) : prefs()!.path.ours ? (
                    <Button variant="outline" onPress={() => void path(false)} testID="path-remove">
                      {t("settings.path_remove")}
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
          </>)}

          {section(
            t("settings.app"),
            <>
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
                        <Button variant="outline" onPress={() => void props.update.checkForUpdate()} testID="app-update-check">
                          {t("settings.app_update_check")}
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
          </>, "app-version")}

          <Text class={terminal ? "text-muted-foreground" : "text-xs text-muted-foreground"} style={{ userSelect: "text", paddingLeft: terminal ? 0 : CARD_INSET }}>
            {t("settings.file", { file: short(prefs()!.file, props.home) })}
          </Text>
        </View>
      ) : (
        <Text class={failure() ? "text-destructive" : "text-muted-foreground"}>{failure() ?? ""}</Text>
      )}
    </Scroll>
  );
}
