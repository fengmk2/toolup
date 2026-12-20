// The question a first start asks a user whose language is Chinese: install from mirrors in
// China, or from the official registries. Either answer is kept, and the app asks once.
import { signal, Text, View } from "nsh";
import { t } from "nsh/i18n";
import { configure, preferences } from "./core";
import type { Preferences } from "./core";
import { Button } from "./ui/button";
import { terminal } from "./ui/utils";
import { Dialog, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "./ui/dialog";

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
      testID="mirror-question"
      accessibilityLabel={t("mirrors.question")}
      closeOnBackdropPress={false}
      onOpenChange={(event) => {
        // Closing the box without an answer leaves the question for the next start.
        if (!event.open) asking.set(null);
      }}
    >
      <DialogHeader>
        <DialogTitle>{t("mirrors.question")}</DialogTitle>
        <DialogDescription>{t("mirrors.why")}</DialogDescription>
      </DialogHeader>
      <View style={{ gap: 0 }}>
        {(asking()?.mirrors ?? []).map((entry) => (
          <Text class={terminal ? "text-sm text-foreground" : "text-[13px] leading-[18px] text-foreground"} style={{ userSelect: "text" }}>
            {t("settings.mirror", { source: t(`source.${entry.source}`), url: entry.url, by: entry.by })}
          </Text>
        ))}
      </View>
      <Text class={terminal ? "text-sm text-muted-foreground" : "text-[13px] leading-[18px] text-muted-foreground"}>{t("mirrors.later")}</Text>
      <DialogFooter>
        <Button variant="outline" size={terminal ? undefined : "sm"} onPress={() => void answer(false)} testID="mirrors-no">
          {t("mirrors.no")}
        </Button>
        <Button size={terminal ? undefined : "sm"} onPress={() => void answer(true)} testID="mirrors-yes">
          {t("mirrors.yes")}
        </Button>
      </DialogFooter>
    </Dialog>
  );
}
