// Every title in a window has this one look, small and grey: a page's, the one above a card or a
// group of cards, a table's column titles. Only the figures' labels on their cards differ. Above a
// card it is in line with the text in it: its border (half a point) and its padding (16 points).
import { Text } from "nsh";
import { terminal } from "./utils";

export const CARD_INSET = 16.5;
export const TITLE_CLASS = "text-xs font-normal text-muted-foreground";

export function SectionTitle(props: { children: string }) {
  return terminal ? (
    <Text class="text-muted-foreground">{props.children}</Text>
  ) : (
    <Text class={TITLE_CLASS} style={{ paddingLeft: CARD_INSET, numberOfLines: 1 }}>
      {props.children}
    </Text>
  );
}
