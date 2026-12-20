// shadcn/ui's Badge: https://ui.shadcn.com/docs/components/badge
import { Text, View } from "nsh";
import { cn } from "./utils";

export type BadgeVariant = "default" | "secondary" | "destructive" | "outline";

const variants: Record<BadgeVariant, { box: string; text: string }> = {
  default: { box: "border-transparent bg-primary", text: "text-primary-foreground" },
  secondary: { box: "border-transparent bg-secondary", text: "text-secondary-foreground" },
  destructive: { box: "border-transparent bg-destructive", text: "text-white" },
  outline: { box: "border-border", text: "text-foreground" },
};

export function Badge(props: { variant?: BadgeVariant; class?: string; children: string | number }) {
  const look = () => variants[props.variant ?? "default"];
  return (
    <View class={cn("items-center justify-center rounded-full border px-2.5 py-0.5", look().box, props.class)}>
      <Text class={cn("text-xs", look().text)} style={{ fontVariant: "tabular-nums", numberOfLines: 1 }}>
        {props.children}
      </Text>
    </View>
  );
}
