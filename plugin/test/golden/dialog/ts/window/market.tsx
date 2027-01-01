import {
    Bar,
    Box,
    Case,
    Collection,
    Dialog,
    Footer,
    Header,
    Items,
    Region,
    Switch,
    Text,
    shape,
} from "plugin:window/ui";
import { action, collection, fraction, items, link, text, toggle, tooltip } from "plugin:window/bind";

const panel = shape({ kind: "panel", fill: "#303030" });
const cell = shape({ kind: "slot" });
const fill = shape({ kind: "panel", fill: "#3ddc84", border_width: 0 });
const sorted = toggle("sorted");

const offers = tooltip("offers", { shape: [2] });

// Tabs and a link above the gap between the client's two bodies, items of several sizes, a region around an item, a switch, and a
// header and a footer with live text. Tooltips are fixed in a font of their own, or live. The art is wider than one font
// glyph.
export default (
    <Dialog name="market" frame={panel} text={{ tooltipFont: "runes" }}>
        <Header>
            <Box width={120} height={22} frame={panel} justify="center" align="center">
                <Text bind={text("title")} width={110} align="center" color="#ffffff" />
            </Box>
        </Header>
        <Box height={17} gap={2} align="start">
            <Box width={60} height={16} frame={panel} justify="center" align="center">
                <Region onClick={action("tab")} tooltip="Buy" />
                <Text color="#ffffff">Goods</Text>
            </Box>
            <Box width={60} height={16} frame={panel} justify="center" align="center">
                <Region onClick={link("store")} tooltip="Opens the store" />
                <Text color="#ffffff">Store</Text>
            </Box>
        </Box>
        <Box grow={1} padding={{ top: 13, left: 8, right: 8, bottom: 8 }} gap={8}>
            <Collection
                bind={collection("stock")}
                columns={4}
                rows={3}
                size={24}
                gap={4}
                frame={cell}
                models={["golden:gem", "golden:crate"]}
            />
            <Box direction="column" grow={1} gap={4}>
                <Box height={56} align="center" justify="center">
                    <Region onClick={action("buy")} tooltip={offers.at(0)} />
                    <Items bind={items("prize")} size={48} models={["golden:prize"]} />
                </Box>
                <Text bind={text("note")} color="#ffffff" />
                <Bar bind={fraction("progress")} width={100} height={4} fill={fill} />
                <Switch bind={sorted}>
                    <Case value="true">
                        <Region onClick={sorted} tooltip={offers.at(1)} />
                        <Text color="#ffffff">Sorted</Text>
                    </Case>
                    <Case value="false">
                        <Region onClick={sorted} />
                        <Text color="#aaaaaa">Unsorted</Text>
                    </Case>
                </Switch>
            </Box>
        </Box>
        <Footer width={150} frame={panel}>
            <Text bind={text("leave")} width={140} align="center" color="#ffffff" />
        </Footer>
    </Dialog>
);
