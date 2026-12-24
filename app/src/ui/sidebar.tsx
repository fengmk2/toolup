// shadcn/ui's Sidebar, the parts the app has: https://ui.shadcn.com/docs/components/sidebar
import type { JSX } from "nsh/jsx-runtime";
import { computed, Image, Text, token, View } from "nsh";
import { Tab, TitleBar } from "nsh/base";
import { cn } from "./utils";

/** Its width at first, a little wider than shadcn's `--sidebar-width` (16rem): the user drags its edge. */
export const SIDEBAR_WIDTH = 272;

/** Its top row is the window's title bar: the system's window controls, and room to drag the window. */
export function Sidebar(props: { children: JSX.Element }) {
  return (
    // Half a point past its panel, under the start of the line beside it, so no strip of the page
    // shows between the sidebar and the line.
    <View class="flex-1 bg-sidebar" style={{ marginRight: -0.5 }}>
      <TitleBar />
      {/* The bar is 48 points, its controls centered: the first view starts at its foot, as far below them as they are below the top. */}
      <View class="flex-1 px-2 pb-2 gap-2">{props.children}</View>
    </View>
  );
}

export function SidebarSeparator() {
  return <View class="mx-2 my-2 h-px bg-sidebar-border" />;
}

/** A view in the sidebar's menu: its icon, its name and, after them, a count. `highlight`: the count waits for the user. */
export function SidebarMenuButton(props: {
  selected: boolean;
  onPress: () => void;
  icon: Parameters<typeof Image>[0]["src"] & {};
  label: string;
  accessibilityLabel: string;
  badge?: number | null;
  highlight?: boolean;
  testID?: string;
}) {
  // Another count changes the text of the badge, and builds none again.
  const counted = computed(() => props.badge != null);
  return (
    <Tab
      selected={props.selected}
      onPress={props.onPress}
      accessibilityLabel={props.accessibilityLabel}
      // The count sits in the round end as far from its edge as from the top and bottom: 6 points.
      // The icon starts 16 points from the window's edge (8 here, 8 around the menu): its middle is
      // under the traffic lights' first light, 17 in and 14 wide.
      class={cn("h-8 flex-row items-center gap-2 rounded-full pl-2 hover:bg-sidebar-accent/50 selected:bg-sidebar-accent", counted() ? "pr-1.5" : "pr-3")}
      testID={props.testID}
    >
      <Image src={props.icon} style={{ width: 16, height: 16, tintColor: token("sidebar-foreground") }} />
      <Text
        class={cn("text-sm", props.selected ? "text-sidebar-accent-foreground" : "text-sidebar-foreground")}
        style={{ flex: 1, numberOfLines: 1 }}
      >
        {props.label}
      </Text>
      {counted() ? (
        <View
          class={cn("h-5 min-w-5 items-center justify-center rounded-full px-1.5", props.highlight && "bg-sidebar-primary")}
          testID={props.testID && `${props.testID}-count`}
        >
          <Text
            class={cn("text-xs", props.highlight ? "text-sidebar-primary-foreground" : "text-sidebar-foreground")}
            style={{ fontVariant: "tabular-nums" }}
          >
            {props.badge}
          </Text>
        </View>
      ) : null}
    </Tab>
  );
}
