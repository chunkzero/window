import { definePluginConfig } from "rpp:config";
import type { Access, PluginEntry } from "rpp:config";

import { checkOptions, clientDirectory, kotlinTarget } from "./project.ts";
import type { KotlinTarget, WindowOptions } from "./project.ts";

export type { KotlinTarget } from "./project.ts";

export type WindowConfig = Omit<WindowOptions, "kotlin" | "blood"> & {
    /**
     * Generate Kotlin bindings into the `output` directory, relative to the project root. `target` picks the server
     * API window views bind to: `minestom` views take a `Player`; `agnostic` views take any
     * `WindowHost`. HUD views are the same for every target.
     */
    kotlin?: { package: string; output: string; target: KotlinTarget };
    /**
     * Generate Blood code for bloodyhell servers in `namespace` into the `output` directory, relative to the project
     * root. Full-screen windows are left out with a warning.
     */
    blood?: { namespace: string; output: string };
};

const configure: (options: WindowOptions, access?: Access) => PluginEntry = definePluginConfig<WindowOptions>("window");

/** Configure the Window plugin in `rpp.config.ts`. */
const window: (config?: WindowConfig, access?: Access) => PluginEntry = (config = {}, access) => {
    checkOptions(config);
    const { kotlin, blood, ...rest } = config;
    const outputs = {
        ...(kotlin === undefined ? {} : { kotlin: kotlin.output }),
        ...(blood === undefined ? {} : { blood: blood.output }),
        ...(rest.previews === undefined ? {} : { previews: rest.previews.output }),
    };
    const options: WindowOptions = {
        ...rest,
        ...(kotlin === undefined
            ? {}
            : { kotlin: { packageName: kotlin.package, target: kotlinTarget(kotlin.target) } }),
        ...(blood === undefined ? {} : { blood: { namespace: blood.namespace } }),
    };
    const assets = {
        clientAssets: rest.clientAssets,
        "previews.assets": rest.previews?.assets,
    };
    const readable = Object.entries(assets).flatMap(([option, path]) =>
        path === undefined ? [] : [clientDirectory(path, option)],
    );
    return configure(options, {
        ...access,
        ...(readable.length === 0
            ? {}
            : {
                  security: "trusted",
                  permissions: {
                      ...access?.permissions,
                      read: [...(access?.permissions?.read ?? []), ...new Set(readable)],
                  },
              }),
        ...(Object.keys(outputs).length === 0 ? {} : { outputs: { ...access?.outputs, ...outputs } }),
    });
};

export default window;
