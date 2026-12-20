// shadcn/ui's Dropdown Menu, on NSH's Menu: https://ui.shadcn.com/docs/components/dropdown-menu
import type { JSX } from "nsh/jsx-runtime";
import { Text } from "nsh";
import { Menu, MenuItem, MenuSeparator } from "nsh/base";
import { cn, terminal } from "./utils";
import { Icon } from "./icon";
import check from "./check.svg";

/** `trigger`: what opens it, a view that looks like a button (`buttonVariants`); the menu makes it pressable. */
export function DropdownMenu(props: { trigger: JSX.Element; align?: "start" | "center" | "end"; children: JSX.Element }) {
  return (
    <Menu
      trigger={props.trigger}
      placement="bottom"
      align={props.align ?? "end"}
      offset={4}
      presentation="popover"
      // In a window a card like the pages' (white, a hairline edge, 14 point corners, no shadow).
      popupClass={terminal ? "border border-border" : "bg-popover border-[0.5px] border-border rounded-[14px] overflow-hidden p-1.5"}
      popupStyle={terminal ? undefined : { minWidth: 160 }}
    >
      {props.children}
    </Menu>
  );
}

/** `checked`: one choice of a group (shadcn's Radio Item), with a check before it while it is the one. */
export function DropdownMenuItem(props: { onSelect: () => void; disabled?: boolean; destructive?: boolean; checked?: boolean; testID?: string; children: string }) {
  return (
    <MenuItem
      onSelect={props.onSelect}
      disabled={props.disabled}
      destructive={props.destructive}
      checked={props.checked}
      role={props.checked === undefined ? undefined : "menuitemradio"}
      indicator={props.checked === undefined ? undefined : terminal ? <Text>✓</Text> : <Icon src={check} size={14} color="popover-foreground" />}
      indicatorClass={props.checked === undefined ? undefined : terminal ? "w-2 opacity-0 checked:opacity-100" : "size-4 items-center justify-center opacity-0 checked:opacity-100"}
      testID={props.testID}
      class={terminal ? "px-1" : "flex-row items-center gap-2 rounded-lg px-2 py-1.5 hover:bg-accent focus:bg-accent disabled:opacity-50"}
    >
      <Text class={cn(terminal ? "text-sm" : "text-[13px]", props.destructive ? "text-destructive" : "text-popover-foreground")} style={{ numberOfLines: 1 }}>
        {props.children}
      </Text>
    </MenuItem>
  );
}

export function DropdownMenuSeparator() {
  return <MenuSeparator class={terminal ? "" : "-mx-1.5 my-1 h-[0.5px] bg-border"} />;
}
