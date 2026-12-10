// The question a first start asks a user whose language is Chinese: install from mirrors in
// China, or from the official registries. Either answer is kept, and the app asks once.
import { platform, signal, Text, View } from "nsh";
import { Button, Dialog } from "nsh/base";
import { t } from "nsh/i18n";
import { configure, preferences } from "./core";
import type { Preferences } from "./core";
import { buttonClass, primaryButtonClass, primaryTextClass } from "./text";

const terminal = platform.idiom === "terminal";

/** `onAnswer`: the user turned the mirrors on. */
export function MirrorQuestion(props: { onAnswer: () => void }) {
  const asking = signal<Preferences | null>(null);
  if (t("lang") === "zh") {
    // Without the settings there is no question: the settings page has the switch.
    void preferences().then(
      (prefs) => {
        if (!prefs.settings.mirrors.asked) asking.set(prefs);
      },
      () => {},
    );
  }
  async function answer(on: boolean) {
    const prefs = asking();
    asking.set(null);
    if (!prefs) return;
    try {
      await configure(prefs.settings.proxy, { ...prefs.settings.mirrors, on, asked: true });
      if (on) props.onAnswer();
    } catch {
      // The answer was not kept: the next start asks again.
    }
  }

  return (
    <Dialog
      open={asking() !== null}
      role="alertdialog"
      animation="fade"
      testID="mirror-question"
      accessibilityLabel={t("mirrors.question")}
      closeOnBackdropPress={false}
      backdropClass="bg-black/50"
      onOpenChange={(event) => {
        // Closing the box without an answer leaves the question for the next start.
        if (!event.open) asking.set(null);
      }}
      class="bg-card border border-border rounded-md"
      style={{ margin: "auto", width: terminal ? "90%" : 600, maxHeight: "80%", padding: terminal ? 16 : 20, gap: terminal ? 0 : 12 }}
    >
      <Text class="text-foreground" style={{ fontSize: 17, fontWeight: "700" }}>{t("mirrors.question")}</Text>
      <Text class="text-muted-foreground">{t("mirrors.why")}</Text>
      <View style={{ gap: 0 }}>
        {(asking()?.mirrors ?? []).map((entry) => (
          <Text class="text-foreground" style={{ userSelect: "text" }}>
            {t("settings.mirror", { source: t(`source.${entry.source}`), url: entry.url, by: entry.by })}
          </Text>
        ))}
      </View>
      <Text class="text-muted-foreground">{t("mirrors.later")}</Text>
      <View style={{ flexDirection: "row", justifyContent: "flex-end", gap: 12 }}>
        <Button onPress={() => void answer(false)} class={buttonClass} testID="mirrors-no">
          <Text class="text-foreground">{t("mirrors.no")}</Text>
        </Button>
        <Button onPress={() => void answer(true)} class={primaryButtonClass} testID="mirrors-yes">
          <Text class={primaryTextClass} style={{ fontWeight: "700" }}>{t("mirrors.yes")}</Text>
        </Button>
      </View>
    </Dialog>
  );
}
