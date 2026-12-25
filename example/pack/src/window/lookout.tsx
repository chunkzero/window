import { Bar, Fullscreen, Text, create } from "plugin:window/ui";
import { Button, Column, Row, art } from "plugin:window/theme/industrial";

import { barTrack, toneFill } from "./art.ts";
import { charge, signal } from "./handles.ts";

const s = create({ button: { width: 60, height: 18 } });

/** A locked-mode window: the view stays locked while the player aims the cursor, and charging fills the signal bar. */
export default (
    <Fullscreen
        name="lookout"
        mode="locked"
        backdrop="#10141a"
        align="center"
        justify="center"
        text={{ color: "#ffffff" }}
    >
        <Column frame={art.panel} width={160} padding={8} gap={6} align="center">
            <Text color="#ffe2b8">Lookout</Text>
            <Bar bind={signal} width={120} height={6} fill={toneFill} track={barTrack} tint="#ffb20b" />
            <Row gap={4}>
                <Button onClick={charge} style={{ base: s.button }} tooltip="Charges the signal">
                    Charge
                </Button>
                <Button close style={{ base: s.button }}>
                    Leave
                </Button>
            </Row>
        </Column>
    </Fullscreen>
);
