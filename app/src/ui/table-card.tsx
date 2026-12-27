// The white card a table sits in, in a window, as tall as the table (`fitTable`). DataTable's own
// box takes no padding, so the card gives it: 8 points about the rows' round highlight. The line
// under the titles is the card's, in the selected row's grey, and starts where the text does, 8
// points in from the highlight: a selected first row takes it in, a little wider.
import type { JSX } from "nsh/jsx-runtime";
import { computed, Text, View } from "nsh";
import type { DataTableHeaderCell } from "nsh/base";
import { terminal } from "./utils";
import { HAIRLINE } from "./separator";
import { TABLE_HEADER, TABLE_ROW } from "./table";
import { TITLE_CLASS } from "./section-title";
import { Icon } from "./icon";
import chevronIcon from "../icons/chevron-right.svg";

const INSET = 16;
/** The card's own padding, beside and under the table (`px-2 pb-2`). */
const PADDING = 8;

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

/**
 * A layer over the rows of a table that sits, whole, in a page that scrolls: it takes the pointer, so
 * that a wheel or a trackpad over a row scrolls the page. NSH 0.11's DataTable keeps every scroll over
 * its rows for itself, also when it has nothing to scroll (fixed by longbridge/nsh#7881, which 0.11.1
 * does not have). A press comes back by its row, and the shade under the pointer is drawn here. The
 * keyboard and assistive technologies still go to the table. Goes in the table's card, after it.
 */
export function RowsOverTable(props: { rows: number; selected: number | null; onPress: (row: number) => void; testID: string }) {
  // A scan that changes no count keeps the rows' views, so a press on its way when it ends still lands.
  const rows = computed(() => props.rows);
  return (
    <View
      style={{ position: "absolute", top: TABLE_HEADER, left: PADDING, right: PADDING }}
      accessibilityElementsHidden
      importantForAccessibility="no-hide-descendants"
    >
      {Array.from({ length: rows() }, (_, row) => (
        <View
          class="group"
          style={{ height: TABLE_ROW, paddingVertical: 1 }}
          focusable={false}
          onPress={() => props.onPress(row)}
          testID={`${props.testID}-${row}`}
        >
          <View class="flex-1 rounded-lg" classList={{ "group-hover:bg-foreground/[0.03]": props.selected !== row }} />
        </View>
      ))}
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
