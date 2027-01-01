package com.chunkzero.window.minestom.internal

import com.chunkzero.window.SlotArea
import com.chunkzero.window.SlotRef
import com.chunkzero.window.host.ContainerListener
import com.chunkzero.window.host.DialogLayout
import com.chunkzero.window.host.OpenDialog
import net.kyori.adventure.text.Component
import net.minestom.server.entity.Player
import net.minestom.server.event.EventFilter
import net.minestom.server.event.EventNode
import net.minestom.server.event.player.PlayerCustomClickEvent
import net.minestom.server.event.player.PlayerDeathEvent
import net.minestom.server.event.player.PlayerPacketEvent
import net.minestom.server.event.player.PlayerSettingsChangeEvent
import net.minestom.server.event.player.PlayerSpawnEvent
import net.minestom.server.event.trait.PlayerEvent
import net.minestom.server.inventory.Inventory
import net.minestom.server.inventory.InventoryType
import net.minestom.server.inventory.click.Click
import net.minestom.server.item.ItemStack
import net.minestom.server.network.packet.client.common.ClientPongPacket
import net.minestom.server.network.packet.server.common.PingPacket
import net.minestom.server.network.packet.server.common.ShowDialogPacket
import net.minestom.server.network.packet.server.play.BundlePacket
import net.minestom.server.network.packet.server.play.CloseWindowPacket
import java.security.SecureRandom

/**
 * A dialog open for [player], reporting its input through a child of the player's event node.
 *
 * To the server it is the player's open inventory ([DialogScreen]), so that it and inventories replace each other, and
 * open and close events treat it like one. The client gets no inventory, only pages: one at the end of each tick in
 * which the page changed.
 *
 * Escape and the exit button both run the page's exit action, which closes the inventory. That always sends the client
 * a close, which takes the dialog away after a click on the button and also when a page crossed with Escape and opened
 * it again. Nothing of a closed dialog reaches the client after it.
 */
internal class MinestomDialog private constructor(
    private val player: Player,
    private val layout: DialogLayout,
    private var title: Component,
    private var header: Component,
    private var footer: Component?,
    private val screen: DialogScreen,
) : OpenDialog<ItemStack> {
    private val clicks = DialogClicks(RANDOM.nextLong())
    private val stacks = Array(layout.entry.cells.size) { ItemStack.AIR }
    private var links: Map<Int, String?> = emptyMap()
    private var sent: DialogPage? = null
    private var sendScheduled = false
    private var node: EventNode<PlayerEvent>? = null

    override val size: Int
        get() = stacks.size

    override fun setTitle(title: Component) {
        this.title = title
        scheduleSend()
    }

    override fun setHeader(header: Component) {
        this.header = header
        scheduleSend()
    }

    override fun setFooter(footer: Component) {
        this.footer = footer
        scheduleSend()
    }

    override fun setLinks(links: Map<Int, String?>) {
        this.links = links
        scheduleSend()
    }

    override fun setItem(
        slot: SlotRef,
        item: ItemStack?,
    ) {
        require(slot.area == SlotArea.CONTAINER) { "A dialog has no player slots" }
        stageItem(slot.index, item)
        scheduleSend()
    }

    override fun stageItem(
        slot: Int,
        item: ItemStack?,
    ) {
        stacks[slot] = item ?: ItemStack.AIR
    }

    override fun restorePlayerSlots() = Unit

    override fun batch(action: () -> Unit) = action()

    override fun ping(id: Int) = player.sendPacket(PingPacket(id))

    override fun close() {
        if (stopListening()) player.closeInventory()
    }

    private fun scheduleSend() {
        if (sendScheduled || node == null) return
        sendScheduled = true
        player.scheduler().scheduleEndOfTick {
            sendScheduled = false
            send()
        }
    }

    private fun send() {
        if (node == null) return
        val page = DialogPage(title, header, footer, stacks.toList(), links)
        if (page == sent) return
        val show = ShowDialogPacket(dialog(layout, page, clicks))
        val covered = screen.covered
        if (covered != null) {
            // The client would return to the screen under the dialog when Escape closes it.
            player.sendPacket(BundlePacket())
            player.sendPacket(CloseWindowPacket(covered))
            player.sendPacket(show)
            player.sendPacket(BundlePacket())
            screen.covered = null
        } else {
            player.sendPacket(show)
        }
        sent = page
    }

    private fun listen(listener: ContainerListener) {
        val node = EventNode.type("window-dialog-${screen.windowId}", EventFilter.PLAYER)
        node.addListener(PlayerCustomClickEvent::class.java) { event ->
            when (val cell = clicks.cell(event.key, event.payload)) {
                DialogClicks.EXIT -> player.closeInventory()
                in stacks.indices -> listener.onClick(SlotRef(SlotArea.CONTAINER, cell!!), shift = false, right = false)
                else -> Unit
            }
        }
        // Its client drops the screen when it dies or changes world, and only tells the server of inventories.
        val instance = player.instance
        node.addListener(PlayerDeathEvent::class.java) { player.closeInventory() }
        node.addListener(PlayerSpawnEvent::class.java) { if (it.instance != instance) player.closeInventory() }
        node.addListener(PlayerSettingsChangeEvent::class.java) { listener.onSettingsChange() }
        node.addListener(PlayerPacketEvent::class.java) { event ->
            (event.packet as? ClientPongPacket)?.let { listener.onPong(it.id()) }
        }
        player.eventNode().addChild(node)
        this.node = node
        screen.onViewerRemoved = { if (stopListening()) listener.onClose() }
    }

    /** Removes the event node; false when it was already removed. */
    private fun stopListening(): Boolean {
        val node = node ?: return false
        this.node = null
        screen.onViewerRemoved = null
        player.eventNode().removeChild(node)
        return true
    }

    companion object {
        private val RANDOM = SecureRandom()

        /**
         * Opens a dialog for [player], then listens.
         *
         * @throws IllegalStateException if an open listener cancelled or redirected the open.
         */
        fun open(
            player: Player,
            layout: DialogLayout,
            title: Component,
            header: Component,
            footer: Component?,
            listener: ContainerListener,
        ): MinestomDialog {
            val open = player.openInventory
            val screen = DialogScreen(if (open is DialogScreen) open.covered else open?.windowId?.toInt() ?: 0)
            check(player.openInventory(screen) && player.openInventory === screen) {
                "Opening a dialog for ${player.username} was cancelled or redirected by an inventory open listener"
            }
            return MinestomDialog(player, layout, title, header, footer, screen).also {
                it.listen(listener)
                it.scheduleSend()
            }
        }
    }
}

/** The server's stand-in for a dialog among inventories. It sends its viewer nothing but the packet closing it. */
private class DialogScreen(
    /** The window id of what the client still shows from before this dialog, or 0; `null` if that is a dialog. */
    var covered: Int?,
) : Inventory(InventoryType.CHEST_1_ROW, Component.empty()) {
    /** Runs after the player stopped viewing this screen, whether it closed or another inventory replaces it. */
    var onViewerRemoved: (() -> Unit)? = null

    override fun addViewer(player: Player): Boolean = viewers.add(player)

    override fun removeViewer(player: Player): Boolean {
        if (!super.removeViewer(player)) return false
        onViewerRemoved?.invoke()
        return true
    }

    override fun update(player: Player) = Unit

    override fun handleClick(
        player: Player,
        click: Click,
    ): Boolean = false
}
