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

    /** Builds an item Window renders itself. */
    public fun item(item: WindowItem): I

    /** Runs [task] once on the next tick that serves this host's player. */
    public fun scheduleNextTick(task: Runnable)
}
