/** What a handle declares. See docs/AUTHORING.md. */
export type HandleKind =
    | "flag"
    | "toggle"
    | "value"
    | "selection"
    | "text"
    | "sprite"
    | "items"
    | "collection"
    | "action"
    | "input"
    | "builtin"
    | "tint"
    | "fraction"
    | "tooltip"
    | "link";

/** The extent of an indexed handle: `[n]` or `[rows, columns]`. */
export type Shape = readonly [number] | readonly [number, number];

/** The index arguments `.at()` takes for `S`. */
export type IndexOf<S extends Shape> = S extends readonly [number] ? [i: number] : [row: number, column: number];

/** A handle, or one entry of an indexed handle, as a prop reads it. */
export interface Ref<K extends HandleKind = HandleKind, V extends string = string> {
    readonly kind: K;
    readonly id: string;
    readonly values?: readonly V[];
    readonly shape?: Shape;
    readonly initial?: string | boolean;
    readonly selectable?: boolean;
    /** The entry an indexed handle's `.at()` selected. */
    readonly at?: readonly number[];
    /** Type-only: an indexed handle is read through `.at()`. */
    readonly indexed?: false;
    /** Type-only: a plain read is neither a comparison nor a setter. */
    readonly comparison?: false;
    readonly assigns?: false;
}

/** An indexed handle; select an entry with `.at()`. */
export type Indexed<R extends Ref, S extends Shape> = Omit<R, "indexed" | "is" | "set"> & {
    readonly shape: Readonly<S>;
    readonly indexed?: true;
    at(...index: IndexOf<S>): R;
};

/** A value or selection compared with one of its values: `mode.is("buy")`. */
export type Is = Omit<Ref<"value" | "selection">, "comparison"> & { readonly is: string; readonly comparison: true };
/** A selection click that assigns one of its values: `category.set("gear")`. */
export type Set = Omit<Ref<"selection">, "assigns"> & { readonly set: string; readonly assigns: true };

/** A Boolean a `<Show when>` or `<Button enabled>` reads. */
export type Condition = Ref<"flag" | "toggle"> | Is;
/** What a click does: call an action, change UI-owned state, run a runtime action, or open a web page. */
export type ClickAction = Ref<"action" | "builtin" | "toggle" | "link"> | Set;

export type Flag = Ref<"flag">;
export type Toggle = Ref<"toggle">;
export type Text = Ref<"text">;
/** A runtime sprite; `only` narrows it to some sprites of the `defineWindows` catalog. */
export interface Sprite<O extends string = string> extends Ref<"sprite"> {
    readonly only?: readonly O[];
}
export type Items = Ref<"items">;
export type Collection = Ref<"collection">;
export type Action = Ref<"action">;
export type Input = Ref<"input">;
export type Builtin = Ref<"builtin">;
export type Fraction = Ref<"fraction">;
export type LiveTooltip = Ref<"tooltip">;
export type Link = Ref<"link">;

export interface Value<V extends string = string> extends Ref<"value", V> {
    readonly values: readonly V[];
    /** A condition that holds while the value is `value`. */
    is(value: V): Is;
}

export interface Selection<V extends string = string> extends Ref<"selection", V> {
    readonly values: readonly V[];
    /** A condition that holds while the selection is `value`. */
    is(value: V): Is;
    /** A click that selects `value`. */
    set(value: V): Set;
}

/**
 * A color Kotlin picks from a fixed palette. A `tint` prop multiplies art by it; a text `color` takes it. `values`
 * names the palette entries and `colors` holds the `#rrggbb` color of each.
 */
export interface Tint<V extends string = string> extends Ref<"tint", V> {
    readonly values: readonly V[];
    readonly colors: readonly string[];
}

/** Runtime actions the runtime resolves without a Kotlin member. */
export type BuiltinId = "window:close";

type Fields = Record<string, unknown>;

/** The handle fields of an element's JSON: declaration, entry, and comparison or assigned value. */
export function refJson(ref: { readonly kind: HandleKind; readonly id: string }): Fields {
    const out: Fields = { kind: ref.kind, id: ref.id };
    const fields = ref as unknown as Fields;
    for (const key of ["values", "shape", "initial", "selectable", "only", "at", "is", "set"]) {
        // An indexed handle's `at` is its entry selector, not an entry.
        if (fields[key] !== undefined && typeof fields[key] !== "function") {
            out[key] = fields[key];
        }
    }
    return out;
}

/** Whether `value` is a handle reference rather than a string binding name. */
export function isRef(value: unknown): value is Ref {
    return typeof value === "object" && value !== null && "kind" in value && "id" in value;
}

function requireId(id: unknown, kind: string): asserts id is string {
    if (typeof id !== "string" || !/^[a-z][a-z0-9_]*$/.test(id)) {
        throw new Error(`${kind} id ${JSON.stringify(id)} must match ^[a-z][a-z0-9_]*$`);
    }
}

function requireShape(shape: unknown, id: string): void {
    const valid =
        Array.isArray(shape) &&
        (shape.length === 1 || shape.length === 2) &&
        shape.every((n) => Number.isInteger(n) && (n as number) > 0);
    if (!valid) {
        throw new Error(`handle \`${id}\` shape must be [n] or [rows, columns] of positive integers`);
    }
}

function make<R extends Ref>(base: R, extend: (ref: R) => object): R {
    return Object.freeze({ ...base, ...extend(base) }) as R;
}

/** Adds `.at()` to a shaped handle; each entry keeps the handle's other helpers. */
function shaped<R extends Ref>(base: R, shape: Shape | undefined, extend: (ref: R) => object): unknown {
    if (shape === undefined) {
        return make(base, extend);
    }
    requireShape(shape, base.id);
    const ref = { ...base, shape } as R;
    return Object.freeze({
        ...ref,
        at(...index: number[]): R {
            if (
                index.length !== shape.length ||
                index.some((n, d) => !Number.isInteger(n) || n < 0 || n >= shape[d]!)
            ) {
                throw new Error(`\`${base.id}.at(${index.join(", ")})\` is outside its shape [${shape.join(", ")}]`);
            }
            return make({ ...ref, at: index }, extend);
        },
    });
}

const none = (): object => ({});

function enumerated<V extends string>(kind: string, id: string, values: readonly V[]): readonly V[] {
    requireId(id, kind);
    if (!Array.isArray(values) || values.length === 0 || new globalThis.Set(values).size !== values.length) {
        throw new Error(`${kind} \`${id}\` requires distinct values`);
    }
    return Object.freeze([...values]);
}

function comparable<V extends string>(ref: Ref<"value" | "selection", V>): { is(value: V): Is } {
    return {
        is(value: V): Is {
            if (!ref.values?.includes(value)) {
                throw new Error(`\`${ref.id}.is(${JSON.stringify(value)})\` is not one of its values`);
            }
            return Object.freeze({ ...refJson(ref), is: value }) as unknown as Is;
        },
    };
}

/** A Boolean Kotlin computes: `protected abstract fun canBuy(): Boolean`. */
export function flag(id: string): Flag;
export function flag<const S extends Shape>(id: string, options: { shape: S }): Indexed<Flag, S>;
export function flag(id: string, options?: { shape?: Shape }): unknown {
    requireId(id, "flag");
    return shaped({ kind: "flag", id } as Flag, options?.shape, none);
}

/** A Boolean the UI owns: `protected var favorites: Boolean` plus `onFavoritesChanged(value)`. */
export function toggle(id: string, options: { initial?: boolean } = {}): Toggle {
    requireId(id, "toggle");
    return make({ kind: "toggle", id, initial: options.initial ?? false } as Toggle, none);
}

/** One of `values`, computed by Kotlin as a generated enum. */
export function value<const V extends string>(id: string, values: readonly [V, ...V[]]): Value<V>;
export function value<const V extends string, const S extends Shape>(
    id: string,
    values: readonly [V, ...V[]],
    options: { shape: S },
): Indexed<Value<V>, S>;
export function value(id: string, values: readonly string[], options?: { shape?: Shape }): unknown {
    const base = { kind: "value", id, values: enumerated("value", id, values) } as Value;
    return shaped(base, options?.shape, comparable);
}

/** One of `values`, owned by the UI: `protected var category: Category` plus `onCategoryChanged(value)`. */
export function selection<const V extends string>(
    id: string,
    values: readonly [V, ...V[]],
    options: { initial?: NoInfer<V> } = {},
): Selection<V> {
    const all = enumerated("selection", id, values);
    const initial = options.initial ?? all[0]!;
    if (!all.includes(initial)) {
        throw new Error(`selection \`${id}\` initial ${JSON.stringify(initial)} is not one of its values`);
    }
    const base = { kind: "selection", id, values: all, initial } as unknown as Selection<V>;
    return make(base, (ref) => ({
        ...comparable(ref),
        set(value: V): Set {
            if (!all.includes(value)) {
                throw new Error(`\`${id}.set(${JSON.stringify(value)})\` is not one of its values`);
            }
            return Object.freeze({ ...refJson(ref), set: value }) as unknown as Set;
        },
    }));
}

/**
 * A color from `palette`, which maps each entry's name to its `#rrggbb` color. Kotlin picks the entry as a generated
 * enum: `protected abstract fun tone(): Tone`. The palette is fixed when the pack is built.
 */
export function tint<const V extends string>(id: string, palette: Readonly<Record<V, string>>): Tint<V> {
    if (typeof palette !== "object" || palette === null) {
        throw new Error(`tint \`${id}\` requires a palette of named colors`);
    }
    const values = enumerated("tint", id, Object.keys(palette) as V[]);
    const colors = values.map((name) => {
        const color = palette[name];
        if (typeof color !== "string" || !/^#[0-9a-fA-F]{6}$/.test(color)) {
            throw new Error(`tint \`${id}\` entry \`${name}\` must be a "#rrggbb" color; got ${JSON.stringify(color)}`);
        }
        return color.toLowerCase();
    });
    return make({ kind: "tint", id, values, colors: Object.freeze(colors) } as Tint<V>, none);
}

/** How much of a `<Bar>` is filled, from 0 to 1: `protected abstract fun health(): Float`. */
export function fraction(id: string): Fraction;
export function fraction<const S extends Shape>(id: string, options: { shape: S }): Indexed<Fraction, S>;
export function fraction(id: string, options?: { shape?: Shape }): unknown {
    requireId(id, "fraction");
    return shaped({ kind: "fraction", id } as Fraction, options?.shape, none);
}

/**
 * The tooltip of a `<Region>`, a title and lines: `protected abstract fun offer(): Tooltip?`. With `null` the region has
 * none, and still draws its hover.
 */
export function tooltip(id: string): LiveTooltip;
export function tooltip<const S extends Shape>(id: string, options: { shape: S }): Indexed<LiveTooltip, S>;
export function tooltip(id: string, options?: { shape?: Shape }): unknown {
    requireId(id, "tooltip");
    return shaped({ kind: "tooltip", id } as LiveTooltip, options?.shape, none);
}

/** Dynamic text: `protected abstract fun title(): Component`. */
export function text(id: string): Text;
export function text<const S extends Shape>(id: string, options: { shape: S }): Indexed<Text, S>;
export function text(id: string, options?: { shape?: Shape }): unknown {
    requireId(id, "text");
    return shaped({ kind: "text", id } as Text, options?.shape, none);
}

/**
 * A runtime sprite: `protected abstract fun iconSprite(): WindowSprite?`. With `only`, it returns a generated enum of
 * those `defineWindows` catalog sprites instead.
 */
export function sprite(id: string): Sprite;
// The overload with both options comes first: spread options skip the excess property check, so they would match one of
// the narrower overloads.
export function sprite<const O extends string, const S extends Shape>(
    id: string,
    options: { only: readonly [O, ...O[]]; shape: S },
): Indexed<Sprite<O>, S>;
export function sprite<const O extends string>(id: string, options: { only: readonly [O, ...O[]] }): Sprite<O>;
export function sprite<const S extends Shape>(id: string, options: { shape: S }): Indexed<Sprite, S>;
export function sprite(id: string, options?: { only?: readonly string[]; shape?: Shape }): unknown {
    requireId(id, "sprite");
    const only = options?.only === undefined ? {} : { only: enumerated("sprite", id, options.only) };
    return shaped({ kind: "sprite", id, ...only } as Sprite, options?.shape, none);
}

/** An inventory item: `protected abstract fun stack(): ItemStack?`. */
export function items(id: string): Items;
export function items<const S extends Shape>(id: string, options: { shape: S }): Indexed<Items, S>;
export function items(id: string, options?: { shape?: Shape }): unknown {
    requireId(id, "items");
    return shaped({ kind: "items", id } as Items, options?.shape, none);
}

/**
 * A collection's cells: `protected abstract val products: WindowCollection<ItemStack>`. `selectable` lets its
 * `<Collection selected>` sprite mark the selected cell.
 */
export function collection(id: string, options: { selectable?: boolean } = {}): Collection {
    requireId(id, "collection");
    const base = { kind: "collection", id, ...(options.selectable === true ? { selectable: true } : {}) };
    return make(base as Collection, none);
}

/** A click Kotlin handles: `protected abstract fun onBuy(click: Click)`, or `IndexedClick` when indexed. */
export function action(id: string): Action;
export function action<const S extends Shape>(id: string, options: { shape: S }): Indexed<Action, S>;
export function action(id: string, options?: { shape?: Shape }): unknown {
    requireId(id, "action");
    return shaped({ kind: "action", id } as Action, options?.shape, none);
}

/**
 * The web page a click in a dialog opens, an http or https URL: `protected abstract fun store(): String?`. The client
 * asks the player first, and the server is not told of the click. With `null` there is nothing to click.
 */
export function link(id: string): Link;
export function link<const S extends Shape>(id: string, options: { shape: S }): Indexed<Link, S>;
export function link(id: string, options?: { shape?: Shape }): unknown {
    requireId(id, "link");
    return shaped({ kind: "link", id } as Link, options?.shape, none);
}

/** An anvil text input: `protected abstract fun onQueryChanged(value: String)`. */
export function input(id: string): Input {
    requireId(id, "input");
    return make({ kind: "input", id } as Input, none);
}

/** A runtime action with no Kotlin member, such as `window:close`. */
export function builtin(id: BuiltinId): Builtin {
    if (id !== "window:close") {
        throw new Error(`unknown runtime action ${JSON.stringify(id)}`);
    }
    return make({ kind: "builtin", id } as Builtin, none);
}
