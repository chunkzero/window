package com.chunkzero.window.minestom

import com.chunkzero.window.host.ContainerKind
import com.chunkzero.window.host.ContainerListener
import com.chunkzero.window.host.DialogLayout
import com.chunkzero.window.host.ItemTooltip
import com.chunkzero.window.host.OpenContainer
import com.chunkzero.window.host.OpenDialog
import com.chunkzero.window.host.WindowHost
import com.chunkzero.window.host.WindowItem
import com.chunkzero.window.minestom.internal.MinestomContainer
import com.chunkzero.window.minestom.internal.MinestomDialog
import com.chunkzero.window.minestom.internal.itemStack
import com.chunkzero.window.minestom.internal.withTooltip
import net.kyori.adventure.text.Component
import net.minestom.server.entity.Player
import net.minestom.server.item.ItemStack
import java.util.Locale

/**
 * The Minestom [WindowHost] for [player]. Hosts are equal when they share a player.
 *
 * Containers listen on a child of the player's event node, and scheduled work runs on the player's scheduler, so
 * Window state for this player must be changed from the thread that ticks the player.
 */
public class MinestomHost(
    public val player: Player,
) : WindowHost<ItemStack> {
    override val locale: Locale
        get() = player.locale

    override fun open(
        kind: ContainerKind,
        title: Component,
        listener: ContainerListener,
    ): OpenContainer<ItemStack> = MinestomContainer.open(player, kind, title, listener)

    override fun openDialog(
        layout: DialogLayout,
        title: Component,
        header: Component,
        footer: Component?,
        listener: ContainerListener,
    ): OpenDialog<ItemStack> = MinestomDialog.open(player, layout, title, header, footer, listener)

    override fun item(item: WindowItem): ItemStack = itemStack(item)

    override fun changeTooltip(
        item: ItemStack,
        change: (ItemTooltip) -> ItemTooltip,
    ): ItemStack = item.withTooltip(change)

    override fun scheduleNextTick(task: Runnable) {
        player.scheduler().scheduleNextTick(task)
    }

    override fun equals(other: Any?): Boolean = other is MinestomHost && other.player == player

    override fun hashCode(): Int = player.hashCode()
}
