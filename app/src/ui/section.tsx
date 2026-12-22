// A part of the details pane: its title and, in a window, its content on a card, or on cards of
// its own (`cards`), the title in line with their text. In it, rows of a label and its value.
import { Text, View } from "nsh";
import type { JSX } from "nsh/jsx-runtime";
import { SectionTitle } from "./section-title";
import { terminal } from "./utils";

/** The text of a row, a size under the body text: 13 points on lines of 18. */
export const small = "text-[13px] leading-[18px]";

export function Section(props: { title: string; cards?: boolean; children: JSX.Element }) {
  return (
    <View style={{ gap: terminal ? 0 : 8 }}>
      {terminal ? <Text class="text-xs text-muted-foreground">{props.title}</Text> : <SectionTitle>{props.title}</SectionTitle>}
      {terminal || props.cards ? props.children : <View class="bg-card rounded-[14px] border-[0.5px] border-border p-4">{props.children}</View>}
    </View>
  );
}

/** `width`: the label's, in a window, the same for every row of a section. */
export function Row(props: { label: string; width: number; children: JSX.Element }) {
  return (
    <View class="flex-row" style={{ gap: terminal ? 1 : 12 }}>
      <Text class={`${small} text-muted-foreground`} style={{ width: terminal ? undefined : props.width }}>{props.label}</Text>
      <View style={{ flex: 1, gap: terminal ? 0 : 4 }}>{props.children}</View>
    </View>
  );
}
