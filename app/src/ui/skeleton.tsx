// shadcn/ui's Skeleton (https://ui.shadcn.com/docs/components/skeleton), and the shapes of the
// app's pages drawn with it while a scan runs: the figures' cards, a table's card and the details,
// in their places, so nothing moves when the scan's results take them.
import { View } from "nsh";
import type { ViewStyle } from "nsh";
import { cn } from "./utils";
import { TableCard } from "./table-card";
import { TABLE_HEADER, TABLE_ROW } from "./table";

/** A grey block that pulses: a line of text, an icon, a button, before it is there. */
export function Skeleton(props: { class?: string; style?: ViewStyle }) {
  return (
    <View
      class={cn("rounded-md bg-foreground/[0.06]", props.class)}
      style={{ animationName: "pulse", animationDuration: 1600, ...props.style }}
    />
  );
}

const card = "bg-card rounded-[14px] border-[0.5px] border-border";

/** Installed's three figures, each a card: its label, its number. */
export function FiguresSkeleton() {
  return (
    <View class="flex-row gap-3" style={{ marginBottom: 8 }}>
      {[0, 1, 2].map(() => (
        <View class={`flex-1 ${card} px-4 py-3`} style={{ gap: 10 }}>
          <Skeleton style={{ width: 64, height: 12 }} />
          <Skeleton style={{ width: 36, height: 22 }} />
        </View>
      ))}
    </View>
  );
}

/** `label`: what screen readers say for the shapes, that a scan runs. */

/** A table's card: the column titles, then `rows` rows of an icon, a name, a version and a source. */
export function TableSkeleton(props: { rows: number; label: string }) {
  const row = (index: number) => (
    <View class="flex-row items-center px-2" style={{ height: TABLE_ROW, gap: 16 }}>
      <View class="flex-row items-center" style={{ flex: 1, gap: 10 }}>
        <Skeleton class="rounded-full" style={{ width: 24, height: 24 }} />
        <Skeleton style={{ width: [96, 72, 120, 84][index % 4], height: 12 }} />
      </View>
      <Skeleton style={{ width: [80, 64, 96, 72][index % 4], height: 12 }} />
      <View style={{ flex: 1 }}>
        <Skeleton style={{ width: [88, 108, 72, 96][index % 4], height: 12 }} />
      </View>
    </View>
  );
  return (
    <TableCard>
      <View testID="table-skeleton" accessible accessibilityLabel={props.label}>
        <View class="flex-row items-center px-2" style={{ height: TABLE_HEADER, gap: 16 }}>
          <View style={{ flex: 1 }}>
            <Skeleton style={{ width: 32, height: 10 }} />
          </View>
          <Skeleton style={{ width: 48, height: 10 }} />
          <View style={{ flex: 1 }}>
            <Skeleton style={{ width: 44, height: 10 }} />
          </View>
        </View>
        {Array.from({ length: props.rows }, (_, index) => row(index))}
      </View>
    </TableCard>
  );
}

/** The details: the tool's icon beside its name and description, then a titled card. */
export function DetailSkeleton(props: { label: string }) {
  return (
    <View style={{ gap: 24 }} testID="detail-skeleton" accessible accessibilityLabel={props.label}>
      <View class="flex-row items-center gap-3">
        <Skeleton class="rounded-full" style={{ width: 36, height: 36 }} />
        <View style={{ flex: 1, gap: 8 }}>
          <Skeleton style={{ width: 96, height: 14 }} />
          <Skeleton style={{ width: 200, height: 10 }} />
        </View>
      </View>
      <View style={{ gap: 8 }}>
        <Skeleton style={{ width: 72, height: 10, marginLeft: 16.5 }} />
        <View class={`${card} p-4`} style={{ gap: 12 }}>
          <Skeleton style={{ width: 120, height: 18 }} />
          <View class="flex-row gap-1.5">
            <Skeleton class="rounded-full" style={{ width: 72, height: 22 }} />
            <Skeleton class="rounded-full" style={{ width: 64, height: 22 }} />
          </View>
          <Skeleton style={{ width: 160, height: 10 }} />
        </View>
      </View>
    </View>
  );
}
