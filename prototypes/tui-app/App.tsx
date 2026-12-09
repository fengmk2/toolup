import { mount, signal, Text, View } from "nsh";
import { DataTable } from "nsh/base";
import { Window } from "nsh/desktop";
import { Badge, Counter, Format, Tools } from "toolup-proto-native";

// Its count lives in Rust (`ext/toolup-proto-native/src/lib.rs`).
const counter = new Counter();

type Tool = { name: string; version: string; path: string };

// Found by the Rust crate: it scans PATH and runs each tool's `--version`.
const tools: Tool[] = JSON.parse(Tools.detect());

const columns = [
  { key: "name", title: "Tool", width: 96 },
  { key: "version", title: "Version", width: 280 },
  { key: "path", title: "Path", width: 320, grow: 1 },
];

function App() {
  const count = signal(counter.count);
  return (
    <View
      style={{
        flex: 1,
        paddingTop: "env(safe-area-inset-top)",
        paddingRight: "env(safe-area-inset-right)",
        paddingBottom: "env(safe-area-inset-bottom)",
        paddingLeft: "env(safe-area-inset-left)",
        gap: 16,
      }}
    >
      <Text class="text-foreground" style={{ fontSize: 22 }}>{`Toolup prototype: ${tools.length} tools on PATH`}</Text>
      <DataTable columns={columns} data={tools} style={{ flex: 1 }} />
      <View style={{ flexDirection: "row", alignItems: "center", gap: 16 }}>
        <Badge label="Press me" onPress={() => count.set(counter.increment())} />
        <Text class="text-foreground">{count() ? `Pressed ${Format.times(count())}` : "Not pressed yet"}</Text>
      </View>
    </View>
  );
}

mount(() => <Window id="main">{App}</Window>);
