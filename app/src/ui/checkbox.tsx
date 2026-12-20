// shadcn/ui's Checkbox, with its label beside it: https://ui.shadcn.com/docs/components/checkbox
import { Image, Text, token } from "nsh";
import { Checkbox as BaseCheckbox } from "nsh/base";
import check from "./check.svg";
import { cn, terminal } from "./utils";

const box =
  "size-4 items-center justify-center rounded-[4px] border border-input shadow-xs dark:bg-input/30 checked:bg-primary checked:border-primary dark:checked:bg-primary disabled:opacity-50";

export function Checkbox(props: {
  checked: boolean;
  disabled?: boolean;
  onChange: (event: { checked: boolean }) => void;
  testID?: string;
  /** The label. */
  children: string;
}) {
  return (
    <BaseCheckbox
      checked={props.checked}
      disabled={props.disabled}
      onChange={props.onChange}
      testID={props.testID}
      class="flex-row items-center gap-2"
      // A terminal draws its own box.
      indicatorClass={terminal ? undefined : box}
      indicator={
        props.checked && !terminal ? <Image src={check} style={{ width: 14, height: 14, tintColor: token("primary-foreground") }} /> : undefined
      }
    >
      <Text class={cn("text-sm text-foreground", props.disabled && "opacity-50")}>{props.children}</Text>
    </BaseCheckbox>
  );
}
