import { Bar, Box, Case, Hud, Inventory, Region, Section, Switch, Text, shape } from "plugin:window/ui";
import { action, flag, fraction, text, tint } from "plugin:window/bind";
import { Button } from "plugin:window/theme/industrial";

const tone = tint("tone", { ok: "#3ddc84", low: "#ff5555" });

// Outlined, art-hovered, live-hovered and plain regions beside a shader-placed HUD, so both core shader features share the text shaders.
export default (
    <>
        <Inventory name="menu" container="generic_9x3">
            <Section of="container">
                <Button onClick={action("buy")} span={3} tooltip="Buy">
                    Buy
                </Button>
                <Button onClick={action("sell")} span={3}>
                    Sell
                </Button>
                <Button onClick={action("quiet")} span={3} tooltip="Quiet" hover={false}>
                    Quiet
                </Button>
                <Region tooltip="Info" span={2} />
                <Region tooltip="Help" span={2} hover />
                {/* Art that stretches over its region, and tinted art drawn at its own size around it. */}
                <Region onClick={action("lit")} span={2} hover={shape({ kind: "panel", fill: "#ffcc00", radius: 3 })} />
                <Region
                    onClick={action("ring")}
                    hover={{
                        art: shape({ kind: "panel", fill: "#ffffff", radius: 4, width: 20, height: 20 }),
                        fit: "center",
                        tint: "#ff5555",
                    }}
                />
                {/* Elements over the region, which overhang it and stay live. */}
                <Region
                    onClick={action("live")}
                    tooltip="Live"
                    span={4}
                    hover={() => (
                        <Box
                            frame={shape({ kind: "panel", fill: "#202020" })}
                            direction="column"
                            absolute
                            bottom={18}
                            width={70}
                        >
                            <Text color="#ffffff">Stock: é 金</Text>
                            <Text bind={text("stock")} color={tone} />
                            <Bar
                                bind={fraction("progress")}
                                width={50}
                                height={3}
                                fill={shape({ kind: "panel", fill: "#ffffff", border_width: 0 })}
                                tint={tone}
                            />
                            <Switch bind={flag("owned")}>
                                <Case value="true">
                                    <Text color="#ffffff">Owned</Text>
                                </Case>
                                <Case value="false" />
                            </Switch>
                        </Box>
                    )}
                />
            </Section>
        </Inventory>

        <Hud name="wave" anchor="bottom" offset={[0, -60]}>
            <Text bind={text("time")} width={50} align="center" />
        </Hud>
    </>
);
