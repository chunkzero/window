package com.chunkzero.window.multistom

import com.chunkzero.window.ExperimentalFullscreenApi
import com.chunkzero.window.FullscreenDefinition
import com.chunkzero.window.host.FullscreenHost
import com.chunkzero.window.host.FullscreenListener
import com.chunkzero.window.host.OpenFullscreen
import com.chunkzero.window.multistom.internal.MultistomFullscreen
import net.kyori.adventure.text.Component
import net.minestom.server.entity.Player

/**
 * The Multistom [FullscreenHost] for [player]. Hosts are equal when they share a player.
 *
 * While a full-screen window is open, the server keeps the player in spectator mode and tells only their client it is
 * in survival, so clicks and the scroll wheel reach the server. The player listens on a child of their event node, and
 * scheduled work runs on their scheduler, so change Window state for this player from the thread that ticks them. Work
 * scheduled after they left is dropped.
 *
 * A player who disconnects, which includes moving to a session of another process, gets their game mode, abilities, and
 * position back during `PlayerDisconnectEvent`. Listeners added directly to the process's event handler run before
 * that, so save players from a listener on a child node of it or once they were removed.
 */
@ExperimentalFullscreenApi
public class MultistomFullscreenHost(
    public val player: Player,
) : FullscreenHost {
    override fun open(
        definition: FullscreenDefinition,
        content: Component,
        listener: FullscreenListener,
    ): OpenFullscreen = MultistomFullscreen.open(player, definition, content, listener)

    override fun scheduleNextTick(task: Runnable) {
        // Multistom closes a player's scheduler once they leave, and a closed scheduler throws.
        val scheduler = player.scheduler()
        if (!scheduler.isClosed) scheduler.scheduleNextTick(task)
    }

    override fun equals(other: Any?): Boolean = other is MultistomFullscreenHost && other.player == player

    override fun hashCode(): Int = player.hashCode()
}
