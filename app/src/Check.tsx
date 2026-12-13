// The marks of a checkbox and of a radio in a window: a box and a ring, on the accent once checked.
// A terminal draws its own.
import { Text, View } from "nsh";

/** `enabled` false: the checkbox takes no press, and its mark is off the accent. */
export function mark(checked: boolean, enabled = true) {
  const box = !checked ? "bg-card border-input" : enabled ? "bg-primary border-primary" : "bg-muted border-input";
  return (
    <View class={`${box} border rounded`} style={{ width: 16, height: 16, alignItems: "center", justifyContent: "center" }}>
      <Text class={enabled ? "text-primary-foreground" : "text-muted-foreground"} style={{ fontSize: 11, fontWeight: "700" }}>
        {checked ? "✓" : ""}
      </Text>
    </View>
  );
}

/** The mark of a radio: a ring, filled with the accent and a dot once checked. */
export function dot(checked: boolean) {
  const ring = checked ? "bg-primary border-primary" : "bg-card border-input";
  return (
    <View class={`${ring} border rounded-full`} style={{ width: 16, height: 16, alignItems: "center", justifyContent: "center" }}>
      {checked ? <View class="bg-primary-foreground rounded-full" style={{ width: 6, height: 6 }} /> : null}
    </View>
  );
}
