package com.chunkzero.window.internal

import com.chunkzero.window.Tooltip
import com.chunkzero.window.WindowDefinition
import com.chunkzero.window.host.ItemTooltip
import com.chunkzero.window.host.WindowItem
import com.chunkzero.window.manifest.LayerEntry
import com.chunkzero.window.manifest.LayerKind
import com.chunkzero.window.manifest.WindowEntry
import net.kyori.adventure.key.Key
import net.kyori.adventure.text.Component
import java.util.Locale

/** The layers this window's regions draw while hovered, which are not among its own. */
internal val WindowEntry.hoverLayers: Set<LayerEntry>
    get() = regions.values.flatMapTo(LinkedHashSet()) { it.hover?.layers.orEmpty() }

/** The names of the hover layers of [kind]. */
internal fun Set<LayerEntry>.names(kind: LayerKind): Set<String> =
    filter { it.kind == kind }.mapTo(HashSet()) { it.name }

/**
 * The live content of one window's hovers and tooltips: the text in the hovers' slots, the tooltips, and which regions
 * each render key changes.
 */
internal class WindowHovers(
    private val definition: WindowDefinition,
    private val bindings: WindowBindings<*>,
    private val reactivity: Reactivity,
    private val locale: () -> Locale,
) {
    private val entry = definition.entry
    private val slots = entry.hoverLayers.names(LayerKind.SLOT)
    private val texts = HashMap<String, Component>()
    private val tooltips = HashMap<String, Tooltip?>()
    private val regionsByKey = HashMap<RenderKey, MutableSet<String>>()

    init {
        for ((name, region) in entry.regions) {
            region.hitbox?.liveTooltip?.let {
                regionsByKey.getOrPut(RenderKey.Tooltip(it), ::LinkedHashSet) += name
            }
            for (layer in region.hover?.layers.orEmpty()) {
                for (key in keys(layer)) regionsByKey.getOrPut(key, ::LinkedHashSet) += name
            }
        }
    }

    /** The regions with a hover or a live tooltip. */
    val regions: Set<String> = entry.regions.filterValues { it.hover != null || it.hitbox?.liveTooltip != null }.keys

    fun hasSlot(name: String): Boolean = name in slots

    /** The regions whose hover or tooltip changes when [key] does. */
    fun regions(key: RenderKey): Set<String> = regionsByKey[key].orEmpty()

    /** Evaluates every text slot of the hovers, and every live tooltip. */
    fun seed() {
        for (name in bindings.tooltips.keys) updateTooltip(name)
        for (name in slots) {
            val label = entry.slots.getValue(name).text
            if (label != null) texts[name] = Component.text(label) else updateSlot(name)
        }
    }

    fun updateSlot(name: String) {
        texts[name] = bindings.slots.content(name)
    }

    fun updateTooltip(name: String) {
        val render = bindings.tooltips.getValue(name)
        tooltips[name] = reactivity.withRendering(RenderKey.Tooltip(name), render)
    }

    /** What live tooltip [name] says now; `null` for nothing. */
    fun tooltip(name: String): Tooltip? = tooltips.getValue(name)

    /** Region [name]'s hitbox with [model] and [tooltip] as its hover is now. */
    fun hitbox(
        name: String,
        model: Key,
        tooltip: Tooltip?,
    ): WindowItem.Hitbox = definition.hovers.hitbox(name, model, tooltip, locale(), bindings, texts::get)

    /** The [tooltip] of an item that lies on region [name], with the region's hover as it is now. */
    fun itemTooltip(
        name: String,
        tooltip: ItemTooltip,
    ): ItemTooltip = definition.hovers.itemTooltip(name, tooltip, locale(), bindings, texts::get)

    private fun keys(layer: LayerEntry): List<RenderKey> =
        when (layer.kind) {
            LayerKind.SLOT -> {
                val tint = entry.slots.getValue(layer.name).tint
                listOfNotNull(RenderKey.Slot(layer.name), tint?.let(RenderKey::Tint))
            }

            LayerKind.ART -> {
                val art = entry.art.getValue(layer.name)
                listOfNotNull(art.bar?.let { RenderKey.Bar(it.name) }, art.tint?.let(RenderKey::Tint))
            }

            LayerKind.SWITCH -> {
                listOf(RenderKey.Switch(layer.name))
            }

            LayerKind.SPRITE_SLOT, LayerKind.COLLECTION -> {
                emptyList()
            }
        }
}
