import { Bar, Hud, Text, shape } from "plugin:window/ui";
import { Row, art } from "plugin:window/theme/industrial";

import { coins, goal } from "./handles.ts";

const fill = shape({ kind: "panel", fill: "#ffb20b", border_width: 0, radius: 0, inset_depth: 0 });

export default (
    <Hud name="purse" anchor="top-left" offset={[4, 4]} frame={art.hud} padding={4} gap={2} minWidth={80}>
        <Row gap={2}>
            <Text width={34} color="#ffffff">
                Coins
            </Text>
            <Text bind={coins} width={36} align="right" color="#ffb20b" />
        </Row>
        <Bar bind={goal} width={72} height={3} fill={fill} />
    </Hud>
);
