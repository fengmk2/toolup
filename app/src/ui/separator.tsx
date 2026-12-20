// shadcn/ui's Separator: https://ui.shadcn.com/docs/components/separator
import { View } from "nsh";
import { cn } from "./utils";

export function Separator(props: { orientation?: "horizontal" | "vertical"; class?: string }) {
  return <View class={cn("shrink-0 bg-border", props.orientation === "vertical" ? "w-px self-stretch" : "h-px w-full", props.class)} />;
}

/** The line between two columns of the window: half a point, one pixel on a Retina screen. */
export const HAIRLINE = 0.5;

export function Divider() {
  return <View class="shrink-0 self-stretch bg-border" style={{ width: HAIRLINE }} />;
}
