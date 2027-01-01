import { Bar, Box, Dialog, Footer, Header, Image, Items, Switch, Text } from "plugin:window/ui";
import type { Child } from "plugin:window/ui";
import {
    Button,
    Center,
    Collection,
    Column,
    Hotspot,
    Row,
    Spacer,
    Tabs,
    Toggle,
    art,
} from "plugin:window/theme/industrial";

import { barTrack, budgetFill, coin, hovers } from "./art.ts";
import {
    CRATE_LINES,
    balance,
    canLoad,
    canLoadLess,
    canLoadMore,
    canNext,
    canPrevious,
    crate,
    crateFill,
    crateItem,
    crateLine,
    crateTotal,
    goodName,
    goodNote,
    goodPrice,
    goods,
    leave,
    load,
    loadCount,
    loadLabel,
    loadLess,
    loadMore,
    next,
    page,
    previous,
    sample,
    sealed,
    shelf,
    status,
    train,
} from "./handles.ts";

const gold = "#ffb20b";

/** The item models the pack defines for the depot's goods. */
const goodModels = ["gold", "iron", "copper", "redstone", "lapis", "quartz", "amethyst", "echo"].map(
    (id) => `foundry:${id}`,
);

const shelves = {
    all: { label: "All", tooltip: "Everything in the depot" },
    metals: { label: "Metals", tooltip: "Ingots from the furnaces" },
    gems: { label: "Gems", tooltip: "Crystals and dust" },
};

function Panel(props: { width: number; children: Child }) {
    return (
        <Column frame={art.panel} width={props.width} padding={8} gap={4}>
            {props.children}
        </Column>
    );
}

/** The goods on the chosen shelf, a page at a time, above the train's countdown. */
function Shelf() {
    return (
        <Panel width={122}>
            <Collection bind={goods} columns={3} rows={2} size={32} gap={2} models={goodModels} />
            <Row height={20}>
                <Button onClick={previous} enabled={canPrevious} width={24} tooltip="Previous page">
                    {"<"}
                </Button>
                <Row frame={art.recess} grow={1} height={18}>
                    <Text bind={page} align="center" />
                </Row>
                <Button onClick={next} enabled={canNext} width={24} tooltip="Next page">
                    {">"}
                </Button>
            </Row>
            <Column frame={art.recess} grow={1} justify="center" align="center" gap={2}>
                <Text color="#bceeff">Next train</Text>
                <Text bind={train} width={90} align="center" color={gold} />
            </Column>
        </Panel>
    );
}

/** The selected good, how many to load, and the button that loads them. */
function Details() {
    return (
        <Panel width={148}>
            <Row gap={6} height={68}>
                <Center frame={art.recess} width={68} height={68}>
                    <Items bind={sample} size={64} models={goodModels} />
                </Center>
                <Column grow={1} gap={6}>
                    <Text bind={goodName} color={gold} />
                    <Row gap={2}>
                        <Image art={coin} />
                        <Text bind={goodPrice} />
                    </Row>
                    <Text bind={goodNote} color="#bceeff" />
                </Column>
            </Row>
            <Row height={20}>
                <Button onClick={loadLess} enabled={canLoadLess} width={24} tooltip="One less">
                    -
                </Button>
                <Row frame={art.recess} grow={1} height={18}>
                    <Text bind={loadCount} align="center" />
                </Row>
                <Button onClick={loadMore} enabled={canLoadMore} width={24} tooltip="One more">
                    +
                </Button>
            </Row>
            <Button
                onClick={load}
                enabled={canLoad}
                grow={1}
                frame={art.buttonAccent}
                hover={hovers.ring}
                tooltip="Load into the crate"
                disabled={{ tooltip: "Seal is on, the crate is full, or it costs too much" }}
            >
                <Text bind={loadLabel} color="#2a1200" shadow={false} />
            </Button>
        </Panel>
    );
}

/** What the crate holds, and the seal that sends it with the next train. */
function Crate() {
    return (
        <Panel width={110}>
            <Row gap={4} height={40}>
                <Center width={40} height={40}>
                    <Hotspot
                        tooltip={{ title: "Your crate", lines: ["Seal it to send it with the next train"] }}
                        hover={hovers.ring}
                    />
                    <Items bind={crate} size={40} models={["foundry:crate"]} />
                </Center>
                <Column grow={1} gap={4}>
                    <Text bind={crateTotal} />
                    <Bar bind={crateFill} width={48} height={4} fill={budgetFill} track={barTrack} />
                </Column>
            </Row>
            <Column frame={art.recess} grow={1} padding={2} justify="between">
                {Array.from({ length: CRATE_LINES }, (_, i) => (
                    <Row gap={4} height={16}>
                        <Box width={16} height={16}>
                            <Items bind={crateItem.at(i)} models={goodModels} />
                        </Box>
                        <Text bind={crateLine.at(i)} />
                    </Row>
                ))}
            </Column>
            <Toggle
                bind={sealed}
                height={20}
                on={{ tooltip: "Break the seal", frame: art.buttonConfirm }}
                off={{ tooltip: "Seal the crate" }}
            >
                <Switch on={sealed}>{{ true: <Image art={art.lampOn} />, false: <Image art={art.lampOff} /> }}</Switch>
                <Switch on={sealed}>{{ true: <Text>Sealed</Text>, false: <Text>Seal crate</Text> }}</Switch>
            </Toggle>
        </Panel>
    );
}

export default (
    <Dialog name="depot" text={{ color: "#ffffff", shadow: true, smallCaps: true }}>
        <Header>
            <Row frame={art.panel} width={160} height={22} justify="center">
                <Text color={gold}>Foundry depot</Text>
            </Row>
        </Header>
        <Row height={17}>
            <Tabs bind={shelf} width={58} height={17} tooltip={(value) => shelves[value].tooltip}>
                {(value) => shelves[value].label}
            </Tabs>
            <Row frame={art.recess} width={132} height={15} margin={{ left: 2 }}>
                <Text bind={status} align="center" color="#bceeff" />
            </Row>
            <Spacer />
            <Row frame={art.recess} width={74} height={15} padding={{ left: 4, right: 4 }} gap={4}>
                <Text bind={balance} align="right" color={gold} />
                <Image art={coin} />
            </Row>
        </Row>
        {/* Nothing can be clicked between the tabs and the panels. */}
        <Box frame={art.hazardBar} height={6} margin={{ top: 2, bottom: 3 }} />
        <Row grow={1} align="stretch" justify="between">
            <Shelf />
            <Details />
            <Crate />
        </Row>
        <Footer width={200} frame={art.button}>
            <Text bind={leave} width={180} align="center" />
        </Footer>
    </Dialog>
);
