package com.chunkzero.window.manifest

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

/**
 * Compiled Window pack definition (schema v10).
 *
 * The rpp plugin generates Kotlin that instantiates these DTOs directly. JSON parsing remains for
 * older tools and tests; pass a parsed manifest to `WindowDefinition` or `HudDefinition`.
 *
 * All coordinates are GUI-space pixels (origin = container GUI top-left).
 */
@Serializable
public data class WindowManifest(
    /** Schema version. Only [VERSION] is accepted by [parse]. */
    val version: Int,
    /** Resource-pack namespace (default `"window"`). */
    val namespace: String,
    /** Font id of the main (static + spacer) font, e.g. `"window:ui"`. */
    val font: String,
    /**
     * Spacer table: codepoint (integer) -> horizontal advance in pixels. Values are ±1, ±2, ±4 …
     * ±1024. Consumers compose arbitrary offsets greedily from these; never hardcode the table.
     */
    val spacers: Map<Int, Int>,
    /**
     * Vanilla default-font advance widths (pixels per character, including the 1px inter-glyph
     * gap). JSON keys are single-character strings. Applies to every shifted label font too.
     */
    @SerialName("text_advances") val textAdvances: Map<String, Int>,
    /**
     * Vanilla default-font visible glyph widths (pixels per character, excluding the inter-glyph
     * gap). JSON keys are single-character strings. Applies to every shifted label font too.
     */
    @SerialName("text_glyph_widths") val textGlyphWidths: Map<String, Int> = emptyMap(),
    /**
     * Font metrics keyed by font id. New manifests include entries for generated shifted Window
     * fonts plus `minecraft:default`; older manifests fall back to [textAdvances].
     */
    @SerialName("font_metrics") val fontMetrics: Map<String, FontMetricsEntry> = emptyMap(),
    /** Runtime sprite catalog keyed by sprite id. */
    val sprites: Map<String, SpriteEntry> = emptyMap(),
    /** Window definitions keyed by window name. */
    val windows: Map<String, WindowEntry>,
    /** HUD definitions keyed by HUD name. */
    val huds: Map<String, HudEntry> = emptyMap(),
    /** Full-screen window definitions keyed by name. */
    val fullscreens: Map<String, FullscreenEntry> = emptyMap(),
    /** The full-screen canvas contract; present exactly when [fullscreens] is not empty. */
    @SerialName("fullscreen_canvas") val fullscreenCanvas: FullscreenCanvasEntry? = null,
    /** The fonts of region hovers; present exactly when the pack has the hover core shader. */
    @SerialName("hover_fonts") val hoverFonts: HoverFontsEntry? = null,
) {
    public companion object {
        /** The schema version this runtime reads. */
        public const val VERSION: Int = 10

        private val json =
            Json {
                ignoreUnknownKeys = true
                isLenient = false
            }

        /**
         * Parses a legacy JSON definition document.
         *
         * Unknown keys are ignored (forward compatibility). A definition whose [version] is not [VERSION]
         * is rejected with an [IllegalArgumentException].
         */
        public fun parse(json: String): WindowManifest {
            val manifest = this.json.decodeFromString<WindowManifest>(json)
            require(manifest.version == VERSION) {
                "Unsupported Window definition version ${manifest.version}; this runtime only " +
                    "supports version $VERSION"
            }
            return manifest
        }
    }
}

/** Per-font advance and visible-glyph metrics used by runtime alignment. */
@Serializable
public data class FontMetricsEntry(
    /** Cursor advance widths (pixels per character, including the inter-glyph gap). */
    val advances: Map<String, Int>,
    /** Visible glyph widths (pixels per character, excluding the inter-glyph gap). */
    @SerialName("glyph_widths") val glyphWidths: Map<String, Int> = emptyMap(),
    /** Extra cursor advance added per character when bold is active. */
    @SerialName("bold_advance") val boldAdvance: Int = 0,
)

/**
 * The fonts hovers are built with. Each also holds the spacers U+F800 + `i` of `2^i` px and U+F820 + `i` of `-2^i` px,
 * for `i` up to 23, and U+F840 + `w` of `4095 * w` px, for `w` from 1 to 32.
 */
@Serializable
public data class HoverFontsEntry(
    /**
     * The font drawing a copy of the tooltip box, one line of the tooltip at a time. From U+E000 it holds 9 glyphs
     * for each of the background and then the frame of the box around a tooltip's only line, its first line, a line
     * between, and its last line: the left edge, the right edge, and middles of `2^n` px up to 64.
     */
    @SerialName("box_font") val boxFont: String,
    /** The widths of the left and right edges. They start 12 px outside of the text, like the client's tooltip sprites. */
    @SerialName("box_edges") val boxEdges: List<Int>,
    /** Whether the frame is vanilla's, drawn in white to be colored line by line. Otherwise it has its own colors. */
    @SerialName("box_tinted") val boxTinted: Boolean,
    /** The advance of each glyph of [boxFont] that draws anything. */
    @SerialName("box_advances") val boxAdvances: Map<String, Int>,
    /**
     * The glyphs of each hover text font, by font id. A font draws characters it does not list as
     * `{namespace}:hover/default` does, which lists those of `minecraft:default`.
     */
    val fonts: Map<String, List<HoverGlyphsEntry>>,
)

/** Characters of a hover text font drawn from glyph cells of one size with one advance. */
@Serializable
public data class HoverGlyphsEntry(
    /** The index of the cell size in the text shader. Cells of size 1 start 3 px above the text line. */
    val cell: Int,
    /** Cursor advance, including the inter-glyph gap. */
    val advance: Int,
    /** The characters. */
    val chars: String = "",
    /** Inclusive codepoint ranges `[first, last]` of further characters. */
    val ranges: List<List<Int>> = emptyList(),
)
