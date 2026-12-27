import { action, collection, flag, fraction, input, selection, text, toggle } from "plugin:window/bind";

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
