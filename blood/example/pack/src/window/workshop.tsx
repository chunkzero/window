import {
    Bar,
    Box,
    Collection,
    Dialog,
    Footer,
    Header,
    Image,
    Items,
    Region,
    Switch,
    Text,
    shape,
} from "plugin:window/ui";
import { Button, Collection as Shelf, Column, Row, Tabs, Toggle, art } from "plugin:window/theme/industrial";

import {
    about,
    canMake,
    canNext,
    canPrevious,
    guide,
    kind,
    leave,
    make,
    makeLabel,
    needs,
    next,
    page,
    previous,
    progress,
    ready,
    recipe,
    shelf,
    tally,
    thing,
    thingName,
} from "./handles.ts";

const names = { all: "All", parts: "Parts", machines: "Machines" };
// A dialog's items are drawn by the pack, which defines these itself.
const models = ["copper", "plate", "crystal", "gear", "coil", "lamp", "flask", "crate", "engine", "robot"].map(
    (name) => `example:${name}`,
);
const fill = shape({ kind: "panel", fill: "#8dff5a", border_width: 0, radius: 0, inset_depth: 0 });

const picked = shape({
    kind: "slot",
    fill: "#05406b",
    border_color: "#ff8300",
    border_width: 1,
    width: 42,
    height: 42,
});

export default (
    <Dialog name="workshop" direction="column" gap={11} text={{ color: "#ffffff", shadow: true, smallCaps: true }}>
        <Header>
            <Row width={140} height={22} frame={art.panel} justify="center">
                <Text color="#ffb20b">Workshop</Text>
            </Row>
        </Header>
        <Row height={16} gap={2}>
            <Tabs bind={kind} width={64} height={16} tooltip={(value) => names[value]} hover>
                {(value) => <Text>{names[value]}</Text>}
            </Tabs>
            <Row grow={1} height={16} frame={art.recess} padding={{ left: 6, right: 6 }} gap={6}>
                <Bar bind={progress} width={80} height={4} fill={fill} />
                <Text bind={tally} grow={1} align="right" color="#8dff5a" />
            </Row>
        </Row>
        <Row height={143} gap={6}>
            <Column width={142} height={143} frame={art.panel} padding={6} gap={4}>
                <Shelf bind={shelf} columns={3} rows={2} size={40} gap={2} models={models} selected={picked} />
                <Row height={18} gap={2}>
                    <Button onClick={previous} enabled={canPrevious} width={38} height={18} hover>
                        Back
                    </Button>
                    <Row grow={1} height={18} frame={art.recess}>
                        <Text bind={page} grow={1} align="center" />
                    </Row>
                    <Button onClick={next} enabled={canNext} width={38} height={18} hover>
                        More
                    </Button>
                </Row>
                <Toggle
                    bind={ready}
                    height={18}
                    hover
                    on={{ tooltip: "Shows all" }}
                    off={{ tooltip: "Hides what you lack parts for" }}
                >
                    <Switch on={ready}>
                        {{ true: <Image art={art.lampOn} />, false: <Image art={art.lampOff} /> }}
                    </Switch>
                    <Text>Ready to make</Text>
                </Toggle>
            </Column>
            <Column grow={1} height={143} frame={art.panel} padding={8} gap={7}>
                <Row height={82} gap={8}>
                    <Box width={82} height={82} frame={art.recess} justify="center" align="center">
                        <Region onClick={guide} />
                        <Items bind={thing} size={64} models={models} />
                    </Box>
                    <Column grow={1} height={82} gap={6} justify="center">
                        <Text bind={thingName} color="#ffb20b" />
                        <Text bind={about} overflow="ellipsis" />
                        <Collection
                            bind={needs}
                            columns={3}
                            size={24}
                            gap={4}
                            frame={art.slot}
                            models={models}
                            action={false}
                        />
                    </Column>
                </Row>
                <Button onClick={make} enabled={canMake} height={38} hover frame={art.buttonAccent} tooltip={recipe}>
                    <Text bind={makeLabel} width={180} align="center" />
                </Button>
            </Column>
        </Row>
        <Footer width={180} frame={art.buttonDanger} justify="center" align="center">
            <Text bind={leave} width={170} align="center" color="#ffffff" />
        </Footer>
    </Dialog>
);
