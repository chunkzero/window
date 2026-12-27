import { Text } from "plugin:window/ui";
import { Prompt } from "plugin:window/theme/industrial";

import { back, confirm, query } from "./handles.ts";

export default (
    <Prompt
        name="search"
        title="Search"
        label="Name"
        bind={query}
        onConfirm={confirm}
        confirm={<Text>Go</Text>}
        confirmTooltip="Search"
        onBack={back}
        back={<Text>X</Text>}
    />
);
