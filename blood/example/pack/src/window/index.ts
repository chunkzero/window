import { defineWindows } from "plugin:window/ui";

import market from "./market.tsx";
import purse from "./purse.tsx";
import search from "./search.tsx";
import workshop from "./workshop.tsx";

export default defineWindows({ windows: [market, search, workshop], huds: [purse] });
