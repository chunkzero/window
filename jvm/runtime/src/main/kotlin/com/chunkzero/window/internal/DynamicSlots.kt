package com.chunkzero.window.internal

import com.chunkzero.window.manifest.SlotEntry
import net.kyori.adventure.text.Component

/**
 * The text slots of one window or HUD: binds render lambdas to dynamic slots, validates that each
 * is bound, and renders static labels and dynamic slots into segments.
 */
internal class DynamicSlots(
    /** The surface name used in semantic ids and messages, `window` or `hud`. */
    private val surface: String,
    private val ownerName: String,
    private val slots: Map<String, SlotEntry>,
    /** Captures state reads per slot; `null` for surfaces that render without reactivity. */
    private val reactivity: Reactivity?,
    private val renderSlot: (name: String, semanticId: String, slot: SlotEntry, content: Component) -> RenderedSegment?,
    private val emptySlot: (name: String, semanticId: String, slot: SlotEntry) -> RenderedSegment,
) {
    /** Slots without a static `text` label. */
    val names: Set<String> = slots.filterValues { it.text == null }.keys

    private val renders = HashMap<String, () -> Component>()

    /** Binds [render] to dynamic slot [name]. */
    fun bind(
        name: String,
        render: () -> Component,
    ) {
        require(name in names) {
            if (slots[name]?.text != null) {
                "Slot '$name' is a static label and must not be bound"
            } else {
                "Unknown slot '$name' in $surface '$ownerName'; known slots: ${names.sorted()}"
            }
        }
        require(renders.put(name, render) == null) { "Slot '$name' bound more than once" }
    }

    fun validate() {
        val unbound = names - renders.keys
        check(unbound.isEmpty()) {
            "Unbound dynamic slots in $surface '$ownerName': ${unbound.sorted()}"
        }
    }

    fun isBound(name: String): Boolean = name in renders

    fun semanticId(name: String): String = "$surface/$ownerName/slot/$name"

    /**
     * Renders every slot in definition order, dynamic ones through [dynamic], skipping static labels that draw
     * nothing and the slots [skip] names.
     */
    fun seed(
        dynamic: (name: String) -> RenderedSegment = ::render,
        skip: Set<String> = emptySet(),
        put: (name: String, segment: RenderedSegment) -> Unit,
    ) {
        for ((name, slot) in slots) {
            if (name in skip) continue
            put(name, if (slot.text == null) dynamic(name) else label(name) ?: continue)
        }
    }

    /** Renders static label [name]; `null` for a dynamic slot or a label that draws nothing. */
    fun label(name: String): RenderedSegment? {
        val slot = slots.getValue(name)
        return slot.text?.let { renderSlot(name, semanticId(name), slot, Component.text(it)) }
    }

    /** The slots, static labels included, that take their color from [tint]. */
    fun tinted(tint: String): Set<String> = slots.filterValues { it.tint == tint }.keys

    /** Renders one bound dynamic slot under dependency capture. */
    fun render(name: String): RenderedSegment = segment(name, content(name))

    /** Evaluates bound dynamic slot [name]'s render lambda under dependency capture. */
    fun content(name: String): Component {
        val render = renders.getValue(name)
        return if (reactivity == null) render() else reactivity.withRendering(RenderKey.Slot(name), render)
    }

    /** Lays out [content] as slot [name]'s segment. */
    fun segment(
        name: String,
        content: Component,
    ): RenderedSegment {
        val slot = slots.getValue(name)
        val id = semanticId(name)
        return renderSlot(name, id, slot, content) ?: emptySlot(name, id, slot)
    }
}
