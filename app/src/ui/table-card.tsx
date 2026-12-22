// The white card a table sits in, in a window, as tall as the table (`fitTable`). DataTable's own
// box takes no padding, so the card gives it: 8 points about the rows' round highlight. The line
// under the titles is the card's, in the selected row's grey, and starts where the text does, 8
// points in from the highlight: a selected first row takes it in, a little wider.
import type { JSX } from "nsh/jsx-runtime";
import { Text, View } from "nsh";
import type { DataTableHeaderCell } from "nsh/base";
import { terminal } from "./utils";
import { HAIRLINE } from "./separator";
import { TABLE_HEADER } from "./table";
import { TITLE_CLASS } from "./section-title";
import { Icon } from "./icon";
import chevronIcon from "../icons/chevron-right.svg";

const INSET = 16;

export function TableCard(props: { children: JSX.Element }) {
  return terminal ? (
    <View style={{ flex: 1 }}>{props.children}</View>
  ) : (
    <View class="bg-card rounded-[14px] border-[0.5px] border-border overflow-hidden px-2 pb-2" style={{ flexShrink: 1, minHeight: 0 }}>
      {props.children}
      <View class="bg-foreground/[0.06]" style={{ position: "absolute", top: TABLE_HEADER - HAIRLINE, left: INSET, right: INSET, height: HAIRLINE }} />
    </View>
  );
}

/** In a window a row that opens its details on the right ends in a chevron, as a list's row does. */
export function Chevron() {
  return (
    <View class="flex-1 flex-row items-center justify-end">
      <Icon src={chevronIcon} color="muted-foreground" />
    </View>
  );
}

/** A column's title in a window. The table's own are semibold, whatever `headerCell` says. */
export function headerTitle(value: DataTableHeaderCell) {
  return (
    <Text class={TITLE_CLASS} style={{ numberOfLines: 1 }}>
      {value.title}
    </Text>
  );
}
