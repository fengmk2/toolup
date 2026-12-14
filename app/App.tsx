import { mount } from "nsh";
import { Window } from "nsh/desktop";
import { preferences, show } from "./src/core";
import { Installed } from "./src/Installed";

// The language and the appearance the user picked in the settings. Until they are read, and when
// they cannot be, the app follows the system.
void preferences().then((kept) => show(kept.settings), () => {});
mount(() => <Window id="main"><Installed /></Window>);
