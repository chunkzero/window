package com.chunkzero.window.internal

import com.chunkzero.window.SlotRef
import com.chunkzero.window.WindowDefinition
import com.chunkzero.window.host.ItemTooltip
import com.chunkzero.window.host.WindowItem
import com.chunkzero.window.manifest.AnvilInputEntry
import java.util.Locale

/** Items to show: container and player slots to set, then container slots staged for the next title change. */
internal class SlotWrites<I : Any>(
    val items: Map<SlotRef, I?>,
    val staged: Map<Int, I?>,
)

/** A composed window title, and a dialog's header and footer if it has one, with the items rendered alongside them. */
internal class WindowFrame<I : Any>(
    val title: ComposedRender,
    val header: ComposedRender?,
    val footer: ComposedRender?,
    val writes: SlotWrites<I>,
)

/**
 * Renders a window from its definition and a view's [bindings]: the title and the inventory items. It evaluates the
 * bound providers under [reactivity]'s dependency capture and returns what to show; delivering it is up to the caller.
 */
internal class WindowRenderer<I : Any>(
    private val definition: WindowDefinition,
    private val bindings: WindowBindings<I>,
    private val reactivity: Reactivity,
    /** The player's language. */
    locale: () -> Locale,
    buildItem: (WindowItem) -> I,
    changeTooltip: (I, (ItemTooltip) -> ItemTooltip) -> I,
) {
    private val switches = bindings.switches
    private val tints = bindings.tints
    private val bars = bindings.bars
    private val title = WindowTitle(definition, bindings, reactivity)
    private val hovers = WindowHovers(definition, bindings, reactivity, locale)
    private val inventory = WindowInventory(definition, bindings, reactivity, hovers, buildItem, changeTooltip)

    /** What each link opens now; `null` for nothing. */
    private val links = HashMap<String, String?>()

    /** Selects every switch's case, picks every tint's palette entry, fills every bar, and renders the initial title. */
    fun seedTitle(): ComposedRender {
        for (name in switches.names) switches.update(name)
        for (name in tints.names) tints.update(name)
        for (name in bars.names) bars.update(name)
        title.seed()
        return title.compose()
    }

    /** Renders every manifest-owned inventory slot; call after [seedTitle]. */
    fun seedItems(): SlotWrites<I> {
        for (name in bindings.links.keys) updateLink(name)
        hovers.seed()
        inventory.seed()
        return inventory.drain()
    }

    /** Re-renders the [dirty] keys. */
    fun render(dirty: Set<RenderKey>): WindowFrame<I> {
        val changedHovers = LinkedHashSet<String>()
        try {
            for (key in dirty) {
                changedHovers += hovers.regions(key)
                when (key) {
                    is RenderKey.Slot -> {
                        updateSlot(key.name)
                    }

                    is RenderKey.Sprite -> {
                        title.updateSprite(key.name)
                    }

                    is RenderKey.Item -> {
                        inventory.writeItem(key.name)
                    }

                    is RenderKey.CollectionCell -> {
                        inventory.writeCollectionCell(key.name, key.index)
                    }

                    is RenderKey.CollectionSelection -> {
                        title.updateCollectionSelection(key.name)
                    }

                    is RenderKey.Switch -> {
                        if (switches.update(key.name)) updateCases()
                    }

                    is RenderKey.Tint -> {
                        if (tints.update(key.name)) title.updateTint(key.name)
                    }

                    is RenderKey.Bar -> {
                        if (bars.update(key.name)) title.updateBars()
                    }

                    is RenderKey.Tooltip -> {
                        hovers.updateTooltip(key.name)
                    }

                    is RenderKey.Link -> {
                        updateLink(key.name)
                    }
                }
            }
        } finally {
            // A provider that throws must not hold back the hovers rendered before it.
            for (region in changedHovers) inventory.updateHover(region)
        }
        return frame()
    }

    /** Re-renders the hovers in the player's language after it changed. */
    fun updateLocale(): SlotWrites<I> {
        for (region in hovers.regions) inventory.updateHover(region)
        return inventory.drain()
    }

    /** Takes the slot writes rendered but not yet delivered, such as those of a render that threw. */
    fun drainWrites(): SlotWrites<I> = inventory.drain()

    /** Composes the current title. */
    fun title(): ComposedRender = title.compose()

    /** Composes the current header of a dialog; `null` for a container. */
    fun header(): ComposedRender? = title.composeHeader()

    /** Composes the current footer of a dialog; `null` without one. */
    fun footer(): ComposedRender? = title.composeFooter()

    /** The URL link [name] opens now; `null` for none. */
    fun link(name: String): String? = links.getValue(name)

    private fun updateLink(name: String) {
        val render = bindings.links.getValue(name)
        val url = reactivity.withRendering(RenderKey.Link(name), render)
        links[name] = url?.let { definition.dialog?.webPage(name, it) }
    }

    fun setItem(
        name: String,
        item: I?,
    ): SlotWrites<I> {
        inventory.setItem(name, item)
        return inventory.drain()
    }

    /** Renders [input]'s seed renamed to [value], which sets the client's edit box in place. */
    fun applyInput(
        input: AnvilInputEntry,
        value: String,
    ): SlotWrites<I> {
        inventory.applyInput(input, value)
        return inventory.drain()
    }

    /** Stages [input]'s seed renamed to [value], since reopens and resyncs reset the edit box to it. */
    fun stageInput(
        input: AnvilInputEntry,
        value: String,
    ): SlotWrites<I> {
        inventory.stageInput(input, value)
        return inventory.drain()
    }

    private fun updateSlot(name: String) = if (hovers.hasSlot(name)) hovers.updateSlot(name) else title.updateSlot(name)

    /** Swaps the art and inventory slots of switch cases whose activity changed. */
    private fun updateCases() {
        title.updateCases()
        inventory.claimCases()
    }

    private fun frame(): WindowFrame<I> = WindowFrame(title(), header(), footer(), inventory.drain())
}
