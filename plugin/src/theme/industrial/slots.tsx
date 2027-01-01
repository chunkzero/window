/** Industrial's slot controls: collections, slot frames, and repeated cells. */
import { Box, Collection as CollectionPrimitive, Items, Region } from "../../ui/components.ts";
import type { Action, Indexed, Items as ItemsHandle, Link } from "../../bind/handles.ts";
import type { Element } from "../../ui/document.ts";
import { derive } from "../../ui/tokens.ts";
import type { Child, CollectionProps as CollectionPrimitiveProps, DebugProps } from "../../ui/components.ts";
import type { BoxStyle, ItemStyle, StyleValue, InheritedText } from "../../ui/styles.ts";
import type { ArtRef, HoverGraphic, ShapeArt, TooltipValue } from "../../ui/types.ts";
import { placement } from "./face.ts";
import type { Layer, VariantStyle } from "./face.ts";
import { styles } from "./styles.ts";

export interface CollectionProps extends Omit<CollectionPrimitiveProps, "name" | "bind" | "frame" | "selected"> {
    bind: NonNullable<CollectionPrimitiveProps["bind"]>;
    /** Frame of every cell; defaults to industrial's slot. */
    frame?: ArtRef;
    /** Art over the selected cell; defaults to industrial's selected slot. */
    selected?: ArtRef;
}

/** Industrial's selected slot, for the cell around an item of `size` pixels. */
function selectedSlot(size: number): ArtRef {
    const { selected } = styles.collection;
    return derive((get) => ({ ...(get(selected) as ShapeArt), width: size + 2, height: size + 2 }));
}

/** A scrolling item collection drawn as industrial slots; by default it spans the full section width. */
export function Collection(props: CollectionProps): Element {
    const { size } = props;
    return (
        <CollectionPrimitive
            {...props}
            selected={props.selected ?? (size === undefined ? styles.collection.selected : selectedSlot(size))}
            style={[{ frame: styles.collection.frame }, props.style]}
        />
    ) as Element;
}

export interface SlotsProps extends ItemStyle, DebugProps {
    /** Frame of every slot's 18x18 box; defaults to industrial's slot. */
    frame?: ArtRef;
    /** `"all"` claims the slots, so they take no clicks; defaults to `"none"`. */
    claim?: "none" | "all";
}

/** Draws a frame on each of its `span` slots. */
export function Slots(props: SlotsProps): Element {
    const { frame = styles.slots.frame, claim = "none", span = 1, ...item } = props;
    const [columns, rows] = typeof span === "number" ? [span, 1] : span;
    const cells = Array.from({ length: columns * rows }, () => <Box frame={frame} />);
    return (
        <Box {...item} span={span} display="grid" columns={columns} rows={rows}>
            {cells}
            {claim === "all" ? <Region /> : null}
        </Box>
    ) as Element;
}

export interface RepeaterProps extends ItemStyle, DebugProps {
    /** Size of one cell in slots. */
    cell: [number, number];
    columns: number;
    rows: number;
    /** Sizes the grid at 18px per slot instead of letting its section area or content size it; for full-screen windows. */
    fixed?: boolean;
    /** An action or link indexed by cell; a click calls the action with the clicked cell's index. */
    onClick?: Indexed<Action, readonly [number]> | Indexed<Link, readonly [number]>;
    tooltip?: TooltipValue | ((i: number) => TooltipValue);
    /** What hovering draws over a cell; see `<Region hover>`. A function gets the cell's index. */
    hover?: HoverGraphic | ((i: number) => Child);
    /** Items indexed by cell, shown in each cell's `itemSlot`; clicks on it still call `onClick`. */
    item?: Indexed<ItemsHandle, readonly [number]>;
    /** One-based slot of the cell `item` fills; defaults to 1. */
    itemSlot?: number;
    /** The item models `item` can show in a dialog; see `<Items models>`. */
    models?: readonly string[];
    frame?: ArtRef;
    padding?: number;
    text?: InheritedText;
    /** `cell` styles every cell's face. */
    style?: VariantStyle<"cell">;
    /** Content repeated in every cell, or a function rendering cell `i` (row-major) with indexed handles. */
    children?: Child | ((i: number) => Child);
}

const SLOT = 18;

/** A grid of `columns` x `rows` cells, each a face over `cell` slots whose content is centered in a column. */
export function Repeater(props: RepeaterProps): Element {
    const {
        cell,
        columns,
        rows,
        fixed,
        onClick,
        tooltip,
        hover,
        item,
        itemSlot = 1,
        models,
        frame,
        padding,
        text,
        style,
    } = props;
    const { children } = props;
    const [width, height] = cell;
    if (item !== undefined && (itemSlot < 1 || itemSlot > width * height)) {
        throw new Error(`<Repeater itemSlot> must be between 1 and ${width * height}`);
    }
    const placed = placement(props, [
        "cell",
        "columns",
        "rows",
        "fixed",
        "onClick",
        "tooltip",
        "hover",
        "item",
        "itemSlot",
        "models",
        "frame",
        "padding",
        "text",
        "style",
        "children",
    ]);
    const layers: Layer[] = [
        { direction: "column", justify: "center", align: "center" },
        styles.repeater.cell,
        style?.cell,
        { frame, padding },
    ];
    const cells = Array.from({ length: columns * rows }, (_, i) => {
        let stack: Child = null;
        if (item !== undefined) {
            const [x, y] = [(itemSlot - 1) % width, Math.floor((itemSlot - 1) / width)];
            stack = (
                <Box absolute left={x * SLOT} top={y * SLOT} width={SLOT - 2} height={SLOT - 2}>
                    <Items bind={item.at(i)} models={models} />
                </Box>
            );
        }
        return (
            <Box padding={1}>
                <Box grow={1} style={layers as StyleValue<BoxStyle>} text={text}>
                    {typeof children === "function" ? children(i) : children}
                    {stack}
                    <Region
                        onClick={onClick?.at(i)}
                        tooltip={typeof tooltip === "function" ? tooltip(i) : tooltip}
                        hover={typeof hover === "function" ? () => hover(i) : hover}
                    />
                </Box>
            </Box>
        );
    });
    return (
        <Box
            span={[columns * width, rows * height]}
            width={fixed ? columns * width * SLOT : undefined}
            height={fixed ? rows * height * SLOT : undefined}
            {...placed}
            display="grid"
            columns={columns}
            rows={rows}
        >
            {cells}
        </Box>
    ) as Element;
}
