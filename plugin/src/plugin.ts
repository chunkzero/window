import { components, definePlugin } from "rpp";
import type { Plugin } from "rpp";

import { generate } from "./project.ts";
import type { WindowOptions } from "./project.ts";

const plugin: Plugin<WindowOptions> = definePlugin<WindowOptions>({
    generate(ctx) {
        const { compile, renderPreviews, previewItemFiles, dialogItemFiles } = components.load("compiler").exports;
        // Loaded only on use: rpp refuses a component that opens files unless an option grants a directory.
        const openClient = () => components.load("client-assets").exports.readAssets;
        generate(ctx, compile, { render: renderPreviews, itemFiles: previewItemFiles, dialogItemFiles, openClient });
    },
});

export default plugin;
