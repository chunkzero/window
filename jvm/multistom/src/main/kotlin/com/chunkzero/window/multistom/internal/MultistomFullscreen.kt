package com.chunkzero.window.multistom.internal

import com.chunkzero.window.ExperimentalFullscreenApi
import com.chunkzero.window.FullscreenDefinition
import com.chunkzero.window.host.FullscreenListener
import com.chunkzero.window.host.OpenFullscreen
import com.chunkzero.window.manifest.FullscreenMode
import net.kyori.adventure.text.Component
import net.minestom.server.component.DataComponents
import net.minestom.server.coordinate.Pos
import net.minestom.server.coordinate.Vec
import net.minestom.server.entity.Entity
import net.minestom.server.entity.EntityType
import net.minestom.server.entity.GameMode
import net.minestom.server.entity.Metadata
import net.minestom.server.entity.MetadataDef
import net.minestom.server.entity.Player
import net.minestom.server.entity.PlayerHand
import net.minestom.server.entity.attribute.Attribute
import net.minestom.server.entity.metadata.display.AbstractDisplayMeta
import net.minestom.server.entity.metadata.display.TextDisplayMeta
import net.minestom.server.entity.metadata.other.InteractionMeta
import net.minestom.server.event.EventFilter
import net.minestom.server.event.EventNode
import net.minestom.server.event.player.PlayerCustomClickEvent
import net.minestom.server.event.player.PlayerDeathEvent
import net.minestom.server.event.player.PlayerDisconnectEvent
import net.minestom.server.event.player.PlayerGameModeChangeEvent
import net.minestom.server.event.player.PlayerMoveEvent
import net.minestom.server.event.player.PlayerPacketEvent
import net.minestom.server.event.player.PlayerPacketOutEvent
import net.minestom.server.event.player.PlayerSpawnEvent
import net.minestom.server.event.player.PlayerTickEvent
import net.minestom.server.item.ItemStack
import net.minestom.server.item.Material
import net.minestom.server.item.component.TooltipDisplay
import net.minestom.server.network.packet.client.play.ClientAnimationPacket
import net.minestom.server.network.packet.client.play.ClientAttackPacket
import net.minestom.server.network.packet.client.play.ClientCloseWindowPacket
import net.minestom.server.network.packet.client.play.ClientHeldItemChangePacket
import net.minestom.server.network.packet.client.play.ClientInputPacket
import net.minestom.server.network.packet.client.play.ClientInteractEntityPacket
import net.minestom.server.network.packet.client.play.ClientPlayerAbilitiesPacket
import net.minestom.server.network.packet.client.play.ClientPlayerActionPacket
import net.minestom.server.network.packet.client.play.ClientPlayerBlockPlacementPacket
import net.minestom.server.network.packet.client.play.ClientPlayerPositionAndRotationPacket
import net.minestom.server.network.packet.client.play.ClientPlayerRotationPacket
import net.minestom.server.network.packet.client.play.ClientUseItemPacket
import net.minestom.server.network.packet.server.ServerPacket
import net.minestom.server.network.packet.server.common.ClearDialogPacket
import net.minestom.server.network.packet.server.common.ShowDialogPacket
import net.minestom.server.network.packet.server.play.AcknowledgeBlockChangePacket
import net.minestom.server.network.packet.server.play.ChangeGameStatePacket
import net.minestom.server.network.packet.server.play.CloseWindowPacket
import net.minestom.server.network.packet.server.play.DestroyEntitiesPacket
import net.minestom.server.network.packet.server.play.EntityAttributesPacket
import net.minestom.server.network.packet.server.play.EntityMetaDataPacket
import net.minestom.server.network.packet.server.play.HeldItemChangePacket
import net.minestom.server.network.packet.server.play.OpenWindowPacket
import net.minestom.server.network.packet.server.play.PlayerAbilitiesPacket
import net.minestom.server.network.packet.server.play.PlayerInfoUpdatePacket
import net.minestom.server.network.packet.server.play.PlayerRotationPacket
import net.minestom.server.network.packet.server.play.SetPlayerInventorySlotPacket
import net.minestom.server.network.packet.server.play.SetSlotPacket
import net.minestom.server.network.packet.server.play.SetTimePacket
import net.minestom.server.network.packet.server.play.SpawnEntityPacket
import net.minestom.server.network.packet.server.play.StartConfigurationPacket
import net.minestom.server.network.packet.server.play.UpdateHealthPacket
import net.minestom.server.network.packet.server.play.WindowItemsPacket
import net.minestom.server.registry.RegistryKey
import net.minestom.server.tag.Tag
import net.minestom.server.world.clock.WorldClock
import org.slf4j.LoggerFactory

/**
 * A full-screen window shown to [player] as a client-only text display at their eye, reporting their input through a
 * child of their event node.
 *
 * The server keeps the player in spectator mode, pinned at their position facing yaw and pitch 0. Their client alone is
 * told it is in survival, flying at zero speed, so the scroll wheel and number keys change the held slot, which is
 * reported as steps and never applied to the server's player. A client-only interaction entity encloses the eye, so
 * every left click attacks it without a miss cooldown, and every right click interacts with it once, with the main hand.
 *
 * The HUD is hidden: the hotbar holds blank items, which also hide the hand, and the client's world age is held
 * negative, which the pack's GUI shader reads as "clip the bottom-centre HUD strip". So the hearts fit that strip, the
 * client is told its max health is at most the canvas's `hudMaxHealth` and its absorption is 0. While the server has a
 * container open, the client gets the real world age back and its real hotbar so the strip and slots show. The text
 * prompt's dialog is a client screen rather than a server container, so it keeps the HUD hidden and the hotbar blank.
 * The keyboard prompt's anvil is a server container, but not one the player sees: while it is open the client gets the
 * prompt's world age band, which also hides the anvil, and blanks in every inventory slot the anvil would show.
 *
 * While the window is open, a server update to the game mode, abilities, hotbar, time, max health, or absorption passes
 * through unchanged and is followed by a packet that puts the hidden state back. Replacing the update instead would
 * queue the replacement behind every packet already waiting, such as an older hotbar snapshot overwriting a newer
 * slot. The follow-ups run on the connection's writer thread, so [lock] guards the lifecycle and container state:
 * once the window stops, none can enqueue a packet after the restoring ones.
 *
 * The client advances every world clock by the world age delta of each time packet before applying the packet's clock
 * snapshots, so every packet that changes the world age carries the real clock values, or the hidden age would move
 * the clocks with it.
 *
 * The window ends, restoring the player where they died, when they die, so the respawn that follows finds a client
 * with nothing left to lose. It also ends when they spawn into a different instance than the one it opened in, or into
 * the same one after a configuration phase, since the client then drops its client-only entities and camera. A window
 * opened by a spawn listener is in the spawn's instance and stays open.
 *
 * It ends as well once the server has moved them off the anchor, which a teleport does and their own movement cannot.
 * A player anywhere but the anchor is where the server put them, so they are left there instead of being returned to
 * the start. A riding player follows their vehicle, which does not end the window.
 *
 * In horse mode, [MultistomFullscreenHorse] also locks the view. The client then draws no hearts, since its camera is
 * not a player, so their max health and absorption are left alone.
 *
 * A prompt's callback runs on the player's thread after the state it reports has changed, never under [lock]: the server
 * taking the dialog or anvil off the client cancels it on the next tick, and a window ending cancels it once the player
 * is restored, just before [FullscreenListener.onClose].
 */
@OptIn(ExperimentalFullscreenApi::class)
internal class MultistomFullscreen private constructor(
    private val player: Player,
    definition: FullscreenDefinition,
    private val listener: FullscreenListener,
) : OpenFullscreen {
    private val canvas = definition.canvas
    private val blank =
        ItemStack
            .builder(Material.PAPER)
            .set(DataComponents.ITEM_MODEL, definition.blankItemModel.asString())
            .set(DataComponents.CUSTOM_NAME, Component.empty())
            .set(DataComponents.TOOLTIP_DISPLAY, TooltipDisplay(true, emptySet()))
            .build()
    private val gameMode = player.gameMode
    private val allowFlying = player.isAllowFlying
    private val flying = player.isFlying
    private val invulnerable = player.isInvulnerable
    private val instantBreak = player.isInstantBreak
    private val flyingSpeed = player.flyingSpeed
    private val position = player.position
    private val anchor = position.withView(0f, 0f)
    private val display = Entity(player.process(), EntityType.TEXT_DISPLAY)
    private val clickTarget = Entity(player.process(), EntityType.INTERACTION)
    private val node = EventNode.type("window-fullscreen", EventFilter.PLAYER)
    private val abilities = PlayerAbilitiesPacket(ABILITY_FLAGS, 0f, WALKING_SPEED)
    private val lock = Any()
    private var open = false
    private val instance = player.instance

    /** Whether the server's latest game mode change while the window is open was to spectator mode, the window's own. */
    private var serverSpectator = false

    /** The id of the teleport that faces the client to the canvas centre. */
    private var openingTeleport = 0

    /** Whether the client has confirmed [openingTeleport]; until then it reports where it looked before opening. */
    private val aimed get() = player.lastReceivedTeleportId >= openingTeleport

    /** Whether the server has sent the client into a configuration phase, which the next spawn ends. */
    @Volatile
    private var configuring = false
    private val horse =
        if (definition.surface.mode == FullscreenMode.HORSE) {
            MultistomFullscreenHorse(player, checkNotNull(canvas.horse) { "The pack has no horse for horse mode" })
        } else {
            null
        }

    /** The held slot the client has selected, which held-slot changes are measured from. Requires [lock]. */
    private var clientSlot = player.heldSlot.toInt()
    private val textPrompt =
        MultistomTextPrompt(player, blank, ::sendHiddenTime) {
            whileOpen {
                if (!containerOpen) {
                    player.inventory.update(player)
                    blankHotbar()
                }
            }
        }

    /** The window id of the server container the client has open, or [NO_CONTAINER]. */
    private var containerWindowId = NO_CONTAINER
    private val containerOpen get() = containerWindowId != NO_CONTAINER

    /** Changes whenever a container opens or closes, so a callback deferred past a tick can tell it is outdated. */
    private var containerGeneration = 0

    override val latencyMillis: Int
        get() = player.latency

    override val isOpen: Boolean
        get() = synchronized(lock) { open }

    override fun show(content: Component) {
        whileOpen {
            display.editEntityMeta(TextDisplayMeta::class.java) { it.text = content }
            player.sendPacket(display.metadataPacket)
        }
    }

    override fun turn(
        yaw: Float,
        pitch: Float,
    ) {
        player.sendPacket(PlayerRotationPacket(yaw, true, pitch, true))
    }

    override val promptOpen: Boolean
        get() = textPrompt.current != null

    override fun promptText(
        initial: String,
        onEdit: (String) -> Unit,
        onDone: (String?) -> Unit,
    ) {
        if (isOpen) textPrompt.openKeyboard(initial, onEdit, onDone) else onDone(null)
    }

    override fun promptTextDialog(
        title: Component,
        initial: String,
        onDone: (String?) -> Unit,
    ) {
        if (isOpen) textPrompt.openDialog(title, initial, onDone) else onDone(null)
    }

    override fun close() {
        if (!stop()) return
        try {
            restore()
        } finally {
            textPrompt.cancel()
        }
    }

    private fun start(content: Component) {
        check(!player.hasTag(ACTIVE)) { "${player.username} already has a full-screen window open" }
        checkNotNull(instance) { "${player.username} is in no instance" }
        // Nothing would end a window opened by a callback of the one their disconnect just closed.
        check(player.isOnline) { "${player.username} has disconnected" }
        check(!player.isDead) { "${player.username} is dead or respawning" }
        check(player.setGameMode(GameMode.SPECTATOR)) {
            "Opening a full-screen window for ${player.username} was cancelled by a game mode listener"
        }
        synchronized(lock) {
            open = true
            containerWindowId = player.openInventory?.windowId?.toInt() ?: NO_CONTAINER
        }
        player.setTag(ACTIVE, true)
        // An item in use, such as food, would otherwise finish under the window.
        player.refreshActiveHand(false, false, false)
        player.clearItemUse()
        player.flyingSpeed = 0f
        player.teleport(anchor)
        openingTeleport = player.lastSentTeleportId
        // The game mode change also updated the client's own tab-list entry, so survival is faked after it. The horse
        // follows, so a spectator client never draws the invisible horse as a translucent ghost.
        player.scheduler().scheduleNextTick {
            whileOpen {
                fakeSurvival()
                horse?.lock(anchor.add(0.0, player.eyeHeight, 0.0))
            }
        }
        spawn(content)
        if (!containerOpen) blankHotbar()
        hideHud()
        listen()
    }

    /**
     * Tells the client alone it is in survival. The game event sets its interaction mode, and its own tab-list entry
     * decides `isSpectator`, which would turn the scroll wheel into a flying speed change. Survival drops the client's
     * flight, so flight is granted again at zero speed.
     */
    private fun fakeSurvival() {
        tellMode(GameMode.SURVIVAL)
        player.sendPacket(abilities)
    }

    /** Tells the client alone that it is in [mode], in its interaction mode and its own tab-list entry. */
    private fun tellMode(mode: GameMode) {
        player.sendPacket(ChangeGameStatePacket(ChangeGameStatePacket.Reason.CHANGE_GAMEMODE, mode.ordinal.toFloat()))
        val entry =
            PlayerInfoUpdatePacket.Entry(
                player.uuid,
                player.username,
                emptyList(),
                false,
                0,
                mode,
                null,
                null,
                0,
                false,
            )
        player.sendPacket(PlayerInfoUpdatePacket(PlayerInfoUpdatePacket.Action.UPDATE_GAME_MODE, entry))
    }

    private fun spawn(content: Component) {
        display.editEntityMeta(TextDisplayMeta::class.java) { meta ->
            meta.text = content
            meta.lineWidth = Int.MAX_VALUE
            meta.backgroundColor = 0
            meta.textOpacity = canvas.markerAlpha.toByte()
            meta.isShadow = false
            meta.alignment = TextDisplayMeta.Alignment.LEFT
            meta.billboardRenderConstraints = AbstractDisplayMeta.BillboardConstraints.FIXED
            meta.setBrightness(15, 15)
            meta.scale = Vec(canvas.displayScale)
            // A zero-sized culling box turns off frustum culling for display entities.
            meta.width = 0f
            meta.height = 0f
        }
        clickTarget.editEntityMeta(InteractionMeta::class.java) { meta ->
            meta.width = CLICK_BOX
            meta.height = CLICK_BOX
        }
        val eye = anchor.add(0.0, player.eyeHeight, 0.0)
        spawn(display, eye)
        spawn(clickTarget, eye.sub(0.0, CLICK_BOX / 2.0, 0.0))
    }

    private fun spawn(
        entity: Entity,
        at: Pos,
    ) {
        player.sendPacket(SpawnEntityPacket(entity.entityId, entity.uuid, entity.entityType, at, 0f, 0, Vec.ZERO))
        player.sendPacket(entity.metadataPacket)
    }

    private fun blankHotbar() {
        blank(0 until HOTBAR_SIZE)
    }

    private fun blank(slots: Iterable<Int>) {
        for (slot in slots) player.sendPacket(SetPlayerInventorySlotPacket(slot, blank))
    }

    private fun hideHud() {
        if (!containerOpen) hideTime(realTime().clocks())
        capMaxHealth()
        if (horse == null) player.sendPacket(EntityMetaDataPacket(player.entityId, mapOf(ABSORPTION to ZERO)))
    }

    /** Sends the HUD band's world age, or the prompt band's while the keyboard's anvil is open. */
    private fun hideTime(clocks: Map<RegistryKey<WorldClock>, SetTimePacket.ClockState>) {
        val age = if (textPrompt.keyboardOpen) canvas.promptWorldAge else canvas.hudHiddenWorldAge
        player.sendPacket(SetTimePacket(age, clocks))
    }

    private fun sendHiddenTime() {
        whileOpen { if (!containerOpen) hideTime(realTime().clocks()) }
    }

    private fun realTime() = player.instance.createTimePacket()

    private fun capMaxHealth() {
        cappedMaxHealth()?.let { player.sendPacket(EntityAttributesPacket(player.entityId, listOf(it))) }
    }

    /**
     * The modifier-free max health the client is told while the HUD is hidden, or `null` when the real one fits or the
     * hearts are not drawn.
     */
    private fun cappedMaxHealth(): EntityAttributesPacket.Property? {
        val cap = canvas.hudMaxHealth.toDouble()
        if (horse != null || player.getAttribute(Attribute.MAX_HEALTH).value <= cap) return null
        return EntityAttributesPacket.Property(Attribute.MAX_HEALTH, cap, emptyList())
    }

    private fun listen() {
        node.addListener(PlayerPacketEvent::class.java, ::onPacket)
        node.addListener(PlayerPacketOutEvent::class.java, ::onPacketOut)
        node.addListener(PlayerMoveEvent::class.java) { event ->
            val next = event.newPosition
            // A player the server moved away moves freely until the tick ends the window.
            if (movedAway()) return@addListener
            if (!next.samePoint(anchor)) event.newPosition = anchor.withView(next.yaw(), next.pitch())
        }
        node.addListener(PlayerCustomClickEvent::class.java, textPrompt::onClick)
        node.addListener(PlayerTickEvent::class.java) { if (movedAway()) end() }
        // The window's own changes happen before it listens and after it stops.
        node.addListener(PlayerGameModeChangeEvent::class.java) { event ->
            if (!event.isCancelled) serverSpectator = event.newGameMode == GameMode.SPECTATOR
        }
        node.addListener(PlayerDisconnectEvent::class.java) { end(connected = false) }
        node.addListener(PlayerDeathEvent::class.java) { end() }
        // The client clears its client-only entities and camera when it changes world.
        node.addListener(PlayerSpawnEvent::class.java) { event ->
            if (event.instance != instance || configuring) end()
        }
        player.eventNode().addChild(node)
    }

    private fun onPacket(event: PlayerPacketEvent) {
        textPrompt.onPacket(event)
        when (val packet = event.packet) {
            is ClientPlayerRotationPacket -> {
                if (aimed) listener.onLook(packet.yaw(), packet.pitch())
            }

            is ClientPlayerPositionAndRotationPacket -> {
                if (aimed) listener.onLook(packet.position().yaw(), packet.position().pitch())
            }

            is ClientAttackPacket -> {
                event.isCancelled = true
                // The client sends a click before the same tick's rotation.
                if (aimed) atEndOfTick(listener::onClick)
            }

            is ClientInteractEntityPacket -> {
                event.isCancelled = true
                // The interaction entity consumes a main-hand use, so the client never tries the off hand.
                if (aimed && packet.hand() == PlayerHand.MAIN) atEndOfTick(listener::onRightClick)
            }

            is ClientHeldItemChangePacket -> {
                event.isCancelled = true
                scroll(packet.slot().toInt())
            }

            // Dropping or swapping hands would resync the real hotbar over the blank items.
            is ClientAnimationPacket -> {
                event.isCancelled = true
            }

            is ClientPlayerActionPacket -> {
                event.isCancelled = true
                // The client already took the dropped blank out of its hotbar, which would show its arm.
                if (packet.status() in DROPS) whileOpen { if (!containerOpen) blankHotbar() }
            }

            // Double-tapping jump stops the client's flight.
            is ClientPlayerAbilitiesPacket -> {
                event.isCancelled = true
                whileOpen { player.sendPacket(abilities) }
            }

            // A right click that misses the interaction entity would use the item the server's player really holds.
            is ClientUseItemPacket -> {
                event.isCancelled = true
                rejectUse(packet.sequence())
            }

            is ClientPlayerBlockPlacementPacket -> {
                event.isCancelled = true
                rejectUse(packet.sequence())
            }

            is ClientCloseWindowPacket -> {
                // Minestom ignores a close for any window but the open one, so a stale close must not hide the HUD.
                whileOpen { if (packet.windowId() == containerWindowId) containerClosed() }
            }

            is ClientInputPacket -> {
                if (packet.shift()) end()
            }

            else -> {}
        }
    }

    /**
     * Undoes what the client predicted for a cancelled use: acknowledging [sequence] restores the blocks it placed, and
     * the inventory resync restores the off-hand item it spent, while the hotbar stays blank.
     */
    private fun rejectUse(sequence: Int) {
        player.sendPacket(AcknowledgeBlockChangePacket(sequence))
        player.inventory.update(player)
    }

    /** Runs [report] after every packet the client sent this tick, in order with the tick's other reports. */
    private fun atEndOfTick(report: () -> Unit) {
        player.scheduler().scheduleEndOfTick { if (isOpen) report() }
    }

    /** Reports the client selecting [slot] as steps the shortest way around the hotbar from the slot it had. */
    private fun scroll(slot: Int) {
        if (slot !in 0 until HOTBAR_SIZE) return
        val steps =
            synchronized(lock) {
                val from = clientSlot
                clientSlot = slot
                Math.floorMod(slot - from + HOTBAR_SIZE / 2, HOTBAR_SIZE) - HOTBAR_SIZE / 2
            }
        if (steps != 0) atEndOfTick { listener.onScroll(steps) }
    }

    /** Keeps the HUD hidden and the client in fake survival after each of the server's own updates. */
    private fun onPacketOut(event: PlayerPacketOutEvent) {
        whileOpen {
            when (val packet = event.packet) {
                is SetTimePacket -> {
                    if (!containerOpen && packet.gameTime() >= 0) hideTime(packet.clocks())
                }

                is EntityAttributesPacket -> {
                    val capped = cappedMaxHealth() ?: return
                    val uncapped = packet.properties().any { it.attribute() == Attribute.MAX_HEALTH && it != capped }
                    if (packet.entityId() == player.entityId && uncapped) capMaxHealth()
                }

                is EntityMetaDataPacket -> {
                    val absorption = packet.entries()[ABSORPTION]?.value()?.takeIf { horse == null }
                    if (packet.entityId() == player.entityId && absorption != null && absorption != 0f) {
                        player.sendPacket(EntityMetaDataPacket(player.entityId, mapOf(ABSORPTION to ZERO)))
                    }
                }

                is ChangeGameStatePacket -> {
                    val changesMode = packet.reason() == ChangeGameStatePacket.Reason.CHANGE_GAMEMODE
                    if (changesMode && packet.value() != GameMode.SURVIVAL.ordinal.toFloat()) fakeSurvival()
                }

                is PlayerInfoUpdatePacket -> {
                    val changesMode = PlayerInfoUpdatePacket.Action.UPDATE_GAME_MODE in packet.actions()
                    if (changesMode &&
                        packet.entries().any { it.uuid() == player.uuid && it.gameMode() != GameMode.SURVIVAL }
                    ) {
                        fakeSurvival()
                    }
                }

                is PlayerAbilitiesPacket -> {
                    if (packet != abilities) player.sendPacket(abilities)
                }

                is HeldItemChangePacket -> {
                    clientSlot = packet.slot().toInt()
                }

                is SetPlayerInventorySlotPacket, is SetSlotPacket, is WindowItemsPacket -> {
                    if (!containerOpen) blank(realSlots(packet))
                }

                is ShowDialogPacket, is ClearDialogPacket -> {
                    textPrompt.onWritten(packet)
                }

                is StartConfigurationPacket -> {
                    configuring = true
                }

                is OpenWindowPacket -> {
                    if (textPrompt.ownsOpen(packet.windowId())) {
                        // The anvil replaces any open container without a close packet.
                        if (containerOpen) {
                            containerWindowId = NO_CONTAINER
                            containerGeneration++
                            hideTime(realTime().clocks())
                        }
                        return
                    }
                    containerWindowId = packet.windowId()
                    containerGeneration++
                    textPrompt.onWritten(packet)
                    player.sendPacket(realTime())
                    // Opening a container does not resync the player inventory, whose hotbar still holds the blanks.
                    player.inventory.update(player)
                }

                is CloseWindowPacket -> {
                    textPrompt.onWritten(packet)
                    // The close packet is sent after this event, so the hidden time must follow it.
                    // Minestom reuses an inventory's window id, so a reopen is told apart by the generation.
                    val window = packet.windowId()
                    val generation = ++containerGeneration
                    player.scheduler().scheduleNextTick {
                        whileOpen {
                            if (generation == containerGeneration && window == containerWindowId) containerClosed()
                        }
                    }
                }

                else -> {}
            }
        }
    }

    /**
     * The player inventory slots [packet] sets to something other than the blank, among those the client shows: the
     * hotbar, or every storage slot while the keyboard's anvil shows them.
     */
    private fun realSlots(packet: ServerPacket): List<Int> {
        val shown = if (textPrompt.keyboardOpen) 0 until STORAGE_SIZE else 0 until HOTBAR_SIZE
        return when {
            packet is SetPlayerInventorySlotPacket && packet.slot() in shown && packet.itemStack() != blank -> {
                listOf(packet.slot())
            }

            packet is SetSlotPacket && packet.windowId() == 0 && inventorySlot(packet.slot().toInt()) in shown &&
                packet.itemStack() != blank -> {
                listOf(inventorySlot(packet.slot().toInt()))
            }

            packet is WindowItemsPacket && packet.windowId() == 0 -> {
                packet
                    .items()
                    .withIndex()
                    .filter { (slot, item) -> inventorySlot(slot) in shown && item != blank }
                    .map { inventorySlot(it.index) }
            }

            else -> {
                emptyList()
            }
        }
    }

    /** The player inventory slot of player-window slot [slot], or -1 for crafting, armor, and the off hand. */
    private fun inventorySlot(slot: Int): Int =
        when (slot) {
            in WINDOW_HOTBAR -> slot - WINDOW_HOTBAR.first
            in WINDOW_MAIN -> slot
            else -> -1
        }

    /** Hides the HUD again once the server's container is gone. Requires [lock]. */
    private fun containerClosed() {
        containerWindowId = NO_CONTAINER
        val generation = ++containerGeneration
        hideTime(realTime().clocks())
        // Closing a container resyncs the real hotbar after this tick's packets, unless another container opened since.
        player.scheduler().scheduleNextTick { whileOpen { if (generation == containerGeneration) blankHotbar() } }
    }

    /** Runs [action] under [lock] unless the window has stopped, so it cannot enqueue a packet after restoring. */
    private inline fun whileOpen(action: () -> Unit) {
        synchronized(lock) { if (open) action() }
    }

    /** Whether the server has moved the player off the anchor; a vehicle carrying them does not count. */
    private fun movedAway() = player.vehicle == null && !player.position.samePoint(anchor)

    /** Ends the window after the player left it, restoring only the server's player when they are not [connected]. */
    private fun end(connected: Boolean = true) {
        if (!stop()) return
        try {
            if (connected) restore() else restorePlayer()
        } finally {
            try {
                textPrompt.cancel()
            } finally {
                listener.onClose()
            }
        }
    }

    /** Stops listening; false when already stopped. */
    private fun stop(): Boolean =
        synchronized(lock) {
            if (!open) return false
            open = false
            player.eventNode().removeChild(node)
            player.removeTag(ACTIVE)
            true
        }

    /** Restores the player and what their client shows. */
    private fun restore() {
        horse?.unlock()
        textPrompt.clear()
        player.sendPacket(DestroyEntitiesPacket(listOf(display.entityId, clickTarget.entityId)))
        restorePlayer()
        player.sendPacket(realTime())
        val maxHealth = player.getAttribute(Attribute.MAX_HEALTH)
        val property = EntityAttributesPacket.Property(Attribute.MAX_HEALTH, maxHealth.baseValue, maxHealth.modifiers())
        player.sendPacket(EntityAttributesPacket(player.entityId, listOf(property)))
        player.sendPacket(player.metadataPacket)
        player.sendPacket(UpdateHealthPacket(player.health, player.food, player.foodSaturation))
        // The server's held slot never followed the client's scrolling, so it is the one to go back to.
        player.setHeldItemSlot(player.heldSlot)
        player.inventory.update(player)
    }

    /** Restores the server's player: their game mode, abilities, and position. */
    private fun restorePlayer() {
        // A mode the server set while the window was open replaces the one it began with.
        val mode = player.gameMode.takeIf { it != GameMode.SPECTATOR || serverSpectator } ?: gameMode
        if (!player.setGameMode(mode)) {
            LOGGER.warn(
                "A game mode listener kept {} in {} instead of {} as their full-screen window closed",
                player.username,
                player.gameMode,
                mode,
            )
            tellMode(player.gameMode)
        }
        if (player.gameMode == gameMode) {
            player.isAllowFlying = allowFlying
            player.isFlying = flying
            player.isInvulnerable = invulnerable
            player.isInstantBreak = instantBreak
        }
        player.flyingSpeed = flyingSpeed
        // Disconnecting during a configuration phase leaves the player in no instance.
        if (player.instance == null) return
        val anchored = player.instance === instance && player.position.samePoint(anchor)
        // A client riding the horse ignores teleports, so a player the server moved is sent their position again.
        player.teleport(if (anchored) position else player.position)
    }

    companion object {
        private val LOGGER = LoggerFactory.getLogger(MultistomFullscreen::class.java)
        private val ACTIVE = Tag.Transient<Boolean>("window:fullscreen")
        private val ABSORPTION = MetadataDef.Player.ADDITIONAL_HEARTS.index()
        private val ZERO = Metadata.Float(0f)
        private val DROPS =
            setOf(ClientPlayerActionPacket.Status.DROP_ITEM, ClientPlayerActionPacket.Status.DROP_ITEM_STACK)
        private const val HOTBAR_SIZE = 9
        private const val NO_CONTAINER = -1

        /** The player inventory's hotbar and main grid. */
        private const val STORAGE_SIZE = 36

        /** The main grid's slots in the player inventory window, after crafting and armor, which match its own. */
        private val WINDOW_MAIN = 9..35

        /** The hotbar's slots in the player inventory window, which follows crafting, armor, and the main grid. */
        private val WINDOW_HOTBAR = 36..44
        private val ABILITY_FLAGS =
            (
                PlayerAbilitiesPacket.FLAG_INVULNERABLE.toInt() or
                    PlayerAbilitiesPacket.FLAG_FLYING.toInt() or
                    PlayerAbilitiesPacket.FLAG_ALLOW_FLYING.toInt()
            ).toByte()
        private const val WALKING_SPEED = 0.1f

        /** The side of the interaction cube centred on the eye. */
        private const val CLICK_BOX = 4f

        /**
         * Shows [definition] drawn by [content] to [player], then listens.
         *
         * @throws IllegalStateException if the player already has a full-screen window open, has disconnected, is dead or
         *   respawning (a respawn listener should open on the next tick), or a game mode listener cancelled the switch to
         *   spectator mode.
         */
        fun open(
            player: Player,
            definition: FullscreenDefinition,
            content: Component,
            listener: FullscreenListener,
        ): MultistomFullscreen = MultistomFullscreen(player, definition, listener).also { it.start(content) }
    }
}
