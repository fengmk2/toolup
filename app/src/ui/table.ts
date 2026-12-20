// shadcn/ui's Table, as the classes of NSH's DataTable: https://ui.shadcn.com/docs/components/table
import { terminal } from "./utils";

export const tableClasses = terminal
  ? {
      root: "bg-background",
      header: "border-b border-border",
      headerCell: "text-muted-foreground",
      cell: "text-foreground",
      rowHover: "bg-accent/50",
      rowSelected: "bg-accent",
    }
  : {
      // In a white card (TableCard): the titles in grey over a line (the card draws it), no lines
      // between the rows. A row the pointer is on, or the selected one, is a shade darker, with
      // round corners, a little wider than the line; the selected one darker than the pointer's.
      // The titles are not bold: the table's own titles are.
      // Rows keep a point of the card's white above and below their shade: two shaded rows side by
      // side stand 2 points apart.
      root: "bg-transparent",
      header: "",
      headerCell: "px-2 text-xs font-normal text-muted-foreground",
      row: "rounded-lg border-y border-card",
      cell: "px-2 text-[13px] font-normal text-foreground",
      rowHover: "bg-foreground/[0.03]",
      rowSelected: "bg-foreground/[0.06]",
    };

/** The heights of a table's rows and of its header in a window, in points. */
export const TABLE_ROW = 48;
export const TABLE_HEADER = 44;

/**
 * A table as tall as its rows, at least one for the line an empty table shows: it gives way, and
 * scrolls, where the page is shorter. In a terminal it fills its place.
 */
export function fitTable(rows: number) {
  return terminal ? { flex: 1 } : { height: TABLE_HEADER + Math.max(rows, 1) * TABLE_ROW, flexShrink: 1, minHeight: TABLE_HEADER + TABLE_ROW };
}

/** The text of a cell the app draws itself (`renderCell`), as a plain cell's. */
export const cellText = "text-[13px] text-foreground";
export const cellMuted = "text-[13px] text-muted-foreground";
/** The size of a table's text in a window, for what takes a size (a version). */
export const CELL_TEXT = 13;
