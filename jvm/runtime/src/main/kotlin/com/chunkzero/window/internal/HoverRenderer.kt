package com.chunkzero.window.internal

import com.chunkzero.window.Tooltip
import com.chunkzero.window.WindowDefinition
import com.chunkzero.window.host.ItemTooltip
import com.chunkzero.window.host.WindowItem
import com.chunkzero.window.internal.HoverFonts.Companion.space
import com.chunkzero.window.manifest.LayerKind
import com.chunkzero.window.manifest.SlotEntry
import net.kyori.adventure.key.Key
import net.kyori.adventure.text.Component
import net.kyori.adventure.text.TextComponent
import net.kyori.adventure.text.format.NamedTextColor
import net.kyori.adventure.text.format.ShadowColor
import net.kyori.adventure.text.format.Style
import net.kyori.adventure.text.format.TextColor
import net.kyori.adventure.translation.GlobalTranslator
import org.slf4j.LoggerFactory
import java.util.Locale
import java.util.concurrent.ConcurrentHashMap

/**
 * Builds the tooltips of a window's regions that draw something while hovered, and of the items on them in a dialog.
 *
 * The hover leads the title of the item's tooltip, so the client draws it exactly while the item is hovered, and the
 * pack's core text shader moves it over the window. It is drawn above the tooltip's box, so a copy of the box follows it
 * in every line, under the line's text.
 */
internal class HoverRenderer(
    private val definition: WindowDefinition,
) {
    private val entry = definition.entry
    private val manifest = definition.manifest
    private val artFont = Key.key(manifest.font)
    private val fonts = HoverFonts(manifest)
    private val measuring = FontRegistry.fromManifest(manifest)
    private val centerX = entry.surface.size[0] / 2
    private val centerY = entry.surface.size[1] / 2

    /** The pack's tooltip style with transparent sprites. */
    private val hiddenStyle = Key.key(manifest.namespace, "hover")

    private val warned: MutableSet<String> = ConcurrentHashMap.newKeySet()

    /**
     * Region [name]'s hitbox with [model], drawing the hover's layers as [state] and [text] say; without a [tooltip] it
     * shows no tooltip box. Text is translated to [locale], since the server has to know how wide it is. If the tooltip
     * holds text it cannot translate, the hover draws only its art.
     */
    fun hitbox(
        name: String,
        model: Key,
        tooltip: Tooltip?,
        locale: Locale,
        state: WindowBindings<*>,
        text: (slot: String) -> Component?,
    ): WindowItem.Hitbox {
        val lines = tooltip?.lines(locale).orEmpty()
        val width = width(lines)
        if (width == null) warnOnce("region '$name'", "its tooltip")
        val lead = lead(name, locale, state, if (width == null) { _ -> null } else text)
        if (tooltip == null) return WindowItem.Hitbox(model, Tooltip(lead), hiddenStyle)
        return WindowItem.Hitbox(model, tooltip(lead, lines, width))
    }

    /**
     * The [tooltip] of an item on region [name], with the region's hover. The box is only copied when the server knows
     * all of the tooltip, and otherwise the hover shows through it.
     */
    fun itemTooltip(
        name: String,
        tooltip: ItemTooltip,
        locale: Locale,
        state: WindowBindings<*>,
        text: (slot: String) -> Component?,
    ): ItemTooltip {
        val lead = lead(name, locale, state, text)
        val own = tooltip.text ?: return tooltip.copy(text = Tooltip(lead), style = hiddenStyle)
        val lines = own.lines(locale)
        val width = if (tooltip.hasMore || tooltip.style != null) null else width(lines)
        return tooltip.copy(text = tooltip(lead, lines, width))
    }

    private fun Tooltip.lines(locale: Locale): List<Component> =
        (listOf(title) + lines).map { GlobalTranslator.render(it, locale) }

    /** What region [name] draws while hovered. */
    private fun lead(
        name: String,
        locale: Locale,
        state: WindowBindings<*>,
        text: (slot: String) -> Component?,
    ): Component {
        val hover = entry.regions.getValue(name).hover!!
        val line = HoverLine(fonts, artFont, dialog = entry.surface.kind == "dialog")
        line.art(hover.text, NamedTextColor.WHITE)
        for (layer in hover.layers) {
            when (layer.kind) {
                LayerKind.SLOT -> {
                    if (!state.switches.slotActive(layer.name)) continue
                    val content = text(layer.name) ?: continue
                    slot(line, layer.name, GlobalTranslator.render(content, locale), state.tints)
                }

                LayerKind.SWITCH -> {
                    state.switches.activeCase(layer.name)?.let { line.art(it.static, NamedTextColor.WHITE) }
                }

                LayerKind.ART -> {
                    if (!state.switches.artActive(layer.name)) continue
                    val art = entry.art.getValue(layer.name)
                    val color = entry.tints.tintColor(art.tint, state.tints.value(art.tint)) ?: NamedTextColor.WHITE
                    val columns = state.bars.columns(art.bar)?.takeIf { it < art.bar!!.width }
                    line.art(art.static, color, columns)
                }

                LayerKind.SPRITE_SLOT, LayerKind.COLLECTION -> {
                    error("The hover of region '$name' lists ${layer.kind} '${layer.name}', which it cannot draw")
                }
            }
        }
        return line.build()
    }

    /** A tooltip of [lines] after [lead], with a copy of its box when its [width] is known. */
    private fun tooltip(
        lead: Component,
        lines: List<Component>,
        width: Int?,
    ): Tooltip {
        val drawn =
            lines.mapIndexed { index, text ->
                val before = listOfNotNull(lead.takeIf { index == 0 }, width?.let { box(index, lines.size, it) })
                if (before.isEmpty()) text else Component.text().append(before + text).build()
            }
        return Tooltip(drawn.first(), drawn.drop(1))
    }

    /** The width of the widest of [lines], or `null` when one has text of unknown width. */
    private fun width(lines: List<Component>): Int? {
        if (!lines.all(::isMeasurable)) return null
        return lines.maxOfOrNull { measuring.measure(it, VANILLA_FONT).advance } ?: 0
    }

    /** Whether the server knows how [component] is drawn. */
    private fun isMeasurable(
        component: Component,
        parent: Key = Key.key(VANILLA_FONT),
    ): Boolean {
        if (component !is TextComponent) return false
        val font = component.font() ?: parent
        if (!measuring.hasMetrics(font)) return false
        val metrics = measuring.metricsFor(font)
        var known = true
        forEachRenderedCodePoint(component.content(), false) { codePoint, _, _, _ ->
            if (!metrics.hasAdvance(codePoint)) known = false
        }
        return known && component.children().all { isMeasurable(it, font) }
    }

    /** Draws [content] in text slot [name], leaving it out when the server cannot tell how it is drawn. */
    private fun slot(
        line: HoverLine,
        name: String,
        content: Component,
        tints: Tints,
    ) {
        val slot = entry.slots.getValue(name)
        if (!content.isText()) {
            warnOnce("slot '$name'", "it")
            return
        }
        val color = entry.tints.tintColor(slot.tint, tints.value(slot.tint)) ?: requireColor(slot.color)
        for (row in measuring.slotLines(slot, content, slotStyle(slot, color))) row(line, slot, row)
    }

    private fun row(
        line: HoverLine,
        slot: SlotEntry,
        row: SlotLine,
    ) {
        val left =
            measuring.originFor(slot.align, slot.x, slot.width, measuring.measure(row.component, row.font).visual)
        val chars = ArrayList<Char>()
        var x = left - centerX

        fun visit(
            component: Component,
            parent: Style,
        ) {
            val style = component.style().merge(parent, Style.Merge.Strategy.IF_ABSENT_ON_TARGET)
            val font = fonts.textFont(style.font())
            val baseColor = style.color()?.value() ?: 0xFFFFFF
            val shadow = (style.shadowColor()?.alpha() ?: 0) != 0
            val text = (component as TextComponent).content()
            forEachRenderedCodePoint(text, style.isBold()) { codePoint, bold, _, legacy ->
                val color = legacy?.value() ?: baseColor
                val glyph = fonts.glyph(font, codePoint)
                if (glyph != null) {
                    chars += Char(font, codePoint, glyph, color, shadow, x)
                    // Bold text is drawn twice, 1 px apart.
                    if (bold) chars += Char(font, codePoint, glyph, color, shadow, x + 1)
                }
                val advance = fonts.advance(font, codePoint) ?: FontMetrics.DEFAULT_ADVANCE
                x += if (bold) advance + 1 else advance
            }
            for (child in component.children()) visit(child, style)
        }
        visit(row.component, Style.empty())
        val y = row.y - centerY
        for (char in chars) {
            // Vanilla's shadow is a quarter as bright as its text.
            if (char.shadow) char.draw(line, char.color shr 2 and 0x3F3F3F, y, 1)
        }
        for (char in chars) char.draw(line, char.color, y, 0)
    }

    private class Char(
        val font: Key,
        val codePoint: Int,
        val glyph: HoverGlyph,
        val color: Int,
        val shadow: Boolean,
        val x: Int,
    ) {
        fun draw(
            line: HoverLine,
            color: Int,
            y: Int,
            offset: Int,
        ) = line.char(font, codePoint, glyph, color, x + offset, y + offset)
    }

    /** The tooltip box around line [index] of [count] lines of [width] px, leaving the cursor where it was. */
    private fun box(
        index: Int,
        count: Int,
        width: Int,
    ): Component {
        val row =
            when {
                count == 1 -> BOX_SINGLE
                index == 0 -> BOX_FIRST
                index < count - 1 -> BOX_MIDDLE
                else -> BOX_LAST
            }
        val progress = if (count == 1) 0.5f else index.toFloat() / (count - 1)
        val background = boxLayer(row * 2, width)
        val frame = boxLayer(row * 2 + 1, width)
        val frameColor =
            if (fonts.boxTinted) TextColor.lerp(progress, FRAME_TOP, FRAME_BOTTOM) else NamedTextColor.WHITE
        return Component
            .text()
            .append(
                hoverText(background, fonts.box, ShadowColor.none(), NamedTextColor.WHITE),
                hoverText(frame, fonts.box, ShadowColor.none(), frameColor),
            ).build()
    }

    private fun boxLayer(
        layer: Int,
        width: Int,
    ): String {
        val first = BOX_GLYPHS + layer * BOX_COLUMNS
        val text = StringBuilder()
        var cursor = 0
        val (leftEdge, rightEdge) = fonts.boxEdges

        fun piece(
            column: Int,
            x: Int,
        ) {
            val glyph = (first + column).toChar().toString()
            fonts.boxAdvances[glyph]?.let { advance ->
                text.space(x - cursor)
                text.append(glyph)
                cursor = x + advance
            }
        }
        piece(0, -BOX_OUTSET)
        var x = leftEdge - BOX_OUTSET
        val end = width + BOX_OUTSET - rightEdge
        while (x < end) {
            val bit = minOf(BOX_MAX_BIT, 31 - (end - x).countLeadingZeroBits())
            piece(2 + bit, x)
            x += 1 shl bit
        }
        piece(1, end)
        text.space(-cursor)
        return text.toString()
    }

    private fun warnOnce(
        where: String,
        what: String,
    ) {
        if (warned.add(where)) {
            LOGGER.warn(
                "The hover of {} in window '{}' leaves out text, because {} holds text only the client knows. " +
                    "Add its translations to GlobalTranslator, for example with LanguageFiles",
                where,
                definition.name,
                what,
            )
        }
    }

    private companion object {
        val LOGGER = LoggerFactory.getLogger(HoverRenderer::class.java)
        const val VANILLA_FONT = "minecraft:default"

        const val BOX_GLYPHS = 0xE000
        const val BOX_COLUMNS = 9

        /** How far the box's sprites reach past the text. */
        const val BOX_OUTSET = 12
        const val BOX_MAX_BIT = 6
        const val BOX_SINGLE = 0
        const val BOX_FIRST = 1
        const val BOX_MIDDLE = 2
        const val BOX_LAST = 3
        val FRAME_TOP = TextColor.color(0x5000FF)
        val FRAME_BOTTOM = TextColor.color(0x28007F)
    }
}

private fun Component.isText(): Boolean = this is TextComponent && children().all { it.isText() }
