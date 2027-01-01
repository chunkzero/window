package com.chunkzero.window.minestom

import com.chunkzero.window.WindowDefinition
import com.chunkzero.window.WindowScope
import com.chunkzero.window.WindowSession
import com.chunkzero.window.WindowView
import com.chunkzero.window.manifest.Align
import com.chunkzero.window.manifest.CollectionEntry
import com.chunkzero.window.manifest.DialogBodyEntry
import com.chunkzero.window.manifest.DialogCellEntry
import com.chunkzero.window.manifest.DialogCountEntry
import com.chunkzero.window.manifest.DialogEntry
import com.chunkzero.window.manifest.DialogFooterEntry
import com.chunkzero.window.manifest.DialogHeaderEntry
import com.chunkzero.window.manifest.HitboxEntry
import com.chunkzero.window.manifest.LayerEntry
import com.chunkzero.window.manifest.LayerKind
import com.chunkzero.window.manifest.RegionEntry
import com.chunkzero.window.manifest.SlotAreaEntry
import com.chunkzero.window.manifest.SlotEntry
import com.chunkzero.window.manifest.SlotRefEntry
import com.chunkzero.window.manifest.SurfaceEntry
import com.chunkzero.window.manifest.TooltipEntry
import com.chunkzero.window.manifest.WindowEntry
import com.chunkzero.window.manifest.WindowManifest
import io.kotest.assertions.throwables.shouldThrow
import io.kotest.core.spec.style.StringSpec
import io.kotest.matchers.collections.shouldBeEmpty
import io.kotest.matchers.nulls.shouldNotBeNull
import io.kotest.matchers.shouldBe
import io.kotest.matchers.shouldNotBe
import io.kotest.matchers.string.shouldContain
import io.kotest.matchers.types.shouldBeInstanceOf
import net.kyori.adventure.nbt.BinaryTag
import net.kyori.adventure.nbt.CompoundBinaryTag
import net.kyori.adventure.nbt.StringBinaryTag
import net.kyori.adventure.text.Component
import net.kyori.adventure.text.TextComponent
import net.kyori.adventure.text.event.ClickEvent
import net.minestom.server.MinecraftServer
import net.minestom.server.adventure.MinestomAdventure
import net.minestom.server.component.DataComponents
import net.minestom.server.dialog.Dialog
import net.minestom.server.dialog.DialogAction
import net.minestom.server.dialog.DialogBody
import net.minestom.server.event.EventDispatcher
import net.minestom.server.event.player.PlayerCustomClickEvent
import net.minestom.server.inventory.Inventory
import net.minestom.server.inventory.InventoryType
import net.minestom.server.item.ItemStack
import net.minestom.server.item.Material
import net.minestom.server.network.packet.server.common.ShowDialogPacket
import net.minestom.server.network.packet.server.play.CloseWindowPacket
import net.minestom.server.network.packet.server.play.OpenWindowPacket

class MinestomDialogTest :
    StringSpec({
        "the first page holds everything rendered in the tick it opened" {
            val client = Client()
            client.open()

            client.pages.shouldBeEmpty()
            client.tick()

            val page = client.pages.single()
            plain(page.top.contents()) shouldContain "0 sold"
            page.cells.keys shouldBe setOf(0, 1, 2)
            page.models shouldBe listOf("", "minecraft:diamond", "minecraft:diamond")
            plain(page.main.contents()) shouldContain "64"
            plain(page.dialog.action().label()) shouldContain "Leave"
            page.dialog.action().width() shouldBe 100
            page.metadata.pause() shouldBe false
        }

        "a click changes the page once per tick, and an unchanged page is not sent again" {
            val client = Client()
            val view = client.open()
            client.tick()

            client.click(0)
            client.click(0)
            client.tick()
            client.tick()

            view.events shouldBe listOf("buy", "buy")
            client.pages.size shouldBe 2
            plain(
                client.pages
                    .last()
                    .top
                    .contents(),
            ) shouldContain "2 sold"

            view.redraw()
            client.tick()
            client.tick()
            client.pages.size shouldBe 2
        }

        "forged, malformed, and stale clicks do nothing" {
            val client = Client()
            client.open().session.close()
            val view = client.open()
            client.tick()
            val page = client.pages.single()
            val payload = page.payload(0)

            client.send(page, null)
            client.send(page, StringBinaryTag.stringBinaryTag("0"))
            client.send(page, payload.putLong("session", payload.getLong("session") + 1))
            client.send(page, payload.remove("cell"))
            client.send(page, payload.putString("cell", "0"))
            client.send(page, payload.putInt("cell", 3))
            client.send(page, payload.putInt("cell", -2))
            view.events.shouldBeEmpty()

            view.session.close()
            client.send(page, payload)
            client.exit(page)
            view.events shouldBe listOf("close")
        }

        "the exit action closes the window once and always takes the dialog off the client" {
            val client = Client()
            val view = client.open()
            client.tick()
            val page = client.pages.single()

            // The client closes the dialog itself for Escape, but a page sent before it reached the server reopens it.
            view.sold = 9
            client.tick()
            client.tick()
            client.exit(page)
            client.exit(page)
            view.sold = 10
            client.tick()
            client.tick()

            view.events shouldBe listOf("close")
            client.pages.size shouldBe 2
            client.screen shouldBe null
            client.fixture.player.openInventory shouldBe null
        }

        "closing from the server takes the dialog off the client and calls onClose once" {
            val client = Client()
            val view = client.open()
            client.tick()

            view.session.close()
            view.session.close()

            view.events shouldBe listOf("close")
            client.screen shouldBe null
        }

        "a dialog closed in the tick it opened is never shown" {
            val client = Client()
            val view = client.open()
            view.session.close()
            client.tick()

            view.events shouldBe listOf("close")
            client.pages.shouldBeEmpty()
        }

        "a dialog replaces an inventory, which the client has to leave first" {
            val client = Client()
            client.fixture.player.openInventory(Inventory(InventoryType.CHEST_1_ROW, "chest"))
            client.open()
            client.tick()

            client.screen shouldBe client.pages.single()
            client.underDialog shouldBe null
        }

        "an inventory replaces a dialog, which ends once and sends nothing more" {
            val client = Client()
            val view = client.open()
            client.tick()
            val page = client.pages.single()
            view.sold = 3

            client.fixture.player.openInventory(Inventory(InventoryType.CHEST_1_ROW, "chest"))
            client.exit(page)
            client.tick()
            client.tick()

            view.events shouldBe listOf("close")
            client.pages.size shouldBe 1
            client.screen.shouldBeInstanceOf<OpenWindowPacket>()
        }

        "a dialog replaces a dialog without closing the client's screen" {
            val client = Client()
            val first = client.open()
            client.tick()
            val firstPage = client.pages.single()
            val before = client.fixture.packets.size
            val second = client.open()
            client.tick()

            first.events shouldBe listOf("close")
            client.fixture.packets
                .drop(before)
                .filterIsInstance<CloseWindowPacket>()
                .shouldBeEmpty()
            client.click(0, firstPage)
            client.exit(firstPage)
            first.events shouldBe listOf("close")
            second.events.shouldBeEmpty()
            client.click(0)
            second.events shouldBe listOf("buy")
        }

        "a dialog an open listener cancels leaves the current one open" {
            val client = Client()
            val first = client.open()
            client.tick()
            client.fixture.cancelOpensGlobally()

            shouldThrow<IllegalStateException> { client.open() }
            client.click(0)
            client.fixture.close()

            first.events shouldBe listOf("buy")
        }

        "a disconnect closes the window once" {
            val client = Client()
            val view = client.open()
            client.tick()

            client.fixture.disconnect()

            view.events shouldBe listOf("close")
        }

        "a death and a change of world close the window, which the client does without telling" {
            val events =
                listOf<(Client) -> Unit>(
                    { it.fixture.player.kill() },
                    {
                        it.fixture.player
                            .setInstance(MinecraftServer.getInstanceManager().createInstanceContainer())
                            .join()
                    },
                )
            for (event in events) {
                val client = Client()
                val view = client.open()
                client.tick()

                event(client)
                view.events shouldBe listOf("close")
                view.sold = 3
                client.tick()
                client.tick()
                client.screen shouldBe null
            }
        }

        "paging buttons swap a collection's items, and empty cells take no clicks" {
            val client = Client()
            val view = client.open()
            client.tick()

            view.page = 1
            client.tick()
            client.tick()

            val page = client.pages.last()
            page.models shouldBe listOf("", "", "")
            page.cells.keys shouldBe setOf(0, 1)
        }

        "a link's cell opens its page, or nothing, and keeps its tooltip" {
            val client = Client()
            val view = client.open(LINKED)
            view.store = "https://example.com"
            client.tick()

            fun hit() =
                client.pages
                    .last()
                    .main
                    .contents()
                    .children()
                    .first { it.hoverEvent() != null }
            hit().clickEvent() shouldBe ClickEvent.openUrl("https://example.com")
            val page = client.pages.last()
            page.cells.keys shouldBe setOf(0, 2)

            view.store = null
            client.tick()
            client.tick()
            hit().clickEvent() shouldBe null

            client.send(page, page.payload(0).putInt("cell", 1))
            view.events.shouldBeEmpty()
        }

        "a cell's tooltip is its stack's, and a stack that hides it has none" {
            val client = Client()
            val view = client.open()
            client.tick()

            val cells = client.pages.single().cells
            cells.getValue(0).hoverEvent() shouldNotBe null
            cells.getValue(1).hoverEvent() shouldBe view.stock(1).asHoverEvent()
        }
    })

/** Plays the client's part: what its screen shows after the packets so far, and its clicks. */
private class Client {
    val fixture = MinestomFixture()

    val pages: List<Page>
        get() = fixture.packets.filterIsInstance<ShowDialogPacket>().map(::Page)

    /** The open screen: a [Page], the packet of an inventory, or `null`. */
    val screen: Any?
        get() = screens().lastOrNull()

    /** The screen the client returns to when the player closes the dialog. */
    val underDialog: Any?
        get() = screens().dropLast(1).lastOrNull()

    private fun screens(): List<Any> =
        fixture.packets.fold(emptyList()) { screens, packet ->
            when (packet) {
                is OpenWindowPacket -> listOf(packet)
                is CloseWindowPacket -> emptyList()
                is ShowDialogPacket -> screens.filter { it !is Page } + Page(packet)
                else -> screens
            }
        }

    fun open(manifest: WindowManifest = DIALOG): MarketView =
        MarketView(fixture.host, manifest).also { it.session = it.open() }

    fun tick() = fixture.tick()

    fun click(
        cell: Int,
        page: Page = pages.last(),
    ) = send(page, page.payload(cell))

    fun exit(page: Page) = send(page, (page.exit.payload() as CompoundBinaryTag))

    fun send(
        page: Page,
        payload: BinaryTag?,
    ) = EventDispatcher.call(PlayerCustomClickEvent(fixture.player, page.exit.key(), payload))
}

private data class Page(
    val packet: ShowDialogPacket,
) {
    val dialog = packet.dialog() as Dialog.Notice
    val metadata = dialog.metadata()
    val exit = dialog.action().action() as DialogAction.Custom
    val top = metadata.body()[0] as DialogBody.PlainMessage
    private val item = metadata.body()[1] as DialogBody.Item
    val main = item.description()!!
    val models = item.itemStack().get(DataComponents.CUSTOM_MODEL_DATA)!!.strings()

    /** The hit text of each cell, by the cell its click names. */
    val cells: Map<Int, Component> =
        (hits(top.contents()) + hits(main.contents()))
            .filter { it.clickEvent()?.payload() is ClickEvent.Payload.Custom }
            .associateBy { payload(it).getInt("cell") }

    fun payload(cell: Int): CompoundBinaryTag = payload(cells.getValue(cell))

    private fun payload(hit: Component): CompoundBinaryTag {
        val custom = hit.clickEvent().shouldNotBeNull().payload() as ClickEvent.Payload.Custom
        return MinestomAdventure.unwrapNbt(custom.nbt()!!) as CompoundBinaryTag
    }

    private fun hits(text: Component): List<Component> =
        listOfNotNull(text.takeIf { it.clickEvent() != null }) + text.children().flatMap(::hits)
}

private fun plain(text: Component): String =
    (text as? TextComponent)?.content().orEmpty() + text.children().joinToString("", transform = ::plain)

private class MarketView(
    host: MinestomHost,
    private val manifest: WindowManifest,
) : WindowView<ItemStack>(WindowDefinition(manifest, "market"), host) {
    val events = mutableListOf<String>()
    lateinit var session: WindowSession
    var sold by state(0)
    var page by state(0)
    var store by state<String?>(null)

    fun stock(cell: Int): ItemStack = ItemStack.of(Material.DIAMOND, if (cell == 2) 64 else 1)

    fun redraw() = refresh()

    override fun WindowScope<ItemStack>.bind() {
        slot("sold") { Component.text("$sold sold") }
        slot("leave") { Component.text("Leave") }
        button("buy") {
            events += "buy"
            sold++
        }
        if (manifest == LINKED) link("store") { store }
        collectionItem("stock") { index ->
            when {
                page == 0 -> stock(index + 1)
                index == 0 -> ItemStack.of(Material.DIRT)
                else -> null
            }
        }
    }

    override fun onClose() {
        events += "close"
    }
}

/** A region with a tooltip above the gap, and two cells of a collection below it. */
private val DIALOG: WindowManifest =
    run {
        fun slot(x: Int) = SlotEntry(x, 0, 20, Align.LEFT, "window:y0", "#ffffff", shadow = false)

        fun ref(index: Int) = SlotRefEntry(SlotAreaEntry.CONTAINER, index)
        val stock =
            DialogCellEntry(
                x = 10,
                y = 40,
                width = 24,
                height = 24,
                lead = "",
                hit = "b",
                models = listOf("minecraft:diamond"),
                count = DialogCountEntry(right = 60, font = "window:y0"),
            )
        val dialog =
            DialogEntry(
                top = DialogBodyEntry(398, "t"),
                main = DialogBodyEntry(395, "m"),
                scene = "window:dialog/market",
                cells =
                    listOf(
                        DialogCellEntry(0, 0, 60, 16, "", "a", above = true),
                        stock,
                        stock.copy(x = 50, hit = "c"),
                    ),
                header = DialogHeaderEntry(origin = listOf(0, -20), end = "e", static = "h"),
                footer =
                    DialogFooterEntry(
                        width = 100,
                        origin = listOf(194, 182),
                        layers = listOf(LayerEntry(LayerKind.SLOT, "leave")),
                    ),
            )
        val buy =
            RegionEntry(
                x = 0,
                y = 0,
                width = 60,
                height = 16,
                slots = listOf(ref(0)),
                action = "buy",
                hitbox = HitboxEntry(tooltip = TooltipEntry("Buy")),
            )
        val window =
            WindowEntry(
                surface = SurfaceEntry("dialog", "dialog", listOf(388, 170), listOf(-1, 4), dialog),
                static = "s",
                slots = mapOf("sold" to slot(0), "leave" to slot(184)),
                regions = mapOf("buy" to buy),
                collections = mapOf("stock" to CollectionEntry(listOf(ref(1), ref(2)), action = false)),
                layers = listOf(LayerEntry(LayerKind.SLOT, "sold")),
            )
        val advances = (' '..'~').associate { it.toString() to 6 }
        val spacers = (0..10).flatMap { listOf(0xF0000 + it to (1 shl it), 0xF0010 + it to -(1 shl it)) }.toMap()
        WindowManifest(
            version = WindowManifest.VERSION,
            namespace = "window",
            font = "window:ui",
            spacers = spacers,
            textAdvances = advances,
            windows = mapOf("market" to window),
        )
    }

/** [DIALOG] with a link on the first cell of the collection. */
private val LINKED: WindowManifest =
    DIALOG.copy(
        windows =
            DIALOG.windows.mapValues { (_, window) ->
                val cell = listOf(SlotRefEntry(SlotAreaEntry.CONTAINER, 1))
                val store = RegionEntry(0, 0, 1, 1, slots = cell, fillSlots = emptyList(), link = "store")
                window.copy(regions = window.regions + ("store" to store))
            },
    )
