import { keymap, mount } from "nsh";
import { Application, Window } from "nsh/desktop";
import { preferences, show } from "./src/core";
import { Installed, WINDOW_MIN } from "./src/Installed";
import { terminal } from "./src/ui/utils";

// The language and the appearance the user picked in the settings. Until they are read, and when
// they cannot be, the app follows the system.
void preferences().then((kept) => show(kept.settings), () => {});
// In a terminal Ctrl+C quits, whatever has the keyboard. A press on a table's row opens the details
// and gives the table the keyboard, and the table binds Ctrl+C to copy the row: this binding comes
// before the table's. Selected text still copies first, as the terminal host sees to that before it
// asks for bindings. The key goes on to the host (`passThrough`), which quits at once even while the
// app's code is busy.
if (terminal) keymap.bind("ctrl+c", () => Application.quit(), { when: "always", overFocused: true, passThrough: true });
// The window draws its own title bar: the app's content reaches its top edge, the system's
// window controls over the sidebar, and the top row of each column drags the window.
const TITLE_BAR_HEIGHT = 48;
// The traffic lights (14 points) sit as far from the left edge as from the top: 17 points, the
// middle of the bar, and as far again above the sidebar's first view.
const CONTROLS_INSET = 17;
mount(() => (
  <Window
    id="main"
    titleBar={{ style: "hidden", height: TITLE_BAR_HEIGHT, controlsOffset: { x: CONTROLS_INSET, y: CONTROLS_INSET } }}
    minSize={WINDOW_MIN}
  >
    <Installed />
  </Window>
));
