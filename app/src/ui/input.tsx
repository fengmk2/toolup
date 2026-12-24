// shadcn/ui's Input: https://ui.shadcn.com/docs/components/input
import { Input as BaseInput } from "nsh/base";
import type { InputProps as BaseInputProps } from "nsh/base";
import { cn, terminal } from "./utils";

const look =
  "h-8 min-w-0 rounded-md border border-input bg-transparent px-3 py-1 text-sm text-foreground shadow-xs dark:bg-input/30 placeholder:text-muted-foreground outline-none focus-visible:border-ring focus-visible:ring-ring/50 focus-visible:ring-[3px]";
// In a terminal a row of 16 points is one line.
const terminalLook = "px-2 py-1 rounded-md border border-input text-foreground";

/** `bare`: no box of its own (no border, background or focus ring), for a field inside another shape. */
export type InputProps = Pick<BaseInputProps, "value" | "onChange" | "placeholder" | "testID" | "style" | "disabled" | "autoFocus"> & { class?: string; bare?: boolean };

// The text alone, for a field drawn by what holds it.
const bareLook = "h-8 min-w-0 border-0 rounded-none shadow-none bg-transparent dark:bg-transparent text-[13px] text-foreground placeholder:text-muted-foreground outline-none";

export function Input(props: InputProps) {
  return (
    <BaseInput
      value={props.value}
      onChange={props.onChange}
      placeholder={props.placeholder}
      disabled={props.disabled}
      autoFocus={props.autoFocus}
      // The fields take tool names, paths and addresses. Windows would correct their spelling.
      autoCorrect={false}
      testID={props.testID}
      style={props.style}
      class={cn(terminal ? terminalLook : props.bare ? bareLook : look, props.class)}
    />
  );
}
