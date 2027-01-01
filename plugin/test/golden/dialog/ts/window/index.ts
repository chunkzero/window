import { defineWindows } from "plugin:window/ui";

import market from "./market.tsx";

export default defineWindows({
    windows: [market],
    fonts: { runes: { texture: "window/runes.png", chars: ["Buy"] } },
});
