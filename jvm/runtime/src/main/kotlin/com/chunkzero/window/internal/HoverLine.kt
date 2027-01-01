package com.chunkzero.window.internal

import com.chunkzero.window.internal.HoverFonts.Companion.space
import net.kyori.adventure.key.Key
import net.kyori.adventure.text.Component
import net.kyori.adventure.text.TextComponent
import net.kyori.adventure.text.format.ShadowColor
import net.kyori.adventure.text.format.Style
import net.kyori.adventure.text.format.TextColor
import net.kyori.adventure.text.format.TextDecoration

/**
 * Builds what a hover draws, which leads the title of its tooltip and takes no space in it.
 *
 * The client draws each glyph twice. The pack's core text shader hides the text copy and moves the shadow copy to its
 * place over the window, which it reads from the shadow color and either the glyph's texture, for art, or its distance
 * from the start of the title, for text.
 */
internal class HoverLine(
    private val fonts: HoverFonts,
    /** The pack's main font, which holds the art. */
    private val artFont: Key,
    /** Whether the hover is a dialog's, whose text the shader places from the middle of the canvas. */
    dialog: Boolean,
) {
    private val textStart = X_SCALE * ((if (dialog) DIALOG_X else CONTAINER_X) + X_OFFSET)
    private val parts = ArrayList<Component>()
    private val run = StringBuilder()
    private var runFont = fonts.default
    private var runShadow = ShadowColor.none()
    private var cursor = 0

    /** Draws the leftmost [columns] columns of [art], or all with `null`, multiplied by [color]. */
    fun art(
        art: String,
        color: TextColor,
        columns: Int? = null,
    ) {
        if (art.isEmpty() || columns == 0) return
        // The text shader never takes a glyph here for text, so without it art is off the screen.
        move(ART_X)
        val alpha = columns?.coerceIn(1, ALL_COLUMNS - 1) ?: ALL_COLUMNS
        style(artFont, ShadowColor.shadowColor(color.red(), color.green(), color.blue(), alpha))
        run.append(art)
    }

    /** Draws character [codePoint] of [font] with its top-left [x] and [y] px from the middle of the window. */
    fun char(
        font: Key,
        codePoint: Int,
        glyph: HoverGlyph,
        color: Int,
        x: Int,
        y: Int,
    ) {
        val top = (if (glyph.cell == TALL_CELL) y - TALL_OFFSET else y) + Y_OFFSET
        if (x + X_OFFSET !in 0 until X_COUNT || top !in 0 until 2 * Y_OFFSET) return
        val red = color shr 18 and 63
        val green = color shr 10 and 63
        val blue = color shr 2 and 63
        style(
            font,
            ShadowColor.shadowColor(
                (top and 63 shl 2) or (red shr 4),
                (red and 15 shl 4) or (green shr 2),
                (green and 3 shl 6) or blue,
                128 or (glyph.cell shl 3) or (top shr 6),
            ),
        )
        val at = textStart + X_SCALE * x
        run.space(at - cursor)
        run.appendCodePoint(codePoint)
        cursor = at + glyph.advance
    }

    /** The drawn glyphs, returning the cursor to the start. */
    fun build(): Component {
        move(0)
        flush()
        return parts.singleOrNull() ?: Component.text().append(parts).build()
    }

    private fun move(x: Int) {
        if (x == cursor) return
        // The main font lacks the hover spacers.
        if (runFont == artFont) style(fonts.box, ShadowColor.none())
        run.space(x - cursor)
        cursor = x
    }

    private fun style(
        font: Key,
        shadow: ShadowColor,
    ) {
        if (font == runFont && shadow == runShadow) return
        flush()
        runFont = font
        runShadow = shadow
    }

    private fun flush() {
        if (run.isEmpty()) return
        parts += hoverText(run.toString(), runFont, runShadow)
        run.clear()
    }

    private companion object {
        const val X_SCALE = 4096
        const val X_COUNT = 1024
        const val X_OFFSET = 512

        /** Where the [X_COUNT] places of text start, which tell the shader what they count from. */
        const val CONTAINER_X = 1024
        const val DIALOG_X = 3072
        const val Y_OFFSET = 256
        const val ART_X = 1 shl 23
        const val ALL_COLUMNS = 254

        /** The cell of accented vanilla characters, which start [TALL_OFFSET] px above the others. */
        const val TALL_CELL = 1
        const val TALL_OFFSET = 3
    }
}

/** [text] in [font] and [shadow], free of the style an item name or the authored tooltip would pass on. */
internal fun hoverText(
    text: String,
    font: Key,
    shadow: ShadowColor,
    color: TextColor? = null,
): TextComponent =
    Component.text(
        text,
        Style
            .style()
            .font(font)
            .shadowColor(shadow)
            .color(color)
            .decorations(DECORATIONS, false)
            .build(),
    )

private val DECORATIONS = TextDecoration.entries.toSet()
