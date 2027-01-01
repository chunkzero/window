package com.chunkzero.window.internal

import com.chunkzero.window.WindowDefinition
import com.chunkzero.window.diagnostics.RenderLayerKind
import com.chunkzero.window.diagnostics.RenderStyleTrace
import com.chunkzero.window.manifest.LayerEntry
import com.chunkzero.window.manifest.LayerKind
import com.chunkzero.window.manifest.SpriteSlotEntry
import com.chunkzero.window.manifest.WindowEntry
import net.kyori.adventure.text.Component

/**
 * The net-zero segments of one window's title and, for a dialog, its header and footer. They compose above the static
 * chrome in the order of the window's layers, leaving out entries of inactive switch cases; a switch layer draws its active
 * case's art.
 */
internal class WindowTitle(
    private val definition: WindowDefinition,
    private val bindings: WindowBindings<*>,
    private val reactivity: Reactivity,
) {
    private val entry = definition.entry
    private val switches = bindings.switches
    private val tints = bindings.tints
    private val bars = bindings.bars
    private val hoverSlots = entry.hoverLayers.names(LayerKind.SLOT)
    private val segments = HashMap<String, RenderedSegment>()
    private var title: ComposedRender? = null
    private var header: ComposedRender? = null
    private var footer: ComposedRender? = null

    /**
     * Composes the current segments of the title; repeated calls return the same render until a segment is written, or
     * [updateCases] or [updateBars] reports a change.
     */
    fun compose(): ComposedRender =
        title ?: definition.composer.compose(definition.name, entry.layers.mapNotNull(::layer)).also { title = it }

    /** Composes the current segments of the header, as [compose] does the title's; `null` for a container. */
    fun composeHeader(): ComposedRender? {
        header?.let { return it }
        val composer = definition.headerComposer ?: return null
        val render = composer.compose("${definition.name}/header", entry.headerLayers.mapNotNull(::layer))
        val end = checkNotNull(entry.surface.dialog).header.end
        return render.copy(component = composer.spaced(listOf(render.component), end)).also { header = it }
    }

    /** Composes the current segments of the footer, as [compose] does the title's; `null` without a footer. */
    fun composeFooter(): ComposedRender? {
        val composer = definition.footerComposer ?: return null
        val layers = entry.footerLayers.mapNotNull(::layer)
        return footer ?: composer.compose("${definition.name}/footer", layers).also { footer = it }
    }

    /** Marks the title for recomposition after the active switch cases changed. */
    fun updateCases() = invalidate()

    /** Marks the title for recomposition after the columns a bar draws changed. */
    fun updateBars() = invalidate()

    /** Renders collection selections, sprite slots, and text slots once. */
    fun seed() {
        for (name in bindings.collectionSelections.keys) updateCollectionSelection(name)
        for ((name, slot) in entry.spriteSlots) {
            val sprite = slot.sprite
            if (sprite == null) updateSprite(name) else put(spriteId(name), sprite(name, slot, sprite))
        }
        bindings.slots.seed(skip = hoverSlots) { name, segment -> put(bindings.slots.semanticId(name), segment) }
    }

    fun updateSlot(name: String) {
        if (!bindings.slots.isBound(name)) return
        put(bindings.slots.semanticId(name), bindings.slots.render(name))
    }

    /** Re-renders the slots and sprite slots [tint] colors, and recomposes the art it colors. */
    fun updateTint(tint: String) {
        for (name in bindings.slots.tinted(tint) - hoverSlots) {
            if (bindings.slots.isBound(name)) {
                updateSlot(name)
            } else {
                bindings.slots.label(name)?.let { put(bindings.slots.semanticId(name), it) }
            }
        }
        for ((name, slot) in entry.spriteSlots) {
            if (slot.tint == tint) updateSprite(name)
        }
        invalidate()
    }

    /** Re-renders a runtime sprite slot under dependency capture. */
    fun updateSprite(name: String) {
        val render = bindings.sprites[name] ?: return
        val sprite = reactivity.withRendering(RenderKey.Sprite(name)) { render() }
        put(spriteId(name), sprite(name, entry.spriteSlots.getValue(name), sprite))
    }

    /** Re-renders collection [name]'s selected-cell sprite under dependency capture. */
    fun updateCollectionSelection(name: String) {
        val render = bindings.collectionSelections[name] ?: return
        val cells = entry.collections.getValue(name).selection
        val index = reactivity.withRendering(RenderKey.CollectionSelection(name)) { render() }
        val id = selectionId(name)
        val cell = index?.let(cells::getOrNull)
        put(id, spriteSegment(LayerEntry(LayerKind.COLLECTION, name), id, cell ?: cells.first(), cell?.sprite))
    }

    /** The segment [layer] draws now, labeled with the authored element it comes from. */
    private fun layer(layer: LayerEntry): RenderedSegment? {
        val name = layer.name
        val composer = definition.composer(layer)
        val segment =
            when (layer.kind) {
                LayerKind.SLOT -> {
                    segments[bindings.slots.semanticId(name)]?.takeIf { switches.slotActive(name) }
                }

                LayerKind.SPRITE_SLOT -> {
                    segments[spriteId(name)]?.takeIf { switches.spriteSlotActive(name) }
                }

                LayerKind.COLLECTION -> {
                    return segments[selectionId(name)]?.takeIf { switches.collectionActive(name) }
                }

                LayerKind.SWITCH -> {
                    val art = switches.activeCase(name)?.static?.takeIf { it.isNotEmpty() } ?: return null
                    return composer.renderStatic(switches.semanticId(name), art).sourced(switches.source(name))
                }

                LayerKind.ART -> {
                    if (!switches.artActive(name)) return null
                    val art = entry.art.getValue(name)
                    val id = "window/${definition.name}/$name"
                    return composer.renderArt(id, art, tints.value(art.tint), bars.columns(art.bar))
                }
            }
        val source =
            when (layer.kind) {
                LayerKind.SLOT -> entry.slots[name]?.source
                else -> entry.spriteSlots[name]?.source
            }
        return segment?.sourced(source ?: switches.entrySource(name))
    }

    private fun put(
        id: String,
        segment: RenderedSegment,
    ) {
        segments[id] = segment
        invalidate()
    }

    private fun invalidate() {
        title = null
        header = null
        footer = null
    }

    private fun sprite(
        name: String,
        slot: SpriteSlotEntry,
        sprite: String?,
    ): RenderedSegment = spriteSegment(LayerEntry(LayerKind.SPRITE_SLOT, name), spriteId(name), slot, sprite)

    private fun spriteSegment(
        layer: LayerEntry,
        id: String,
        slot: SpriteSlotEntry,
        sprite: String?,
    ): RenderedSegment =
        definition.composer(layer).renderSprite(id, slot, sprite, tints.value(slot.tint))
            ?: definition.emptyTitleSegment(layer, id, RenderLayerKind.SPRITE_SLOT, slot.x, slot.y, slot.font)

    private fun spriteId(name: String): String = "window/${definition.name}/sprite/$name"

    private fun selectionId(name: String): String = "window/${definition.name}/selection/$name"
}

private val EMPTY_STYLE = RenderStyleTrace(color = "#ffffff", shadow = false)

/** A segment of [layer] that draws nothing, with its cursor reset at the origin of the title, header, or footer it is in. */
internal fun WindowDefinition.emptyTitleSegment(
    layer: LayerEntry,
    semanticId: String,
    kind: RenderLayerKind,
    x: Int,
    y: Int,
    font: String,
): RenderedSegment = emptySegment(semanticId, kind, x, y, font, EMPTY_STYLE, composer(layer).originX)

/** This window's text slots, rendered as title segments in the colors [tints] picks. */
internal fun WindowDefinition.titleSlots(
    reactivity: Reactivity,
    tints: Tints,
): DynamicSlots =
    DynamicSlots(
        "window",
        name,
        entry.slots,
        reactivity,
        { name, id, slot, content ->
            composer(LayerEntry(LayerKind.SLOT, name)).renderSlot(id, slot, drawn(content), tints.value(slot.tint))
        },
    ) { name, id, slot ->
        emptyTitleSegment(LayerEntry(LayerKind.SLOT, name), id, RenderLayerKind.TEXT_SLOT, slot.x, slot.y, slot.font)
    }

/** [content] without line breaks in a dialog, where they would move all that follows. */
private fun WindowDefinition.drawn(content: Component): Component =
    if (dialog == null) content else content.replaceText { it.matchLiteral("\n").replacement(" ") }

/** This window's tints. */
internal fun WindowDefinition.titleTints(reactivity: Reactivity): Tints = Tints("window", name, entry.tints, reactivity)

/** This window's bars. */
internal fun WindowDefinition.titleBars(reactivity: Reactivity): Bars = Bars("window", name, entry.art, reactivity)

/**
 * Whether the title never changes after open: no text slots, bound sprites, selections, tints, or bars, and no
 * switch case with art, slots, or sprite slots. Switches that only swap regions keep the title, as do hovers, which
 * inventory items draw.
 */
internal val WindowEntry.hasStaticTitle: Boolean
    get() {
        val hovers = hoverLayers
        val hoverSlots = hovers.names(LayerKind.SLOT)
        val hoverArt = hovers.names(LayerKind.ART)
        return layers.all { (kind, name) ->
            when (kind) {
                LayerKind.SLOT -> {
                    slots.getValue(name).let { it.text != null && it.tint == null }
                }

                LayerKind.SPRITE_SLOT -> {
                    spriteSlots.getValue(name).let { it.sprite != null && it.tint == null }
                }

                LayerKind.COLLECTION -> {
                    false
                }

                LayerKind.ART -> {
                    art.getValue(name).let { it.bar == null && it.tint == null }
                }

                LayerKind.SWITCH -> {
                    switches.getValue(name).cases.all {
                        it.static.isEmpty() && it.spriteSlots.isEmpty() &&
                            hoverSlots.containsAll(it.slots) && hoverArt.containsAll(it.art)
                    }
                }
            }
        }
    }
