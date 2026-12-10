// The mark of a checkbox in a window: a box, on the accent once checked. A terminal draws its own.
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
