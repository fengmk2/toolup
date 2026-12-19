// shadcn/ui's Progress: https://ui.shadcn.com/docs/components/progress
import { Progress as BaseProgress } from "nsh/base";

/** `value`: percent. `indeterminate`: a pulse, until the size is known. */
export function Progress(props: { value: number; indeterminate?: boolean; accessibilityLabel: string; testID?: string }) {
  return (
    <BaseProgress
      value={props.value}
      indeterminate={props.indeterminate}
      accessibilityLabel={props.accessibilityLabel}
      trackClass="h-2 w-full overflow-hidden rounded-full bg-primary/20"
      indicatorClass={props.indeterminate ? "h-full w-1/3 rounded-full bg-primary animate-pulse" : "h-full bg-primary"}
      testID={props.testID}
    />
  );
}
