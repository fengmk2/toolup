// shadcn/ui's Button: https://ui.shadcn.com/docs/components/button
// Toolup's own look over it: fully round, and no shadow.
import type { JSX } from "nsh/jsx-runtime";
import { computed, Text } from "nsh";
import { Button as BaseButton } from "nsh/base";
import type { ButtonProps as BaseButtonProps } from "nsh/base";
import { cn, terminal } from "./utils";

/** `surface`: Toolup's own, a white round button with a light edge, for the icons atop a column. */
export type ButtonVariant = "default" | "destructive" | "outline" | "secondary" | "ghost" | "link" | "surface";
export type ButtonSize = "default" | "sm" | "lg" | "icon" | "icon-sm";

const base =
  "flex-row items-center justify-center gap-2 rounded-full transition-all disabled:opacity-50 outline-none focus-visible:border-ring focus-visible:ring-ring/50 focus-visible:ring-[3px]";

const variants: Record<ButtonVariant, { box: string; text: string }> = {
  default: { box: "bg-primary hover:bg-primary/90", text: "text-primary-foreground" },
  destructive: { box: "bg-destructive hover:bg-destructive/90 dark:bg-destructive/60", text: "text-white" },
  outline: {
    box: "border border-input bg-background hover:bg-accent dark:bg-input/30 dark:hover:bg-input/50",
    text: "text-foreground",
  },
  secondary: { box: "bg-secondary hover:bg-secondary/80", text: "text-secondary-foreground" },
  ghost: { box: "hover:bg-accent dark:hover:bg-accent/50", text: "text-foreground" },
  surface: { box: "bg-card border-[0.5px] border-border hover:bg-accent selected:bg-accent", text: "text-foreground" },
  link: { box: "", text: "text-primary underline underline-offset-4" },
};

const sizes: Record<ButtonSize, string> = {
  // Every button is as tall as the next: 32 points.
  default: "h-8 gap-1.5 px-3",
  sm: "h-8 gap-1.5 px-3",
  lg: "h-8 px-4",
  icon: "size-8",
  "icon-sm": "size-8",
};

// A terminal draws a button's text in the color of the button's background, and a row of 16
// points is one line: there a button is its text, in a frame, and the main one is in bold.
const terminalBox: Record<ButtonVariant, string> = {
  default: "px-3 py-1 rounded-md border border-input",
  destructive: "px-3 py-1 rounded-md border border-input",
  outline: "px-3 py-1 rounded-md border border-input",
  secondary: "px-3 py-1 rounded-md border border-input",
  ghost: "px-1",
  surface: "px-1",
  link: "",
};

/** The classes of a button of `variant` and `size`, for a view that looks like one (a popover's trigger). */
export function buttonVariants(options: { variant?: ButtonVariant; size?: ButtonSize; disabled?: boolean; class?: string } = {}) {
  const variant = options.variant ?? "default";
  const size = options.size ?? "default";
  if (terminal) {
    return {
      box: cn(terminalBox[variant], options.class),
      text: cn(
        options.disabled ? "text-muted-foreground" : variant === "link" ? "text-foreground underline" : "text-foreground",
        variant === "default" && "font-bold",
      ),
    };
  }
  return {
    box: cn(base, variants[variant].box, variant === "link" ? "" : sizes[size], options.class),
    text: cn("text-sm", variants[variant].text),
  };
}

export type ButtonProps = Omit<BaseButtonProps, "children" | "class"> & {
  variant?: ButtonVariant;
  size?: ButtonSize;
  class?: string;
  /** The label, or content of the app's own (an icon). */
  children?: string | JSX.Element;
};

// Props are read where they are used, never destructured: NSH's components follow Solid, where
// reading a prop early would keep its first value.
export function Button(props: ButtonProps) {
  const look = () => buttonVariants({ variant: props.variant, size: props.size, disabled: props.disabled, class: props.class });
  // The label is one Text for the button's life, and a new label changes what it says. A terminal
  // follows a press on the text under the mouse: a new Text in its place would lose the press.
  const content = computed(() => props.children);
  const labelled = computed(() => typeof content() === "string");
  return (
    <BaseButton
      onPress={props.onPress}
      disabled={props.disabled}
      selected={props.selected}
      busy={props.busy}
      expanded={props.expanded}
      hasPopup={props.hasPopup}
      accessibilityLabel={props.accessibilityLabel}
      accessibilityHint={props.accessibilityHint}
      role={props.role}
      hitSlop={props.hitSlop}
      testID={props.testID}
      style={props.style}
      class={look().box}
    >
      {labelled() ? <Text class={look().text} style={{ numberOfLines: 1 }}>{content() as string}</Text> : content()}
    </BaseButton>
  );
}
