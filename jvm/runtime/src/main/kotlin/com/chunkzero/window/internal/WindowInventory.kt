package com.chunkzero.window.internal

import com.chunkzero.window.SlotRef
import com.chunkzero.window.Tooltip
import com.chunkzero.window.WindowDefinition
import com.chunkzero.window.host.ItemTooltip
import com.chunkzero.window.host.WindowItem
import com.chunkzero.window.manifest.AnvilInputEntry
import com.chunkzero.window.manifest.HitboxEntry
import com.chunkzero.window.manifest.SlotAreaEntry
import com.chunkzero.window.manifest.SlotRefEntry
import com.chunkzero.window.manifest.TooltipEntry
import net.kyori.adventure.key.Key
import net.kyori.adventure.text.Component
import net.kyori.adventure.text.format.NamedTextColor
import net.kyori.adventure.text.format.TextColor
import net.kyori.adventure.text.minimessage.MiniMessage

/**
 * Renders a window's inventory items: the hitbox items of active regions on slots no active item or collection
 * owns, active items and collection cells, and anvil input seeds. Rendered items collect until [drain] takes them.
 */
internal class WindowInventory<I : Any>(
    private val definition: WindowDefinition,
    private val bindings: WindowBindings<I>,
    private val reactivity: Reactivity,
    private val hovers: WindowHovers,
    private val buildItem: (WindowItem) -> I,
    private val changeTooltip: (I, (ItemTooltip) -> ItemTooltip) -> I,
) {
    private val entry = definition.entry
    private val switches = bindings.switches

    /** The regions, items, and collections whose case path was active at the last [claimCases]. */
    private val claimed = LinkedHashSet<String>()
    private val claimedItems = LinkedHashSet<String>()
    private val claimedCollections = LinkedHashSet<String>()

    /** The slots active items and collections own. */
    private var owned: Set<SlotRefEntry> = emptySet()

    /** The hitboxes of regions with a hover or a live tooltip, as last built. */
    private val hoverItems = HashMap<String, HoverItem<I>>()

    /**
     * The regions with a hover or a live tooltip that each slot of an item lies on in a dialog, where the item shows
     * them too.
     */
    private val regionsUnder: Map<SlotRefEntry, List<String>> =
        if (entry.surface.kind != "dialog") {
            emptyMap()
        } else {
            hovers.regions
                .flatMap { name ->
                    entry.regions
                        .getValue(name)
                        .run { slots - filledSlots.toSet() }
                        .map { it to name }
                }.groupBy({ it.first }, { it.second })
        }

    /** The stacks last rendered into the slots of [regionsUnder], without a hover. */
    private val stacksOnRegions = HashMap<SlotRefEntry, I>()

    /** Parsed manifest tooltips by their font; components are immutable, so they are shared across renders. */
    private val tooltips = HashMap<Pair<TooltipEntry, String?>, Tooltip>()

    private var inputRevisions = 0
    private val items = LinkedHashMap<SlotRef, I?>()
    private val staged = LinkedHashMap<Int, I?>()

    /** Returns the items rendered since the last drain, and forgets them. */
    fun drain(): SlotWrites<I> {
        val writes = SlotWrites(LinkedHashMap(items), LinkedHashMap(staged))
        items.clear()
        staged.clear()
        return writes
    }

    /** Renders every manifest-owned inventory slot. */
    fun seed() {
        claimCases()
        for (input in entry.inputs.values) applyInput(input, input.initial)
    }

    /**
     * Re-derives the slots of regions, items, and collections whose case changed: an active item or collection owns
     * its slots' contents, otherwise the active region's hitbox fills them, otherwise they are empty. Items and
     * collections that became active then render over them.
     */
    fun claimCases() {
        val active = entry.regions.keys.filterTo(LinkedHashSet(), switches::regionActive)
        val activeItems = entry.items.keys.filterTo(LinkedHashSet(), switches::itemActive)
        val activeCollections = entry.collections.keys.filterTo(LinkedHashSet(), switches::collectionActive)
        val touched = LinkedHashSet<SlotRefEntry>()
        val changedRegions = (claimed union active).filter { (it in claimed) != (it in active) }
        for (name in changedRegions) touched += entry.regions.getValue(name).filledSlots
        for (name in claimedItems union activeItems) {
            if ((name in claimedItems) != (name in activeItems)) touched += entry.items.getValue(name).slots
        }
        for (name in claimedCollections union activeCollections) {
            if ((name in claimedCollections) != (name in activeCollections)) {
                touched += entry.collections.getValue(name).slots
            }
        }
        owned =
            activeItems.flatMapTo(HashSet()) { entry.items.getValue(it).slots } +
            activeCollections.flatMapTo(HashSet()) { entry.collections.getValue(it).slots }
        for (slot in touched) {
            if (slot in owned) continue
            items[slot.toApi()] =
                active.firstOrNull { slot in entry.regions.getValue(it).filledSlots }?.let(::regionItem)
        }
        stacksOnRegions.keys -= touched
        val newItems = activeItems - claimedItems
        val newCollections = activeCollections - claimedCollections
        claimed.clear()
        claimed.addAll(active)
        claimedItems.clear()
        claimedItems.addAll(activeItems)
        claimedCollections.clear()
        claimedCollections.addAll(activeCollections)
        for (name in changedRegions) writeStacksOn(name)
        for (name in newItems) writeItem(name)
        for (name in newCollections) {
            for (index in entry.collections
                .getValue(name)
                .slots.indices) {
                writeCollectionCell(name, index)
            }
        }
    }

    /** Renders region [name]'s hitbox again after its hover or live tooltip changed, unless it came out the same. */
    fun updateHover(name: String) {
        val previous = hoverItems.remove(name)
        if (name !in claimed) return
        writeStacksOn(name)
        val next = hoverItem(name)
        if (next === previous || next.source == previous?.source) return
        for (slot in entry.regions.getValue(name).filledSlots) {
            if (slot !in owned && claimant(slot) == name) items[slot.toApi()] = next.item
        }
    }

    /** Renders the stacks on region [name] again, whose hover or live tooltip changed. */
    private fun writeStacksOn(name: String) {
        for ((slot, regions) in regionsUnder) {
            if (name in regions) stacksOnRegions[slot]?.let { writeStack(slot, it) }
        }
    }

    /** Shows [stack] in [slot], with the hover of the active region it lies on, and its live tooltip instead of its own. */
    private fun writeStack(
        slot: SlotRefEntry,
        stack: I?,
    ) {
        val regions = regionsUnder[slot]
        if (regions != null) {
            if (stack == null) stacksOnRegions -= slot else stacksOnRegions[slot] = stack
        }
        val region = regions?.firstOrNull { it in claimed }
        items[slot.toApi()] =
            if (stack == null || region == null) {
                stack
            } else {
                changeTooltip(stack) { itemTooltip(region, it) }
            }
    }

    private fun itemTooltip(
        region: String,
        own: ItemTooltip,
    ): ItemTooltip {
        if (entry.regions
                .getValue(region)
                .hitbox
                ?.liveTooltip == null
        ) {
            return hovers.itemTooltip(region, own)
        }
        val hitbox = hoverItem(region).source
        return ItemTooltip(hitbox.tooltip, hitbox.tooltipStyle, hasMore = false)
    }

    /** The active region whose hitbox fills [slot]. */
    private fun claimant(slot: SlotRefEntry): String? =
        claimed.firstOrNull { slot in entry.regions.getValue(it).filledSlots }

    /** Renders item [name] into its slots while its case is active. */
    fun writeItem(name: String) {
        if (!switches.itemActive(name)) return
        val render = bindings.items.getValue(name)
        val stack = reactivity.withRendering(RenderKey.Item(name)) { render() }
        setItem(name, stack)
    }

    fun setItem(
        name: String,
        stack: I?,
    ) {
        val item = definition.requireEntry(entry.items, name, "item", known = "items")
        if (switches.itemActive(name)) item.slots.forEach { writeStack(it, stack) }
    }

    fun writeCollectionCell(
        name: String,
        index: Int,
    ) {
        if (!switches.collectionActive(name)) return
        val slot =
            entry.collections
                .getValue(name)
                .slots
                .getOrNull(index) ?: return
        val render = bindings.collectionItems.getValue(name)
        writeStack(slot, reactivity.withRendering(RenderKey.CollectionCell(name, index)) { render(index) })
    }

    /**
     * Renders the input seed renamed to [value]. Each render carries a new revision, since the client
     * only resets its edit box to the seed's name when the item changes.
     */
    fun applyInput(
        input: AnvilInputEntry,
        value: String,
    ) {
        items[input.slot.toApi()] = buildItem(inputSeed(input, value, ++inputRevisions))
    }

    /** Stages the input seed renamed to [value], so the next reopen restores [value]. */
    fun stageInput(
        input: AnvilInputEntry,
        value: String,
    ) {
        check(input.slot.area == SlotAreaEntry.CONTAINER) { "Anvil inputs must use container slots" }
        staged[input.slot.index] = buildItem(inputSeed(input, value))
    }

    private fun inputSeed(
        input: AnvilInputEntry,
        value: String,
        revision: Int = 0,
    ): WindowItem.AnvilSeed =
        WindowItem.AnvilSeed(input.itemModel?.let(Key::key) ?: definition.hitboxModel, value, revision)

    /** Region [name]'s hitbox item, which a region with a hover has even without a hitbox entry. */
    private fun regionItem(name: String): I? {
        val region = entry.regions.getValue(name)
        if (name in hovers.regions) return hoverItem(name).item
        return region.hitbox?.let { buildItem(WindowItem.Hitbox(model(it), tooltip(it))) }
    }

    private fun hoverItem(name: String): HoverItem<I> =
        hoverItems.getOrPut(name) {
            val region = entry.regions.getValue(name)
            val (model, tooltip) = model(region.hitbox) to region.hitbox?.let(::tooltip)
            val source =
                if (region.hover != null) {
                    hovers.hitbox(name, model, tooltip)
                } else {
                    WindowItem.Hitbox(model, tooltip)
                }
            HoverItem(source, buildItem(source))
        }

    private fun model(hitbox: HitboxEntry?): Key = hitbox?.itemModel?.let(Key::key) ?: definition.hitboxModel

    /** What the tooltip of a region with [hitbox] says now. */
    private fun tooltip(hitbox: HitboxEntry): Tooltip? {
        val font = hitbox.tooltipFont
        hitbox.liveTooltip?.let { name ->
            val live = hovers.tooltip(name) ?: return null
            return tooltip(live.title, live.lines, font)
        }
        val source = hitbox.tooltip ?: return null
        return tooltips.getOrPut(source to font) {
            tooltip(MINI_MESSAGE.deserialize(source.title), source.lines.map(MINI_MESSAGE::deserialize), font)
        }
    }

    private fun tooltip(
        title: Component,
        lines: List<Component>,
        font: String?,
    ): Tooltip {
        val key = font?.let(Key::key)

        fun line(
            text: Component,
            color: TextColor,
        ) = Component
            .empty()
            .withDefaults(color)
            .font(key)
            .append(text)
        return Tooltip(line(title, NamedTextColor.WHITE), lines.map { line(it, NamedTextColor.GRAY) })
    }

    private class HoverItem<I>(
        val source: WindowItem.Hitbox,
        val item: I,
    )

    private companion object {
        val MINI_MESSAGE: MiniMessage = MiniMessage.miniMessage()
    }
}
