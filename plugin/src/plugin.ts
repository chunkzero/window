import { components, definePlugin } from "rpp";
import type { Plugin } from "rpp";

import { generate } from "./project.ts";
import type { WindowOptions } from "./project.ts";

const plugin: Plugin<WindowOptions> = definePlugin<WindowOptions>({
    generate(ctx) {
        const { compile, renderPreviews, previewItemFiles } = components.load("compiler").exports;
        // Loaded only on use: rpp refuses a component that opens files unless `previews.assets` grants a directory.
        const openClient = () => components.load("client-assets").exports.readAssets;
        generate(ctx, compile, { render: renderPreviews, itemFiles: previewItemFiles, openClient });
    },
});

export default plugin;
