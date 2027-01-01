package com.chunkzero.window.internal

import com.chunkzero.window.Click
import com.chunkzero.window.IndexedClick
import com.chunkzero.window.Tooltip
import com.chunkzero.window.WindowCollection
import com.chunkzero.window.WindowDefinition
import com.chunkzero.window.WindowScope
import net.kyori.adventure.text.Component

/**
 * Collects a window view's bindings: the [WindowScope] passed to `bind`, the resulting render and
 * handler tables, and the check that every manifest control requiring a binding received one.
 */
internal class WindowBindings<I : Any>(
    private val definition: WindowDefinition,
    val slots: DynamicSlots,
    val switches: Switches,
    val tints: Tints,
    val bars: Bars,
) : WindowScope<I> {
    private val entry = definition.entry

    /** The action ids regions name that a handler can bind; runtime actions are resolved by the runtime. */
    private val actions: Set<String> =
        entry.regions.values
            .mapNotNull { it.action }
            .filterTo(HashSet()) { RuntimeAction.of(it) == null }

    /** The names of the live tooltips of regions. */
    private val liveTooltips: Set<String> =
        entry.regions.values.mapNotNullTo(LinkedHashSet()) { it.hitbox?.liveTooltip }

    /** The names of the links of regions. */
    private val regionLinks: Set<String> = entry.regions.values.mapNotNullTo(LinkedHashSet()) { it.link }

    val sprites = HashMap<String, () -> String?>()
    val tooltips = LinkedHashMap<String, () -> Tooltip?>()
    val links = LinkedHashMap<String, () -> String?>()

    /** Click handlers by action id. */
    val buttonHandlers = HashMap<String, (Click) -> Unit>()

    val items = HashMap<String, () -> I?>()
    val collectionItems = HashMap<String, (Int) -> I?>()
    val collectionHandlers = HashMap<String, (IndexedClick) -> Unit>()
    val collectionSelections = HashMap<String, () -> Int?>()
    val inputHandlers = LinkedHashMap<String, (String) -> Unit>()

    override fun slot(
        name: String,
        render: () -> Component,
    ) {
        requireBindable(name)
        slots.bind(name, render)
    }

    override fun sprite(
        name: String,
        render: () -> String?,
    ) {
        requireBindable(name)
        val slot = definition.requireEntry(entry.spriteSlots, name, "sprite slot", known = "sprite slots")
        require(slot.sprite == null) { "Sprite slot '$name' has a fixed sprite and must not be bound" }
        bindOnce(sprites, name, render) { "Sprite slot '$name' bound more than once" }
    }

    override fun button(
        name: String,
        handler: (Click) -> Unit,
    ) {
        requireBindable(name)
        require(name in actions) {
            "Unknown button '$name' in window '${definition.name}'; known buttons: ${actions.sorted()}"
        }
        bindOnce(buttonHandlers, name, handler) { "Button '$name' bound more than once" }
    }

    override fun item(
        name: String,
        render: () -> I?,
    ) {
        requireBindable(name)
        definition.requireEntry(entry.items, name, "item", known = "items")
        bindOnce(items, name, render) { "Item '$name' bound more than once" }
    }

    override fun collection(
        name: String,
        render: (Int) -> I?,
        handler: (IndexedClick) -> Unit,
    ) {
        requireBindable(name)
        val collection = definition.requireEntry(entry.collections, name, "collection", known = "collections")
        require(collection.action) {
            "Collection '$name' is display-only and cannot be bound as an action"
        }
        collectionItem(name, render)
        bindOnce(collectionHandlers, name, handler) { "Collection '$name' handler bound more than once" }
    }

    override fun collection(
        name: String,
        source: WindowCollection<I>,
    ) {
        requireBindable(name)
        val collection = definition.requireEntry(entry.collections, name, "collection", known = "collections")
        if (collection.action) {
            collection(name, source::item) { source.click(it.index, Click(it.slot, it.shift, it.right)) }
        } else {
            collectionItem(name, source::item)
        }
        if (collection.selection.isNotEmpty()) collectionSelection(name, source::selected)
    }

    override fun collectionItem(
        name: String,
        render: (Int) -> I?,
    ) {
        requireBindable(name)
        definition.requireEntry(entry.collections, name, "collection", known = "collections")
        bindOnce(collectionItems, name, render) {
            "Collection '$name' item renderer bound more than once"
        }
    }

    override fun collectionSelection(
        name: String,
        render: () -> Int?,
    ) {
        requireBindable(name)
        val collection = definition.requireEntry(entry.collections, name, "collection", known = "collections")
        require(collection.selection.isNotEmpty()) { "Collection '$name' has no selected sprite" }
        bindOnce(collectionSelections, name, render) { "Collection '$name' selection bound more than once" }
    }

    override fun switch(
        name: String,
        render: () -> String,
    ) {
        requireBindable(name)
        switches.bind(name, render)
    }

    override fun tint(
        name: String,
        render: () -> String,
    ) {
        requireBindable(name)
        tints.bind(name, render)
    }

    override fun bar(
        name: String,
        render: () -> Float,
    ) {
        requireBindable(name)
        bars.bind(name, render)
    }

    override fun tooltip(
        name: String,
        render: () -> Tooltip?,
    ) {
        requireBindable(name)
        require(name in liveTooltips) {
            "Unknown tooltip '$name' in window '${definition.name}'; known tooltips: ${liveTooltips.sorted()}"
        }
        bindOnce(tooltips, name, render) { "Tooltip '$name' bound more than once" }
    }

    override fun link(
        name: String,
        render: () -> String?,
    ) {
        requireBindable(name)
        require(name in regionLinks) {
            "Unknown link '$name' in window '${definition.name}'; known links: ${regionLinks.sorted()}"
        }
        bindOnce(links, name, render) { "Link '$name' bound more than once" }
    }

    override fun anvilInput(
        name: String,
        handler: (String) -> Unit,
    ) {
        requireBindable(name)
        definition.requireEntry(entry.inputs, name, "anvil input", known = "inputs")
        bindOnce(inputHandlers, name, handler) { "Anvil input '$name' bound more than once" }
    }

    private var sealed = false

    /** Rejects further bindings; called once `bind()` has returned. */
    fun seal() {
        sealed = true
    }

    private fun requireBindable(name: String) {
        check(!sealed) { "Bindings are fixed once bind() returns; declare '$name' in bind()" }
    }

    /**
     * Fails fast on unbound dynamic content, on actions lacking both a handler and a default, and on
     * unknown runtime actions.
     */
    fun validate() {
        slots.validate()
        switches.validate()
        tints.validate()
        bars.validate()
        val unboundSprites = entry.spriteSlots.filter { (key, slot) -> slot.sprite == null && key !in sprites }.keys
        checkNone(unboundSprites) { "Unbound dynamic sprite slots in window '$it'" }
        checkNone(liveTooltips - tooltips.keys) { "Unbound tooltips in window '$it'" }
        checkNone(regionLinks - links.keys) { "Unbound links in window '$it'" }
        val defaults = entry.regions.values.mapNotNull { it.defaultAction }
        val unknownDefaults = defaults.filterTo(HashSet()) { RuntimeAction.of(it) == null }
        checkNone(unknownDefaults) { "Unknown runtime actions in window '$it'" }
        val actionsWithoutDefault =
            entry.regions.values
                .filter { it.defaultAction == null }
                .mapNotNull { it.action }
        checkNone(actionsWithoutDefault.toSet() - buttonHandlers.keys) {
            "Buttons in window '$it' have neither a handler nor a default"
        }
        checkNone(entry.items.keys - items.keys) { "Unbound dynamic items in window '$it'" }
        checkNone(entry.collections.keys - collectionItems.keys) { "Unbound collection items in window '$it'" }
        val actionCollections = entry.collections.filterValues { it.action }.keys
        checkNone(actionCollections - collectionHandlers.keys) { "Collections in window '$it' have no handler" }
        checkNone(entry.inputs.keys - inputHandlers.keys) { "Unbound anvil inputs in window '$it'" }
    }

    /** Every bound render target, for a full refresh. */
    fun renderKeys(): Set<RenderKey> =
        buildSet {
            slots.names.mapTo(this, RenderKey::Slot)
            sprites.keys.mapTo(this, RenderKey::Sprite)
            items.keys.mapTo(this, RenderKey::Item)
            collectionSelections.keys.mapTo(this, RenderKey::CollectionSelection)
            switches.names.mapTo(this, RenderKey::Switch)
            tints.names.mapTo(this, RenderKey::Tint)
            bars.names.mapTo(this, RenderKey::Bar)
            tooltips.keys.mapTo(this, RenderKey::Tooltip)
            links.keys.mapTo(this, RenderKey::Link)
            for ((name, collection) in entry.collections) {
                if (name !in collectionItems) continue
                collection.slots.indices.mapTo(this) { RenderKey.CollectionCell(name, it) }
            }
        }

    private fun checkNone(
        missing: Set<String>,
        describe: (windowName: String) -> String,
    ) {
        check(missing.isEmpty()) { "${describe(definition.name)}: ${missing.sorted()}" }
    }

    private fun <V> bindOnce(
        bindings: MutableMap<String, V>,
        name: String,
        value: V,
        duplicate: () -> String,
    ) {
        require(bindings.put(name, value) == null, duplicate)
    }
}

/**
 * Returns the manifest entry [name] from [entries], or throws naming the [kind] and, when [known]
 * labels them, the valid names.
 */
internal fun <V> WindowDefinition.requireEntry(
    entries: Map<String, V>,
    name: String,
    kind: String,
    known: String? = null,
): V =
    entries[name] ?: throw IllegalArgumentException(
        "Unknown $kind '$name' in window '${this.name}'" +
            (known?.let { "; known $it: ${entries.keys.sorted()}" } ?: ""),
    )
