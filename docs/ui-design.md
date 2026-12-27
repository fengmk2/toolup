# Window UI design

How the desktop window looks and why. It follows [shadcn/ui](https://ui.shadcn.com) for components and
theme names, with Toolup's own choices on top: round buttons, no shadows, hairline borders, cards on a grey
page. The terminal app shares the code but keeps its own plain look; nothing here applies to it unless it says
so.

The components are in [`app/src/ui`](../app/src/ui), one file per shadcn component, each wrapping NSH's base
component. The theme is in [`app/nsh.json`](../app/nsh.json). The icons are listed in
[`app/src/icons/README.md`](../app/src/icons/README.md).

## Principles

- **One shape per kind of thing.** Every card, dialog, menu and popover has the same corner, border and
  background. Every page title, group title, column title and section title has the same type.
- **Quiet chrome.** No shadows. Borders are 0.5 pt. Selection and hover are a shade of the text color, not a
  hue.
- **Grey page, white cards.** Content sits on cards; the page and sidebar are greys behind them.
- **Small, regular type.** Nothing bold. Body text is 13 pt; secondary text is 12 pt and grey.
- **Loading is a skeleton,** never a spinner.

## Theme

Colors are shadcn's CSS variable names in `nsh.json`. Values that differ from shadcn's neutral theme:

| Token | Light | Dark | Use |
| --- | --- | --- | --- |
| `background` | `#F8F8F8` | `#121212` | Middle and details panes |
| `sidebar` | `#F0EFEF` | `#0E0E0E` | Sidebar |
| `sidebar-accent` | `#E2E2E2` | shadcn | Selected sidebar item |
| `card`, `popover` | white | `#1C1C1C` | Cards, dialogs, menus |
| `border`, `sidebar-border` | shadcn | `#262626` | Hairlines and frames |
| `foreground` | `#333333` | shadcn | Text; also the base of hover and selection shades |
| `muted-foreground` | `#8C8C8C` | shadcn | Secondary text, titles, icons |
| `primary` | `#333333` | shadcn | Default buttons (black, not blue) |
| `update` / `update-foreground` | `#FFC629` / `#3A2A00` | same | The changed part of a version that has an update |
| `sidebar-primary` | `#333333` | near white | Unread badge in the sidebar |

Terminal output colors, used only for a task's output (see [Tasks](#tasks)):

| Token | Light | Dark | Colors |
| --- | --- | --- | --- |
| `term-command` | `#2987F3` | `#5AA9FF` | A command Toolup ran, step headings (`==>`, `Downloading`, …) |
| `term-number` | `#8250DF` | `#BC8CFF` | Versions, sizes, durations |
| `term-link` | `#1B7C83` | `#39C5CF` | Addresses |
| `term-success` | `#1A7F37` | `#3FB950` | Words that say it went well |
| `term-warning` | `#9A6700` | `#D29922` | Warning lines |
| `term-error` | `#CF222E` | `#F85149` | Error lines |

Shades over a card or row use the foreground with opacity, so they work in both themes:

| Shade | Class |
| --- | --- |
| Row hover | `bg-foreground/[0.03]` |
| Row selected, open task | `bg-foreground/[0.06]` |
| Line inside a shaded area | `bg-foreground/[0.08]` |
| Skeleton block | `bg-foreground/[0.06]` |

## Type

| Role | Class | Size |
| --- | --- | --- |
| Titles: page, group, column, section | `TITLE_CLASS` = `text-xs font-normal text-muted-foreground` | 12 |
| Body, table cells, card text | `text-[13px]` | 13 |
| Notes under a row or field | `text-xs text-muted-foreground` | 12 |
| Tool name in the details header | `text-sm leading-[18px]` | 14 |
| Tool description in the details header | `text-xs leading-[14px] font-light` | 12 |
| Dialog title | `text-base` | 16 |
| Task output | monospace, 12 / line height 18 | 12 |

Only figures (stat cards) are larger. Titles are indented 16.5 pt (`CARD_INSET`) so they start where a card's
text does.

Links are underlined with `decoration-border`, a faint line, not the text color.

## Shapes and spacing

| Thing | Spec |
| --- | --- |
| Card, dialog, menu, popover | `rounded-[14px] border-[0.5px] border-border`, card or popover background, no shadow |
| Button | fully round, 32 pt tall at every size, no shadow |
| Icon button atop a column | `surface` variant: white, 0.5 pt border, 32 × 32 |
| Table row, menu item, code block | `rounded-lg` (8) |
| Divider | 0.5 pt (`HAIRLINE`) |

Window layout:

- Three panes: sidebar (272 wide, at least 200), middle (at least 480), details (480 wide, at least 300). The
  window is at least 1000 × 600. Pane widths are remembered.
- The title bar is gone; the traffic lights sit over the sidebar.
- The top bar of the middle pane is 48 tall (16 above, 32 of buttons), so every page's first card starts at the
  same y (56).
- Middle and details panes: 12 pt left and right, 16 pt top.
- Sidebar items: 32 tall, fully round, 2 pt apart.
- Pane dividers are hairlines in the border color.

## Components

All in `app/src/ui`. Each file links the shadcn component it follows.

- **Button** (`button.tsx`): shadcn variants plus `surface`. Round, no shadow, 32 tall.
- **Card, Alert** (`card.tsx`): the shared card shape. Alert text is 13 pt.
- **TableCard, table classes** (`table-card.tsx`, `table.ts`): a table inside a card with 8 pt around the rows.
  Header 44 tall, rows 48. No lines between rows; one faint line under the titles, from text edge to text
  edge. Each row has a 1 pt card-colored border top and bottom, so two shaded rows stand 2 pt apart.
  Tables in groups sit whole in a page that scrolls, with `RowsOverTable` over their rows (see "And about NSH 0.11.0").
- **Badge** (`badge.tsx`): round. Tags in the details pane use `secondary` (grey).
- **Dialog** (`dialog.tsx`): 420 wide by default (Confirm is 480), padding 20, gap 12, small buttons.
- **DropdownMenu** (`dropdown-menu.tsx`): card shape, padding 6, 13 pt items with an 8 pt corner, a check on
  the chosen item.
- **Popover** (`popover.ts`): card shape, padding 16.
- **Input** (`input.tsx`): shadcn's field. `bare` draws the text alone, for a field inside another shape (the
  search pill).
- **Switch, Checkbox, RadioGroup, Progress, Separator, Sidebar**: shadcn's, sized to the 32 pt rhythm.
- **SectionTitle** (`section-title.tsx`): the one title style, indented to the card's text.
- **Skeleton** (`skeleton.tsx`): pulsing grey blocks; `FiguresSkeleton`, `TableSkeleton`, `DetailSkeleton`
  draw the shapes of the stat cards, a table and the details pane.

## Pages

### Lists (Installed, Updates, Other source, Diagnostics, Not installed, Outside catalog, List)

- A page title, then the stat cards on Installed, then tables in cards.
- Installed groups by source by default; Other source is not grouped. The grouping is remembered per page.
- Outside catalog has three stat cards that are tabs: Packages, Dependencies, Unknown origin. The selected one has a
  dark border, and the table under them is its list. Each list has a table of its own, because a DataTable keeps the
  columns it was built with.
- List is there once the settings name a list. Its stat cards are tabs too: Missing, Not on the list, On the list, and
  Other when an entry needs it. A card grows with its title, since four equal ones cut "Not on the list". That table has
  no icons: its four columns need the room.
- In Installed and Outside catalog, a tool that is not on the list has a small grey icon (`not-on-list.svg`) after its
  name. Its details pane has a badge with the words.
- Rows that open a tool end in a chevron. The selected row is shaded; there are no row lines.
- Empty states sit inside the table's empty row, not as a paragraph above it.
- Updates and Diagnostics have no description line under the title.

### Search

The search icon button opens to the left into a 220 pt pill (card background, 0.5 pt border, fully round),
the icon staying at its right end. A second press closes it. The pill grows by animating its clip path
(200 ms, ease-out). The field inside is `bare`: the pill is its only frame.

### Details pane

- Header 32 tall, aligned with the middle pane's buttons: the tool's mark (28), then name over description,
  one line each, then the homepage as a globe icon button.
- Sections are titled with `SectionTitle` and sit on cards. Card text is 13 pt.
- Version tags are grey badges. The Install button sits on the right.
- An installation that opens has an outline button at its foot, before the others: Open for an app, Open in terminal
  for any other command. A session runs there; the rest waits at the prompt for its arguments. Why it did not open
  shows in red under it.

### Settings

A centered column, at most 720 wide, with no page title. Each section is a title over one card of rows. A row
is a name, an optional short note under it, and its control on the right; rows are split by hairlines. Long
explanations live only in the terminal app.

Sections: Display (language, appearance), Proxy, Mirrors (a switch for all, then one per source with its URL),
Catalog, List (the address, the state of the list, then the export), PATH, App.

### Tasks

One list, no separate output panel.

- The columns are the table's: tool, action, source, status, ended, then a chevron.
- Pressing a row opens it; pressing it again closes it; opening another closes the first. The newest task opens
  by itself, so a running task is open.
- An open row and its output are one shaded frame (`bg-foreground/[0.06]`, 8 pt corner). The row is the
  frame's first line; a faint line (`bg-foreground/[0.08]`) separates it from what follows. The chevron turns
  down.
- Under the line: the path of the full output (12 pt grey) with the task's buttons (cancel, retry, copy report)
  on the right, then the failure reason in red, then the output.
- The output is 360 tall and scrolls inside the frame, starting at its end. Only the last 400 lines are drawn.
- The output is colored as a terminal would color it. Commands run through pipes and print no colors of their
  own, so `app/src/outputColors.ts` colors each line by its look: a `$ ` line is a command (grey prompt, blue
  command), `Error:` / `fatal:` / `npm ERR!` lines are red, `Warning:` lines yellow, step headings blue, and
  inside a line versions and sizes purple, addresses teal, success words green. Its tests are in
  `app/outputColors.test.tsx`.

### Loading

While the machine is scanned, at launch or on rescan, the stat cards, the table and the details pane show
skeletons in their own shapes.

## Icons

[Lucide](https://lucide.dev/icons/), as shadcn uses them, with a black stroke the app tints with a theme color.
Muted icons use `muted-foreground`. See `app/src/icons/README.md` for the file-to-icon table and license.

## App icon

A shell prompt turned up, `^`, and its cursor, `_`, as frosted glass on a flat black tile (#0A0A0A), with no
gradient behind them. Two files hold it:

- `app/icon.icon`: the Icon Composer document macOS 26 and later show. One solid fill and one group of two glass
  layers (`Assets/prompt.svg`, `Assets/cursor.svg`), white to grey (#FFFFFF to #99999E), translucency 0.3, neutral
  shadow, specular on. The glyph spans 0.17 to 0.82 of the canvas across and sits a little below the middle. The
  system draws its dark, clear and tinted looks.
- `app/icon.svg` and `app/icon.png`: the same icon drawn by hand for every other system and for the Dock of
  `nsh run`, on an 824 tile at 100 in a 1024 canvas.

## NSH notes

Things about NSH 0.10.1 that shaped the code:

- `cn()` in `app/src/ui/utils.ts` only joins class strings; there is no tailwind-merge. A class passed in does
  not override a conflicting one in the base look, so a component needs a variant (like Input's `bare`) rather
  than an override.
- Arbitrary values (`text-[13px]`, `border-[0.5px]`, `bg-foreground/[0.06]`) work. `font-light` and
  `font-normal` work.
- A new theme token in `nsh.json` needs a restart of `nsh run`; hot reload does not pick it up.
- `DataTable` cannot show content under a row, so the Tasks list draws its own rows with the table's classes
  and sizes.

And about NSH 0.11.0:

- A border takes whole pixels. `border-[0.5px]` is one pixel on a Retina screen as before, and one pixel, a whole
  point, on a screen with one pixel per point.
- Text fields correct spelling on Windows by default. `app/src/ui/input.tsx` turns that off for every field, since
  they take tool names, paths and addresses.
- `DataTable` keeps every wheel and trackpad scroll over its rows, also when all its rows show and it has nothing to
  scroll. A table inside a `Scroll` stops the page from scrolling there. `RowsOverTable` (`table-card.tsx`) covers the
  rows of the grouped tables, and gives presses and the shade under the pointer back.
  [longbridge/nsh#7881](https://github.com/longbridge/nsh/pull/7881) fixes it in NSH after 0.11.1. With a version that
  has it, `RowsOverTable` can go.
