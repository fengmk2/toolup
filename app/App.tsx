import { mount } from "nsh";
import { Window } from "nsh/desktop";
import { Installed } from "./src/Installed";

mount(() => <Window id="main">{Installed}</Window>);
