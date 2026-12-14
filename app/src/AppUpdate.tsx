// The app's own update on screen: a card at the foot of the sidebar from the moment a check finds
// a new version until the app restarts into it, and the same steps in the settings, with the notes.
// The card stays in every view, so the download shows whatever the user does meanwhile.
import { Scroll, Text, View } from "nsh";
import { Button, Popover, Progress, TextView } from "nsh/base";
import { t } from "nsh/i18n";
import { megabytes } from "./selfUpdate";
import type { SelfUpdate, Stage } from "./selfUpdate";
import { figures } from "./Version";

type Downloading = Extract<Stage, { stage: "downloading" }>;

const primary = "px-2.5 py-1 rounded-md bg-primary active:bg-primary/90";
const plain = "px-2.5 py-1 rounded-md border border-input active:bg-accent";
const small = { fontSize: 12, fontWeight: "500" as const };

/** The download's bar: the share received, or a pulse until the server says the size. */
function Bar(props: { now: () => Downloading | null }) {
  const share = () => {
    const now = props.now();
    return now?.total ? Math.min(100, (now.received / now.total) * 100) : 0;
  };
  return (
    <Progress
      value={share()}
      indeterminate={!props.now()?.total}
      accessibilityLabel={t("self_update.progress")}
      trackClass="bg-muted rounded-full"
      trackStyle={{ height: 4 }}
      indicatorClass={props.now()?.total ? "bg-primary rounded-full" : "bg-primary rounded-full w-1/3 animate-pulse"}
      indicatorStyle={{ height: 4 }}
      testID="app-update-progress"
    />
  );
}

/** What the server sent so far, and of how much; nothing before the first bytes. */
const received = (now: Downloading) => {
  if (now.total) return t("self_update.bytes", { received: megabytes(now.received), total: megabytes(now.total) });
  return now.received > 0 ? megabytes(now.received) : "";
};

/** The release notes as the manifest has them: Markdown, from the changelog. */
export function Notes(props: { markdown: string; height: number }) {
  return (
    <Scroll style={{ maxHeight: props.height }}>
      <TextView markdown={props.markdown} selectable classes={{ paragraph: "text-foreground text-sm", listItem: "text-foreground text-sm" }} />
    </Scroll>
  );
}

/** The step the update is at, and the buttons that take it to the next one. `notes`: a button that
 * shows the notes beside it, where they do not show already. */
export function UpdateSteps(props: { update: SelfUpdate; notes: boolean }) {
  const { stage, kind, found } = props.update;
  const downloading = () => {
    const now = stage();
    return now.stage === "downloading" ? now : null;
  };
  const failure = () => {
    const now = stage();
    return now.stage === "failed" ? now.reason : null;
  };
  const version = () => found()?.version ?? "";
  const title = () => {
    switch (kind()) {
      case "available":
        return t("self_update.available", { version: version() });
      case "downloading":
        return t("self_update.downloading", { version: version() });
      case "ready":
        return t("self_update.ready", { version: version() });
      case "restarting":
        return t("self_update.restarting");
      default:
        return t("self_update.failed", { version: version() });
    }
  };
  const button = (label: string, onPress: () => void, testID: string, main = false) => (
    <Button onPress={onPress} class={main ? primary : plain} testID={testID}>
      <Text class={main ? "text-primary-foreground" : "text-foreground"} style={small}>{label}</Text>
    </Button>
  );

  return (
    <View style={{ gap: 8 }}>
      <Text class="text-foreground" style={{ fontWeight: "600" }}>{title()}</Text>
      {kind() === "downloading" || kind() === "restarting" ? <Bar now={downloading} /> : null}
      {kind() === "downloading" ? (
        <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
          <Text class="text-muted-foreground" style={{ ...figures, fontSize: 12, flex: 1 }}>{downloading() ? received(downloading()!) : ""}</Text>
          {button(t("self_update.cancel"), props.update.cancel, "app-update-cancel")}
        </View>
      ) : null}
      {kind() === "ready" ? <Text class="text-muted-foreground" style={{ fontSize: 12 }}>{t("self_update.on_quit")}</Text> : null}
      {kind() === "failed" ? <Text class="text-destructive" style={{ fontSize: 12, userSelect: "text" }}>{failure() ?? ""}</Text> : null}
      {kind() === "available" || kind() === "failed" || kind() === "ready" ? (
        <View style={{ flexDirection: "row", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
          {kind() === "ready"
            ? button(t("self_update.restart"), () => void props.update.restart(), "app-update-restart", true)
            : button(t(kind() === "failed" ? "self_update.retry" : "self_update.install"), () => void props.update.install(), "app-update-install", true)}
          {props.notes && found()?.notes ? (
            <Popover
              placement="right"
              align="end"
              offset={12}
              popupClass="bg-popover border border-border rounded-lg"
              popupStyle={{ width: 400, padding: 16, gap: 8 }}
              trigger={
                <View role="button" class={plain} testID="app-update-notes">
                  <Text class="text-foreground" style={small}>{t("self_update.notes")}</Text>
                </View>
              }
            >
              <Text class="text-foreground" style={{ fontWeight: "600" }}>{t("self_update.notes_of", { version: version() })}</Text>
              <Notes markdown={found()!.notes!} height={360} />
            </Popover>
          ) : null}
        </View>
      ) : null}
    </View>
  );
}

/** The card at the foot of the sidebar, while there is an update to show (`found`). */
export function UpdateCard(props: { update: SelfUpdate }) {
  return (
    <View class="bg-background border border-sidebar-border rounded-lg" style={{ padding: 10, marginBottom: 8 }} testID="app-update">
      <UpdateSteps update={props.update} notes />
    </View>
  );
}
