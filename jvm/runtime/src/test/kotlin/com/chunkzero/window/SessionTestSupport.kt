package com.chunkzero.window

import com.chunkzero.window.host.ContainerKind
import com.chunkzero.window.host.ContainerListener
import com.chunkzero.window.host.DialogLayout
import com.chunkzero.window.host.ItemTooltip
import com.chunkzero.window.host.OpenContainer
import com.chunkzero.window.host.OpenDialog
import com.chunkzero.window.host.WindowHost
import com.chunkzero.window.host.WindowItem
import com.chunkzero.window.internal.RenderScheduler
import com.chunkzero.window.manifest.WindowManifest
import net.kyori.adventure.text.Component
import net.kyori.adventure.text.TextComponent
import java.util.Locale

/** A scheduler that records tasks and runs them on demand, for deterministic flush testing. */
internal class ManualScheduler : RenderScheduler {
    private val tasks = ArrayDeque<Runnable>()
    var scheduleCount = 0
        private set

    val pending: Int
        get() = tasks.size

    override fun schedule(task: Runnable) {
        scheduleCount++
        tasks.addLast(task)
    }

    /** Runs only the tasks queued so far, like one server tick. */
    fun tick() {
        repeat(tasks.size) { tasks.removeFirst().run() }
    }

    /** Runs all queued tasks (FIFO), draining the queue. */
    fun runAll() {
        while (tasks.isNotEmpty()) tasks.removeFirst().run()
    }
}

/**
 * An in-memory host whose items are the [WindowItem]s themselves (tests may also pass any other
 * value as an item). It opens [container] once.
 */
internal class FakeHost : WindowHost<Any> {
    val scheduler = ManualScheduler()
    val container = FakeContainer()

    override var locale: Locale = Locale.US

    /** Selects language [to] on the client. */
    fun selectLanguage(to: Locale) {
        locale = to
        container.settingsChange()
    }

    /** Makes [open] fail like a host whose open request was cancelled. */
    var refuseOpen = false

    override fun open(
        kind: ContainerKind,
        title: Component,
        listener: ContainerListener,
    ): OpenContainer<Any> {
        check(!refuseOpen) { "open refused" }
        return container.also { it.open(kind, title, listener) }
    }

    override fun openDialog(
        layout: DialogLayout,
        title: Component,
        header: Component,
        footer: Component?,
        listener: ContainerListener,
    ): OpenDialog<Any> {
        check(!refuseOpen) { "open refused" }
        return container.also { it.openDialog(layout, title, header, footer, listener) }
    }

    override fun item(item: WindowItem): Any = item

    override fun changeTooltip(
        item: Any,
        change: (ItemTooltip) -> ItemTooltip,
    ): Any = if (item is ItemTooltip) change(item) else item

    override fun scheduleNextTick(task: Runnable) = scheduler.schedule(task)
}

/** A container capturing what the core sends, with helpers to drive client input. */
internal class FakeContainer : OpenDialog<Any> {
    override var size: Int = 0
        private set
    val headers = mutableListOf<Component>()
    val footers = mutableListOf<Component>()
    val links = mutableListOf<Map<Int, String?>>()
    val titles = mutableListOf<Component>()
    val items = mutableMapOf<SlotRef, Any>()

    /** The slot of every item set, in order. */
    val writes = mutableListOf<SlotRef>()
    val pings = mutableListOf<Int>()
    var opened = false
        private set
    var closed = false
        private set
    var playerSlotsRestored = false
        private set
    private var listener: ContainerListener? = null

    fun openDialog(
        layout: DialogLayout,
        title: Component,
        header: Component,
        footer: Component?,
        listener: ContainerListener,
    ) {
        open(layout.entry.cells.size, title, listener)
        setHeader(header)
        footer?.let(::setFooter)
    }

    fun open(
        kind: ContainerKind,
        title: Component,
        listener: ContainerListener,
    ) = open(kind.size, title, listener)

    private fun open(
        size: Int,
        title: Component,
        listener: ContainerListener,
    ) {
        check(!opened) { "FakeContainer opened twice" }
        opened = true
        this.size = size
        this.listener = listener
        titles += title
    }

    override fun setLinks(links: Map<Int, String?>) {
        this.links += links
    }

    override fun setTitle(title: Component) {
        titles += title
    }

    override fun setHeader(header: Component) {
        headers += header
    }

    override fun setFooter(footer: Component) {
        footers += footer
    }

    override fun setItem(
        slot: SlotRef,
        item: Any?,
    ) {
        writes += slot
        if (item == null) items.remove(slot) else items[slot] = item
    }

    override fun stageItem(
        slot: Int,
        item: Any?,
    ) = setItem(SlotRef(SlotArea.CONTAINER, slot), item)

    override fun restorePlayerSlots() {
        playerSlotsRestored = true
    }

    override fun batch(action: () -> Unit) = action()

    override fun ping(id: Int) {
        pings += id
    }

    override fun close() {
        closed = true
        listener = null
    }

    /** Simulates a client click landing on [slot]. */
    fun click(
        slot: SlotRef,
        shift: Boolean = false,
        right: Boolean = false,
    ) {
        listener?.onClick(slot, shift, right)
    }

    fun clickContainer(
        slot: Int,
        shift: Boolean = false,
        right: Boolean = false,
    ) = click(SlotRef(SlotArea.CONTAINER, slot), shift, right)

    /** Simulates a client-initiated close; the container stops listening first. */
    fun clientClose() {
        val listener = listener ?: return
        this.listener = null
        listener.onClose()
    }

    /** Simulates an anvil text-box update. */
    fun input(value: String) {
        listener?.onAnvilInput(value)
    }

    /** Simulates the client sending its settings. */
    fun settingsChange() {
        listener?.onSettingsChange()
    }

    /** Simulates the client answering the latest ping. */
    fun pong() {
        listener?.onPong(pings.last())
    }
}

/** A window view over [manifest]'s window [name], shown through [host]. */
internal abstract class TestView(
    manifest: WindowManifest,
    host: FakeHost,
    name: String = "w",
) : WindowView<Any>(WindowDefinition(manifest, name), host)

/** A HUD view over [manifest]'s HUD [name]. */
internal abstract class TestHud(
    manifest: WindowManifest,
    name: String = "h",
) : HudView(HudDefinition(manifest, name))

/** The hex color of the first text in [component] whose content is [text], or `null` when it has none. */
internal fun colorOf(
    component: Component,
    text: String,
): String? =
    if (component is TextComponent && component.content() == text) {
        component.color()?.asHexString()?.lowercase()
    } else {
        component.children().firstNotNullOfOrNull { colorOf(it, text) }
    }
