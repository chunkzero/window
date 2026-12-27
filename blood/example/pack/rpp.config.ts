import { defineConfig } from "rpp:config";
import window from "plugin:window";

export default defineConfig({
    pack: { name: "window-blood-example", description: "Window on bloodyhell", format: 104 },
    build: { source: "src", output: "dist", squash: { enabled: true, engine: "builtin", json: true, zip: true } },
    plugins: [
        window({
            coreShaders: { hud: true, hover: true },
            vanilla: { slotHighlight: false },
            blood: { namespace: "ui", output: "../ui" },
        }),
    ],
});
