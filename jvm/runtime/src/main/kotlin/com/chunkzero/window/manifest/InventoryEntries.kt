package com.chunkzero.window.manifest

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/** Which backing inventory a control slot belongs to. */
@Serializable
public enum class SlotAreaEntry {
    @SerialName("container")
    CONTAINER,

    @SerialName("player")
    PLAYER,
}

/** A typed inventory slot owned by a window control. */
@Serializable
public data class SlotRefEntry(
    /** Backing inventory area. */
    val area: SlotAreaEntry,
    /** Slot index in that area. */
    val index: Int,
)

/**
 * An inventory region: the slots it claims and fills with its hitbox item, and the action its clicks
 * name. A region listed by a switch case is claimed only while that case is active.
 */
@Serializable
public data class RegionEntry(
    /** Top-left x of the region rect in GUI pixels. */
    val x: Int,
    /** Top-left y of the region rect in GUI pixels. */
    val y: Int,
    /** Region rect width in GUI pixels. */
    val width: Int,
    /** Region rect height in GUI pixels. */
    val height: Int,
    /** Backing inventory slots whose clicks route to this region. */
    val slots: List<SlotRefEntry>,
    /**
     * Slots this region fills with its hitbox item. `null` means every slot in [slots]; a strict
     * subset leaves the anvil input's seed item in the remaining slot.
     */
    @SerialName("fill_slots") val fillSlots: List<SlotRefEntry>? = null,
    /**
     * The action id clicks name: the handler bound to it runs, else [defaultAction]. Ids in the
     * `window:` namespace are runtime actions. `null` for hover-only and claim-only regions, which
     * ignore clicks.
     */
    val action: String? = null,
    /** The runtime action, such as `window:close`, run when no handler is bound to [action]. */
    @SerialName("default_action") val defaultAction: String? = null,
    /** The name of the binding that returns the web page a click opens, instead of [action]. Only in dialogs. */
    val link: String? = null,
    /** The item filling [filledSlots]; `null` leaves them empty unless [hover] is set. */
    val hitbox: HitboxEntry? = null,
    /** What is drawn over the window while one of its [filledSlots] is hovered. */
    val hover: HoverEntry? = null,
    /** The authored element this region comes from, such as ``region `buy` ``, for diagnostics. */
    val source: String? = null,
) {
    /** The slots this region paints with its hitbox item: [fillSlots] when present, else [slots]. */
    public val filledSlots: List<SlotRefEntry>
        get() = fillSlots ?: slots
}

/** The item a region fills its slots with. */
@Serializable
public data class HitboxEntry(
    /** Item model id; `null` uses the pack's invisible `{namespace}:gui/hitbox` model. */
    @SerialName("item_model") val itemModel: String? = null,
    /** Hover tooltip. */
    val tooltip: TooltipEntry? = null,
    /** The name of the binding that returns the tooltip, instead of [tooltip]. */
    @SerialName("live_tooltip") val liveTooltip: String? = null,
    /** The font of tooltip text that sets none; `null` is the client's default. */
    @SerialName("tooltip_font") val tooltipFont: String? = null,
)

/**
 * What a region draws while hovered. It leads the title of the region's hitbox item's tooltip, and the pack's core text
 * shader moves it into place.
 */
@Serializable
public data class HoverEntry(
    /**
     * The outline, art, or static part of the hover: a glyph that holds its own place and the spacers returning the
     * cursor to its start, in the manifest's main font. Empty when nothing of the hover is static.
     */
    val text: String,
    /**
     * The slots, switches, and art layers of the window drawn in the hover above [text], in authored tree order. They
     * are not in [WindowEntry.layers]. Their slots use fonts of [HoverFontsEntry.fonts], and their switch cases and art
     * layers are glyphs like [text]; a bar among them has no [BarEntry.levels], since the shader draws as many columns
     * of the one glyph as its color says.
     */
    val layers: List<LayerEntry> = emptyList(),
)

/** A dynamic inventory item region. */
@Serializable
public data class ItemEntry(
    /** Backing inventory slots this item control populates. */
    val slots: List<SlotRefEntry>,
)

/** A repeated dynamic inventory item region. */
@Serializable
public data class CollectionEntry(
    /** Backing inventory slots, one visible cell per slot in order. */
    val slots: List<SlotRefEntry>,
    /** Whether this collection accepts a click handler. */
    val action: Boolean = true,
    /**
     * The selected-cell sprite placed over each cell's 18x18 box, indexed like [slots]; empty when
     * the collection has no selected sprite.
     */
    val selection: List<SpriteSlotEntry> = emptyList(),
)

/** A native anvil rename-field binding. */
@Serializable
public data class AnvilInputEntry(
    /** Input slot seeded to make the vanilla field editable. */
    val slot: SlotRefEntry,
    /** Initial field contents. */
    val initial: String = "",
    /** Optional item model used for the seed item. */
    @SerialName("item_model") val itemModel: String? = null,
)

/** Manifest tooltip text as MiniMessage templates; the runtime parses it into a `Tooltip`. */
@Serializable
public data class TooltipEntry(
    /** Tooltip title/name template. */
    val title: String,
    /** Additional lore line templates. */
    val lines: List<String> = emptyList(),
)
