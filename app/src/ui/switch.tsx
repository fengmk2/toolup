// shadcn/ui's Switch: https://ui.shadcn.com/docs/components/switch
import { Switch as BaseSwitch } from "nsh/base";
import { terminal } from "./utils";

export function Switch(props: {
  checked: boolean;
  disabled?: boolean;
  onChange: (event: { checked: boolean }) => void;
  /** What it turns on, for screen readers: the title of its row. */
  accessibilityLabel: string;
  testID?: string;
}) {
  return (
    <BaseSwitch
      checked={props.checked}
      disabled={props.disabled}
      onChange={props.onChange}
      accessibilityLabel={props.accessibilityLabel}
      testID={props.testID}
      trackClass={
        terminal
          ? undefined
          : "h-[18px] w-8 rounded-full bg-input checked:bg-primary disabled:opacity-50 transition-colors p-[2px]"
      }
      thumbClass={terminal ? undefined : "size-[14px] rounded-full bg-background dark:bg-foreground checked:translate-x-[14px] dark:checked:bg-primary-foreground transition-transform"}
    />
  );
}
