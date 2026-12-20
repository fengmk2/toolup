// shadcn/ui's Radio Group: https://ui.shadcn.com/docs/components/radio-group
import type { JSX } from "nsh/jsx-runtime";
import { Text, View } from "nsh";
import { Radio, RadioGroup as BaseRadioGroup } from "nsh/base";
import { cn, terminal } from "./utils";

export function RadioGroup(props: {
  axis: "horizontal" | "vertical";
  accessibilityLabel: string;
  testID?: string;
  class?: string;
  children: JSX.Element;
}) {
  return (
    <BaseRadioGroup
      axis={props.axis}
      accessibilityLabel={props.accessibilityLabel}
      testID={props.testID}
      class={cn(props.axis === "horizontal" ? "flex-row" : "", terminal ? "gap-0" : "gap-3", props.class)}
    >
      {props.children}
    </BaseRadioGroup>
  );
}

/** An option with its label beside it. */
export function RadioGroupItem(props: { checked: boolean; onChange: () => void; testID?: string; textClass?: string; children: string }) {
  return (
    <Radio checked={props.checked} onChange={props.onChange} class="flex-row items-center gap-2" testID={props.testID}>
      {/* A terminal draws its own mark. */}
      {terminal ? null : (
        <View class="size-4 items-center justify-center rounded-full border border-input shadow-xs dark:bg-input/30">
          {props.checked ? <View class="size-2 rounded-full bg-primary" /> : null}
        </View>
      )}
      <Text class={props.textClass ?? "text-sm text-foreground"}>{props.children}</Text>
    </Radio>
  );
}
