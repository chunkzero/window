import { Image, Switch, Text } from "plugin:window/ui";
import {
    Button,
    Collection,
    Container,
    Hotbar,
    Inventory,
    Player,
    Row,
    Tabs,
    Toggle,
    art,
} from "plugin:window/theme/industrial";

import {
    affordable,
    buy,
    canBuy,
    canNext,
    canPrevious,
    category,
    coins,
    goods,
    next,
    page,
    picked,
    previous,
    search,
} from "./handles.ts";

const names = { all: "All", tools: "Tools", food: "Food" };

export default (
    <Inventory name="market" container="generic_9x5" title="Market">
        <Container frame={art.panel} outset={{ top: 2, right: 3, bottom: 3, left: 3 }}>
            <Tabs bind={category} span={3} tooltip={(value) => names[value]}>
                {(value) => <Text>{names[value]}</Text>}
            </Tabs>
            <Collection bind={goods} rows={2} />
            <Button onClick={previous} enabled={canPrevious} span={3}>
                Back
            </Button>
            <Row span={3} frame={art.recess}>
                <Text bind={page} align="center" />
            </Row>
            <Button onClick={next} enabled={canNext} span={3}>
                More
            </Button>
            <Row span={9} frame={art.recess} padding={{ left: 5, right: 5 }}>
                <Text bind={picked} overflow="ellipsis" />
                <Text bind={coins} width={48} align="right" color="#ffb20b" />
            </Row>
        </Container>
        <Player>
            <Toggle
                bind={affordable}
                span={5}
                on={{ tooltip: "Shows all" }}
                off={{ tooltip: "Hides what you can't buy" }}
            >
                <Switch on={affordable}>
                    {{ true: <Image art={art.lampOn} />, false: <Image art={art.lampOff} /> }}
                </Switch>
                <Text>Affordable</Text>
            </Toggle>
            <Button onClick={search} span={4} tooltip="<gray>Search by name">
                Search
            </Button>
        </Player>
        <Hotbar>
            <Button onClick={buy} enabled={canBuy} span={6} frame={art.buttonAccent}>
                <Text color="#2a1200" shadow={false}>
                    Buy
                </Text>
            </Button>
            <Button close span={3}>
                Leave
            </Button>
        </Hotbar>
    </Inventory>
);
