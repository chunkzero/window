import {
    action,
    collection,
    flag,
    fraction,
    input,
    items,
    link,
    selection,
    text,
    toggle,
    tooltip,
} from "plugin:window/bind";

export const category = selection("category", ["all", "tools", "food"]);
export const affordable = toggle("affordable");

export const goods = collection("goods", { selectable: true });
export const previous = action("previous");
export const next = action("next");
export const canPrevious = flag("can_previous");
export const canNext = flag("can_next");
export const page = text("page");

export const search = action("search");
export const picked = text("picked");
export const coins = text("coins");
export const buy = action("buy");
export const canBuy = flag("can_buy");

// The search window
export const query = input("query");
export const back = action("back");
export const confirm = action("confirm");

// The purse HUD
export const goal = fraction("goal");

// The workshop
export const kind = selection("kind", ["all", "parts", "machines"]);
export const shelf = collection("shelf", { selectable: true });
export const ready = toggle("ready");
export const tally = text("tally");
export const thing = items("thing");
/** A web page about it, if there is one. */
export const guide = link("guide");
export const thingName = text("thing_name");
export const about = text("about");
export const needs = collection("needs");
export const make = action("make");
export const makeLabel = text("make_label");
/** What making one takes. */
export const recipe = tooltip("recipe");
export const canMake = flag("can_make");
export const progress = fraction("progress");
export const leave = text("leave");
