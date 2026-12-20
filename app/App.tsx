import { mount } from "nsh";
import { Window } from "nsh/desktop";
import { preferences, show } from "./src/core";
import { Installed, WINDOW_MIN } from "./src/Installed";

// The language and the appearance the user picked in the settings. Until they are read, and when
// they cannot be, the app follows the system.
void preferences().then((kept) => show(kept.settings), () => {});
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
