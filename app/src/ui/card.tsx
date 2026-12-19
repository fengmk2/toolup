// shadcn/ui's Card and Alert: https://ui.shadcn.com/docs/components/card,
import type { JSX } from "nsh/jsx-runtime";
// https://ui.shadcn.com/docs/components/alert
import { Text, View } from "nsh";
import type { ViewStyle } from "nsh";
import { cn, terminal } from "./utils";

/** A framed group. In a terminal, a frame alone. */
export function Card(props: { class?: string; style?: ViewStyle; testID?: string; children: JSX.Element }) {
  return (
    <View
      class={cn(terminal ? "rounded-md border border-border p-3" : "bg-card rounded-[14px] border-[0.5px] border-border py-6 px-6 gap-6", props.class)}
      style={props.style}
      testID={props.testID}
    >
      {props.children}
    </View>
  );
}

export function CardTitle(props: { children: string }) {
  return <Text class="text-card-foreground">{props.children}</Text>;
}

export function CardDescription(props: { children: string }) {
  return <Text class="text-sm text-muted-foreground">{props.children}</Text>;
}

/** A note that asks for attention, with its title and what it says. In a terminal, the lines alone. */
export function Alert(props: { testID?: string; children: JSX.Element }) {
  return (
    <View class={terminal ? "" : "bg-card rounded-[14px] border-[0.5px] border-border px-4 py-3 gap-0.5"} testID={props.testID}>
      {props.children}
    </View>
  );
}

export function AlertTitle(props: { children: string }) {
  return <Text class={terminal ? "text-card-foreground" : "text-[13px] leading-[18px] text-card-foreground"}>{props.children}</Text>;
}

export function AlertDescription(props: { class?: string; children: string }) {
  return <Text class={cn(terminal ? "text-muted-foreground" : "text-[13px] leading-[18px] text-muted-foreground", props.class)}>{props.children}</Text>;
}
