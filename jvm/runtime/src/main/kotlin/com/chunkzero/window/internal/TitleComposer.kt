package com.chunkzero.window.internal

import com.chunkzero.window.diagnostics.RenderBounds
import com.chunkzero.window.diagnostics.RenderLayerKind
import com.chunkzero.window.diagnostics.RenderLayerTrace
import com.chunkzero.window.diagnostics.RenderStyleTrace
import com.chunkzero.window.manifest.ArtEntry
import com.chunkzero.window.manifest.DialogCountEntry
import com.chunkzero.window.manifest.SlotEntry
import com.chunkzero.window.manifest.SpriteSlotEntry
import com.chunkzero.window.manifest.WindowEntry
import com.chunkzero.window.manifest.WindowManifest
import net.kyori.adventure.text.Component
import net.kyori.adventure.text.format.NamedTextColor
import net.kyori.adventure.text.format.ShadowColor
import net.kyori.adventure.text.format.TextColor

/**
 * Composes a window title [Component] from the baked static chrome plus per-slot net-zero segments; the footer of a
 * dialog is composed the same way from its own static chrome and origin.
 *
 * The static string is sent verbatim in the manifest's main [WindowManifest.font]; it already
 * begins and ends at the origin (net-zero). Each slot fill is bracketed by spacers so the
 * cursor returns to the origin afterwards, letting segments compose in any order. Slot text
 * uses the slot's shifted font and color as fallbacks. Runtime-supplied Adventure component styling
 * is preserved, and width is measured from each text run's effective font/bold state.
 */
internal class TitleComposer(
    manifest: WindowManifest,
    private val window: WindowEntry,
    private val static: String = window.static,
    val originX: Int = window.surface.titleOrigin[0],
) {
    private val font: String = manifest.font
    private val sprites = manifest.sprites
    private val spacers = Spacers(manifest.spacers)
    private val fonts = FontRegistry.fromManifest(manifest)
    private val spacerStyle = baseStyle(font, NamedTextColor.WHITE)

    /** The static-chrome component (font applied), with no slot segments. */
    val staticComponent: Component = Component.text(static).style(spacerStyle)

    /**
     * Renders a single slot's net-zero segment, or `null` if [content] is empty.
     *
     * The segment is `spacer(xStart − originX)` + styled text + `spacer(−(dx + advanceWidth))`,
     * where `xStart` depends on the slot's alignment and the visible plain-text width of [content].
     * A multi-line slot chains its lines with spacers between them. A slot with a tint takes the color of
     * its palette entry [tint].
     */
    fun renderSlot(
        semanticId: String,
        slot: SlotEntry,
        content: Component,
        tint: String? = null,
    ): RenderedSegment? {
        val color = window.tints.tintColor(slot.tint, tint) ?: requireColor(slot.color)
        val lines = fonts.slotLines(slot, content, slotStyle(slot, color))
        val placed = fonts.placeLines(slot, lines, ::spacer) ?: return null
        val dx = placed.start - originX
        return RenderedSegment(
            component = netZeroSegment(dx, placed.end - placed.start, placed.component),
            trace =
                textSlotTrace(
                    semanticId = semanticId,
                    kind = RenderLayerKind.TEXT_SLOT,
                    slot = slot,
                    styled = lines.first().component,
                    colorHex = color.hex(),
                    placed = placed,
                    cursor = originX,
                ),
        )
    }

    /** [value] shortened with an ellipsis so that it, followed by [suffix], fits [slot]; followed by [suffix]. */
    fun fit(
        slot: SlotEntry,
        value: Component,
        suffix: Component,
    ): Component = fonts.fitText(value, suffix, slotStyle(slot, requireColor(slot.color)), slot.width)

    /**
     * Renders a runtime sprite's net-zero segment, or `null` when [spriteName] is null. A slot with a tint
     * multiplies the sprite by the color of its palette entry [tint].
     */
    fun renderSprite(
        semanticId: String,
        slot: SpriteSlotEntry,
        spriteName: String?,
        tint: String? = null,
    ): RenderedSegment? {
        if (spriteName == null) return null
        val sprite =
            sprites[spriteName]
                ?: throw IllegalArgumentException(
                    "Unknown Window sprite '$spriteName'; known sprites: ${sprites.keys.sorted()}",
                )
        require(slot.only.isEmpty() || spriteName in slot.only) {
            "Window sprite slot '$semanticId' only accepts ${slot.only}, not '$spriteName'"
        }

        val xStart = fonts.originFor(slot.align, slot.x, slot.width, sprite.glyphWidth)
        val glyphStart = xStart - sprite.xOffset
        val color = window.tints.tintColor(slot.tint, tint) ?: NamedTextColor.WHITE
        val glyph = Component.text(sprite.glyph).style(baseStyle(slot.font, color))
        return RenderedSegment(
            component = netZeroSegment(glyphStart - originX, sprite.advance, glyph),
            trace =
                RenderLayerTrace(
                    semanticId = semanticId,
                    kind = RenderLayerKind.SPRITE_SLOT,
                    content = sprite.glyph,
                    font = slot.font,
                    style = RenderStyleTrace(color = color.hex(), shadow = false),
                    expectedBounds = RenderBounds(xStart, slot.y, sprite.glyphWidth, sprite.height),
                    cursorStart = originX,
                    contentCursorStart = glyphStart,
                    contentCursorEnd = glyphStart + sprite.advance,
                    cursorEnd = originX,
                    advance = sprite.advance,
                    visualWidth = sprite.glyphWidth,
                    netCursorDelta = 0,
                    spriteId = spriteName,
                    glyph = sprite.glyph,
                ),
        )
    }

    /** Renders baked net-zero art, such as a switch case's, in the main font. */
    fun renderStatic(
        semanticId: String,
        static: String,
    ): RenderedSegment = RenderedSegment(Component.text(static).style(spacerStyle), staticTrace(semanticId, static))

    /**
     * Renders art layer [art], multiplied by the color of its tint's palette entry [tint]. A bar's fill is drawn up
     * to [columns].
     */
    fun renderArt(
        semanticId: String,
        art: ArtEntry,
        tint: String?,
        columns: Int? = null,
    ): RenderedSegment {
        val color = window.tints.tintColor(art.tint, tint) ?: NamedTextColor.WHITE
        val static = art.bar?.let { it.compose(columns ?: it.width, spacers) } ?: art.static
        return RenderedSegment(
            Component.text(static).style(baseStyle(font, color)),
            staticTrace(semanticId, static, color),
        )
    }

    /** Composes the full title: the static component followed by each net-zero [segments] entry in order. */
    fun compose(
        windowName: String,
        segments: List<RenderedSegment>,
    ): ComposedRender {
        val title = staticComponent.appendAll(segments.map { it.component })
        val staticTrace = staticTrace("window/$windowName/static", static)
        return ComposedRender(title, listOf(staticTrace) + segments.map { it.trace })
    }

    /** The count of a dialog's stack, as in a slot: white digits with a shadow, ending at the count's right edge. */
    fun renderCount(
        count: DialogCountEntry,
        amount: Int,
    ): Component {
        val digits = Component.text(amount).style(baseStyle(count.font, NamedTextColor.WHITE).shadowColor(COUNT_SHADOW))
        val advance = fonts.measure(digits, count.font).advance
        return netZeroSegment(count.right - advance, advance, digits)
    }

    /** [parts], the spacers and glyphs among them in the main font, followed by [end]. */
    fun spaced(
        parts: List<Component>,
        end: String,
    ): Component = Component.text("", spacerStyle).appendAll(parts + Component.text(end, spacerStyle))

    private fun staticTrace(
        semanticId: String,
        content: String,
        color: TextColor = NamedTextColor.WHITE,
    ): RenderLayerTrace {
        val surfaceSize = window.surface.size
        return RenderLayerTrace(
            semanticId = semanticId,
            kind = RenderLayerKind.STATIC_CHROME,
            content = content,
            font = font,
            style = RenderStyleTrace(color = color.hex(), shadow = false),
            expectedBounds = RenderBounds(0, 0, surfaceSize[0], surfaceSize[1]),
            cursorStart = originX,
            contentCursorStart = originX,
            contentCursorEnd = originX,
            cursorEnd = originX,
            advance = 0,
            visualWidth = surfaceSize[0],
            netCursorDelta = 0,
        )
    }

    private fun spacer(offset: Int): Component? =
        spacers.compose(offset).takeIf { it.isNotEmpty() }?.let { Component.text(it).style(spacerStyle) }

    private fun netZeroSegment(
        dx: Int,
        advance: Int,
        content: Component,
    ): Component {
        val lead = spacers.compose(dx)
        val trail = spacers.compose(-(dx + advance))
        var segment = Component.empty()
        if (lead.isNotEmpty()) segment = segment.append(Component.text(lead).style(spacerStyle))
        segment = segment.append(content)
        if (trail.isNotEmpty()) segment = segment.append(Component.text(trail).style(spacerStyle))
        return segment
    }

    private companion object {
        /** The shadow the client gives the counts in its slots. */
        val COUNT_SHADOW: ShadowColor = ShadowColor.shadowColor(0x3f, 0x3f, 0x3f, 0xff)
    }
}
