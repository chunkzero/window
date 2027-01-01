package com.chunkzero.window.host

import net.kyori.adventure.text.Component
import java.util.Locale

/**
 * The server side of Window for one player: opens containers, builds items, and schedules work.
 *
 * @param I the server's native item type.
 */
public interface WindowHost<I : Any> {
    /** The language this host's player has selected, which their client reports. */
    public val locale: Locale

    /**
     * Opens [kind] titled [title] for this host's player; reports its input to [listener] until closed.
     *
     * The container must be the player's open screen when this returns. If the server refuses to show it (an open
     * listener cancelled or redirected the request), nothing may be left behind: no listener registered and no player
     * slot touched. The host then throws [IllegalStateException]. A cancelled open leaves the player's current screen
     * untouched; a redirected one has already replaced it, and that screen reported `onClose`.
     *
     * @throws IllegalStateException if the container could not be opened.
     */
    public fun open(
        kind: ContainerKind,
        title: Component,
        listener: ContainerListener,
    ): OpenContainer<I>

    /**
     * Opens a dialog of [layout] for this host's player, with [title] in its first body, [header] as its title, and
     * [footer] on its exit button, which is `null` for a blank one. It must be the player's open screen when this
     * returns, under the same rules as [open].
     *
     * A dialog has one container slot per cell and no player slots. Its clicks are never shifted or right clicks. The
     * client shows it once the changes made in the same tick are in it, and later ones at the end of their tick.
     *
     * @throws IllegalStateException if the dialog could not be opened.
     */
    public fun openDialog(
        layout: DialogLayout,
        title: Component,
        header: Component,
        footer: Component?,
        listener: ContainerListener,
    ): OpenDialog<I>

    /** Builds an item Window renders itself. */
    public fun item(item: WindowItem): I

    /**
     * [item] with what [change] makes of its tooltip, and otherwise the same. Where the item hid its tooltip, or
     * [change] returns one without [more][ItemTooltip.hasMore], the client shows nothing but the text [change] returns.
     * An empty item stays as it is.
     */
    public fun changeTooltip(
        item: I,
        change: (ItemTooltip) -> ItemTooltip,
    ): I

    /** Runs [task] once on the next tick that serves this host's player. */
    public fun scheduleNextTick(task: Runnable)
}
