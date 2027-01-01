package com.chunkzero.window.manifest

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/**
 * A single window: its surface, baked chrome, and primitives: text and sprite slots, inventory
 * regions, items, collections, inputs, and switches whose cases hold any of these.
 */
@Serializable
public data class WindowEntry(
    /** Surface (container) metadata. */
    val surface: SurfaceEntry,
    /**
     * Net-zero baked chrome string, sent verbatim in [WindowManifest.font] before every layer.
     */
    @SerialName("static") val static: String,
    /** Dynamic text slots, including static labels (which carry [SlotEntry.text]). */
    val slots: Map<String, SlotEntry> = emptyMap(),
    /** Runtime sprite regions keyed by name. */
    @SerialName("sprite_slots") val spriteSlots: Map<String, SpriteSlotEntry> = emptyMap(),
    /** Inventory regions keyed by name. */
    val regions: Map<String, RegionEntry> = emptyMap(),
    /** Dynamic inventory item regions keyed by name. */
    val items: Map<String, ItemEntry> = emptyMap(),
    /** Dynamic repeated inventory item regions keyed by name. */
    val collections: Map<String, CollectionEntry> = emptyMap(),
    /** Native anvil rename-field bindings keyed by name. */
    val inputs: Map<String, AnvilInputEntry> = emptyMap(),
    /** Runtime-selected cases keyed by switch key. */
    val switches: Map<String, SwitchEntry> = emptyMap(),
    /** Art layers keyed by name: art drawn as its own glyph at its place in [layers]. */
    val art: Map<String, ArtEntry> = emptyMap(),
    /** Tint palettes keyed by tint id: each palette entry's name and `#rrggbb` color. */
    val tints: Map<String, Map<String, String>> = emptyMap(),
    /**
     * Every slot, sprite slot, switch, collection with a selected sprite, and art layer outside the hovers of
     * [regions], once each, in authored tree order: the order runtime layers compose above [static].
     */
    val layers: List<LayerEntry> = emptyList(),
)

/** Art drawn as its own glyphs: tinted art, the untinted art authored over it, or the fill of a bar. */
@Serializable
public data class ArtEntry(
    /**
     * Net-zero baked art in [WindowManifest.font], starting and ending where a switch case's does. A bar's is its
     * whole fill.
     */
    @SerialName("static") val static: String,
    /** Set when the art is the fill of a bar, drawn up to the fraction its binding returns instead of [static]. */
    val bar: BarEntry? = null,
    /** The tint whose current palette color the art is sent in; `null` art is sent white. */
    val tint: String? = null,
    /** In a shader-placed HUD, the marker color to send per palette entry instead of the entry's color. */
    @SerialName("tint_markers") val tintMarkers: Map<String, String> = emptyMap(),
)

/**
 * The fill of a bar: art of which the leftmost columns are drawn, up to a fraction of [width].
 *
 * The fill is cut into clips of 1, 2, 4, … columns, a clip of `2^k` columns starting at each multiple of
 * `2^(k + 1)`. Any column count is one clip per set bit of the count, laid left to right from the largest.
 */
@Serializable
public data class BarEntry(
    /** The name the fraction is bound to. */
    val name: String,
    /** The fill's left edge, in pixels right of the cursor origin that art segments start and end at. */
    val x: Int,
    /** The fill's width in columns: what a fraction of 1 draws. */
    val width: Int,
    /**
     * `levels[k]` holds one glyph of [WindowManifest.font] per clip of `2^k` columns: its character `i` draws the
     * columns from `i shl (k + 1)`, and a space stands for a clip with nothing to draw.
     */
    val levels: List<String>,
    /** The cursor advance of each glyph in [levels]. */
    val advances: Map<String, Int>,
)

/**
 * Cases of which at most one is active: the one whose value the switch's binding returns. A switch
 * listed by a case's [SwitchCaseEntry.switches] is active only while that case is.
 */
@Serializable
public data class SwitchEntry(
    /** Cases in authoring order. */
    val cases: List<SwitchCaseEntry>,
    /** The authored `debug_name` of the switch, for diagnostics. */
    val source: String? = null,
)

/** One case of a [SwitchEntry]; it lists only the entries directly inside it. */
@Serializable
public data class SwitchCaseEntry(
    /** Value the switch binding returns to select this case. */
    val value: String,
    /**
     * Net-zero baked art of this case in [WindowManifest.font], drawn at its switch's position in
     * the layers. Window cases start and end at the title origin; HUD cases at the HUD's left edge.
     */
    @SerialName("static") val static: String = "",
    /** Text slots, including static labels, drawn only while this case is active. */
    val slots: List<String> = emptyList(),
    /** Sprite slots drawn only while this case is active. */
    @SerialName("sprite_slots") val spriteSlots: List<String> = emptyList(),
    /** Inventory regions claimed only while this case is active. */
    val regions: List<String> = emptyList(),
    /** Item regions filled only while this case is active. */
    val items: List<String> = emptyList(),
    /** Collections whose cells are filled and routed only while this case is active. */
    val collections: List<String> = emptyList(),
    /** Nested switches, active only while this case is active. */
    val switches: List<String> = emptyList(),
    /** Art layers drawn only while this case is active. */
    val art: List<String> = emptyList(),
)

/** One runtime layer: an entry composed above the static chrome, in authored tree order. */
@Serializable
public data class LayerEntry(
    /** The kind of entry [name] refers to. */
    val kind: LayerKind,
    /** The entry's key in its map. */
    val name: String,
)

/** What a [LayerEntry] draws. */
@Serializable
public enum class LayerKind {
    /** A text slot or static label. */
    @SerialName("slot")
    SLOT,

    /** A fixed or bound sprite slot. */
    @SerialName("sprite_slot")
    SPRITE_SLOT,

    /** The baked art of a switch's active case. */
    @SerialName("switch")
    SWITCH,

    /** A collection's selected-cell sprite. */
    @SerialName("collection")
    COLLECTION,

    /** An art layer. */
    @SerialName("art")
    ART,
}

/** Surface metadata: the container kind, GUI size, and title cursor origin, and the screen of a dialog. */
@Serializable
public data class SurfaceEntry(
    /** Surface kind discriminator (`"container"` or `"dialog"`). */
    val kind: String,
    /** window-core container kind id, e.g. `"generic_9x6"`, or `"dialog"`. */
    val container: String,
    /** GUI texture size `[width, height]` in pixels. */
    val size: List<Int>,
    /** Where the title cursor starts `[x, y]` in GUI pixels. */
    @SerialName("title_origin") val titleOrigin: List<Int>,
    /** The screen of a dialog; null for a container. */
    val dialog: DialogEntry? = null,
)

/** A dynamic text slot or static label. */
@Serializable
public data class SlotEntry(
    /** Top-left x of the text line in GUI pixels. */
    val x: Int,
    /**
     * Top-left y of the text line in GUI pixels (8px tall). Informational; placement is in [font].
     */
    val y: Int,
    /** Reserved width for alignment/clipping. */
    val width: Int,
    /** Horizontal alignment within [width]. */
    val align: Align,
    /** Shifted font for this slot's y offset, e.g. `"window:y0"`. */
    val font: String,
    /** Default text color (hex, lowercase), e.g. `"#404040"`. */
    val color: String,
    /** Whether the text renders with a drop shadow. */
    val shadow: Boolean,
    /** Whether bold is enabled by default. */
    val bold: Boolean = false,
    /** Whether italic is enabled by default. */
    val italic: Boolean = false,
    /** Whether underline is enabled by default. */
    val underlined: Boolean = false,
    /** Whether strikethrough is enabled by default. */
    val strikethrough: Boolean = false,
    /** Whether obfuscated text is enabled by default. */
    val obfuscated: Boolean = false,
    /** Present ⇒ static label, auto-rendered; absent (`null`) ⇒ dynamic slot, bound at runtime. */
    val text: String? = null,
    /** Optional generated marker color used by generated HUD shaders. */
    @SerialName("shader_marker") val shaderMarker: String? = null,
    /** Optional legacy near-identical marker color used by older generated HUD shaders. */
    @SerialName("shader_color") val shaderColor: String? = null,
    /** The tint whose current palette color replaces [color]. */
    val tint: String? = null,
    /** In a shader-placed HUD, the marker color to send per palette entry of [tint] instead of [shaderMarker]. */
    @SerialName("tint_markers") val tintMarkers: Map<String, String> = emptyMap(),
    /** How content wider than [width] is shortened; `null` leaves it untouched. */
    val overflow: TextOverflow? = null,
    /** The lines content wraps onto; `null` for a single line. */
    val lines: SlotLinesEntry? = null,
    /** The authored `debug_name` this slot comes from, for diagnostics. */
    val source: String? = null,
)

/** How a text slot shortens content wider than its width. */
@Serializable
public enum class TextOverflow {
    /** Truncate and end with an ellipsis. */
    @SerialName("ellipsis")
    ELLIPSIS,
}

/** The lines a multi-line text slot wraps onto, vertically centered in its box. */
@Serializable
public data class SlotLinesEntry(
    /** Maximum number of lines. */
    val count: Int,
    /** Distance between the tops of consecutive lines, in GUI pixels. */
    @SerialName("line_height") val lineHeight: Int,
    /**
     * Shifted fonts by half-line step: `fonts[s]` draws a line whose top is
     * `y + floor(s * lineHeight / 2)`. With `k` lines used, line `j` uses `s = count - k + 2j`.
     */
    val fonts: List<String>,
)

/** One runtime-renderable sprite in the compiled pack. */
@Serializable
public data class SpriteEntry(
    /** Rendered sprite width in GUI pixels. */
    val width: Int,
    /** Rendered sprite height in GUI pixels. */
    val height: Int,
    /** Left transparent padding before visible sprite ink, in GUI pixels. */
    @SerialName("x_offset") val xOffset: Int = 0,
    /** Visible ink width used for visual alignment, in GUI pixels. */
    @SerialName("glyph_width") val glyphWidth: Int = width,
    /** Cursor advance of this bitmap glyph in the generated sprite fonts. */
    val advance: Int = width + 1,
    /** Allocated glyph as a one-character string. */
    val glyph: String,
)

/** A runtime sprite region in a window. */
@Serializable
public data class SpriteSlotEntry(
    /** Top-left x of the reserved sprite region in GUI pixels. */
    val x: Int,
    /** Top-left y of the reserved sprite region in GUI pixels. */
    val y: Int,
    /** Reserved width for alignment. */
    val width: Int,
    /** Reserved height, informational and used by tooling. */
    val height: Int,
    /** Horizontal alignment within [width]. */
    val align: Align,
    /** Generated sprite font for this region's vertical offset. */
    val font: String,
    /** Fixed sprite id: a collection's selected-cell sprite. `null` for sprite slots the view binds. */
    val sprite: String? = null,
    /** Catalog sprites the view may bind to this slot, which its font holds. Empty for any catalog sprite. */
    val only: List<String> = emptyList(),
    /** The tint whose current palette color the sprite is sent in; `null` sprites are sent white. */
    val tint: String? = null,
    /** The authored `debug_name` this sprite slot comes from, for diagnostics. */
    val source: String? = null,
)
