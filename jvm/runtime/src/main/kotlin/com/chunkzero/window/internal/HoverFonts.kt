package com.chunkzero.window.internal

import com.chunkzero.window.manifest.HoverFontsEntry
import com.chunkzero.window.manifest.HoverGlyphsEntry
import com.chunkzero.window.manifest.WindowManifest
import net.kyori.adventure.key.Key

/** The size and advance of one character of a hover font. */
internal class HoverGlyph(
    /** The index of its cell size in the pack's text shader. */
    val cell: Int,
    val advance: Int,
)

/** What a pack's hover fonts hold: their characters, the tooltip box, and spacers. */
internal class HoverFonts(
    manifest: WindowManifest,
) {
    private val entry: HoverFontsEntry =
        requireNotNull(manifest.hoverFonts) { "A region has a hover, but the manifest has no hover fonts" }
    private val glyphs: Map<String, GlyphTable> = entry.fonts.mapValues { (_, groups) -> GlyphTable(groups) }

    /** The font of vanilla characters, which other fonts fall back to. */
    val default: Key = Key.key(manifest.namespace, "hover/default")

    /** The font of the tooltip box. */
    val box: Key = Key.key(entry.boxFont)

    /** The advance of each glyph of [box] that draws anything. */
    val boxAdvances: Map<String, Int> = entry.boxAdvances

    /** The widths of the left and right edges of the tooltip box. */
    val boxEdges: Pair<Int, Int> = entry.boxEdges.let { (left, right) -> left to right }

    /** Whether the frame of the tooltip box takes vanilla's colors. */
    val boxTinted: Boolean = entry.boxTinted

    /** The hover font that draws text authored in [font]: itself, or [default]. */
    fun textFont(font: Key?): Key = if (font != null && font.asString() in glyphs) font else default

    /** Character [codePoint] of hover font [font], or `null` when its size is unknown. */
    fun glyph(
        font: Key,
        codePoint: Int,
    ): HoverGlyph? = glyphs[font.asString()]?.get(codePoint) ?: glyphs.getValue(default.asString())[codePoint]

    /** The advance of [codePoint] in [font], including characters that draw nothing; `null` when unknown. */
    fun advance(
        font: Key,
        codePoint: Int,
    ): Int? =
        when (codePoint) {
            ' '.code -> SPACE_ADVANCE
            ZERO_WIDTH_NON_JOINER -> 0
            else -> glyph(font, codePoint)?.advance
        }

    private class GlyphTable(
        groups: List<HoverGlyphsEntry>,
    ) {
        private val chars = HashMap<Int, HoverGlyph>()
        private val ranges = ArrayList<Pair<IntRange, HoverGlyph>>()

        init {
            for (group in groups) {
                val glyph = HoverGlyph(group.cell, group.advance)
                group.chars.codePoints().forEach { chars[it] = glyph }
                for ((first, last) in group.ranges) ranges += first..last to glyph
            }
        }

        operator fun get(codePoint: Int): HoverGlyph? =
            chars[codePoint] ?: ranges.firstOrNull { codePoint in it.first }?.second
    }

    companion object {
        const val SPACE_ADVANCE = 4
        private const val ZERO_WIDTH_NON_JOINER = 0x200C

        private const val FORWARD = 0xF800
        private const val BACK = 0xF820
        private const val STEP = 0xF840
        private const val STEP_SIZE = 4095
        private const val MAX_STEP = 32

        /** Appends the spacers of any hover font that move the cursor by [dx], which is less than 2^24 either way. */
        fun StringBuilder.space(dx: Int) {
            if (dx > 0 && dx % STEP_SIZE == 0 && dx / STEP_SIZE <= MAX_STEP) {
                append((STEP + dx / STEP_SIZE).toChar())
                return
            }
            val base = if (dx < 0) BACK else FORWARD
            var left = kotlin.math.abs(dx)
            while (left > 0) {
                val bit = 31 - left.countLeadingZeroBits()
                append((base + bit).toChar())
                left -= 1 shl bit
            }
        }
    }
}
