// shadcn/ui's Dialog: https://ui.shadcn.com/docs/components/dialog
import type { JSX } from "nsh/jsx-runtime";
import { Text, View } from "nsh";
import { Dialog as BaseDialog } from "nsh/base";
import { cn, terminal } from "./utils";

/** The box over the window, with its backdrop: in a window a card like the pages' (white, a hairline edge, 14 point corners, no shadow), 420 points wide unless `width` says. */
export function Dialog(props: {
  open: boolean;
  onOpenChange: (event: { open: boolean }) => void;
  role?: "dialog" | "alertdialog";
  closeOnBackdropPress?: boolean;
  accessibilityLabel?: string;
  testID?: string;
  width?: number;
  children: JSX.Element;
}) {
  return (
    <BaseDialog
      open={props.open}
      role={props.role ?? "dialog"}
      animation="fade"
      testID={props.testID}
      accessibilityLabel={props.accessibilityLabel}
      closeOnBackdropPress={props.closeOnBackdropPress}
      backdropClass="bg-black/50"
      onOpenChange={props.onOpenChange}
      class={terminal ? "bg-background border border-border rounded-md" : "bg-card border-[0.5px] border-border rounded-[14px] overflow-hidden p-5 gap-3"}
      // In a terminal 16 points are one row and two columns.
      style={{ margin: "auto", width: terminal ? "90%" : (props.width ?? 420), maxHeight: "80%", ...(terminal ? { padding: 16, gap: 0 } : {}) }}
    >
      {props.children}
    </BaseDialog>
  );
}

export function DialogHeader(props: { children: JSX.Element }) {
  return <View class={terminal ? "" : "gap-1"}>{props.children}</View>;
}

export function DialogTitle(props: { children: string }) {
  return <Text class={terminal ? "text-lg text-foreground" : "text-base text-foreground"}>{props.children}</Text>;
}

export function DialogDescription(props: { children: string }) {
  return <Text class={terminal ? "text-sm text-muted-foreground" : "text-[13px] leading-[18px] text-muted-foreground"}>{props.children}</Text>;
}

export function DialogFooter(props: { class?: string; children: JSX.Element }) {
  return <View class={cn("flex-row justify-end", terminal ? "gap-3" : "gap-2", props.class)}>{props.children}</View>;
}
