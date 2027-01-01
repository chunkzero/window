package com.chunkzero.window

import com.chunkzero.window.TestManifests.containerSlot
import com.chunkzero.window.TestManifests.spacerCodepoint
import com.chunkzero.window.host.DialogCell
import com.chunkzero.window.host.WindowItem
import com.chunkzero.window.internal.plainContent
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
import com.chunkzero.window.manifest.SlotEntry
import com.chunkzero.window.manifest.SurfaceEntry
import com.chunkzero.window.manifest.SwitchCaseEntry
import com.chunkzero.window.manifest.SwitchEntry
import com.chunkzero.window.manifest.WindowManifest
import io.kotest.core.spec.style.StringSpec
import io.kotest.matchers.collections.shouldBeEmpty
import io.kotest.matchers.nulls.shouldNotBeNull
import io.kotest.matchers.shouldBe
import io.kotest.matchers.shouldNotBe
import io.kotest.matchers.string.shouldContain
import io.kotest.matchers.string.shouldNotContain
import net.kyori.adventure.key.Key
import net.kyori.adventure.text.Component
import net.kyori.adventure.text.event.ClickEvent

class DialogTest :
    StringSpec({
        "the footer is rendered from its own origin and changes apart from the title" {
            val host = FakeHost()
            val view =
                object : MarketView(host) {
                    var leave by state("Leave")

                    override fun leave() = leave
                }
            view.open()

            val footer = host.container.footers.single()
            // 29px of text centered in the 20px at x 184 start at x 180, 14 left of the origin at 194.
            plainContent(footer) shouldBe "FOOT${spacers(-14)}Leave${spacers(-16)}"
            plainContent(host.container.titles.single()).shouldContain("Note") shouldNotContain "Leave"

            view.leave = "Go"
            host.scheduler.runAll()

            plainContent(host.container.footers.last()) shouldContain "Go"
            host.container.footers.size shouldBe 2
            host.container.titles.size shouldBe 1
        }

        "the header is the dialog's title, which changes apart from the rest and ends with its width" {
            val host = FakeHost()
            val view =
                object : MarketView(host) {
                    var heading by state("Market")

                    override fun heading() = heading
                }
            view.open()

            // 35px of text centered in the 20px at x 144 start at x 137, and advance by 36.
            plainContent(host.container.headers.single()) shouldBe "HEAD${spacers(137)}Market${spacers(-173)}END"
            plainContent(host.container.titles.single()) shouldNotContain "Market"

            view.heading = "Shop"
            host.scheduler.runAll()

            plainContent(host.container.headers.last()) shouldContain "Shop"
            host.container.headers.size shouldBe 2
            host.container.footers.size shouldBe 1
            host.container.titles.size shouldBe 1
        }

        "a dialog has a container slot per cell, which route clicks like a container's" {
            val host = FakeHost()
            val view = MarketView(host)
            view.open()

            host.container.size shouldBe 3
            host.container.items[SlotRef(SlotArea.CONTAINER, 0)] shouldBe
                WindowItem.Hitbox(Key.key("window", "gui/hitbox"), null)
            host.container.clickContainer(0)
            host.container.clickContainer(2)
            host.container.clientClose()

            view.events shouldBe listOf("buy", "stock 1", "close")
        }

        "the texts of a page hold each filled cell's hit text in its body, then the counts, then the body's end" {
            val layout = WindowDefinition(DIALOG, "w").dialog.shouldNotBeNull()
            val click = ClickEvent.custom(Key.key("test", "click"), null)

            val texts =
                layout.compose(
                    Component.text("TITLE"),
                    listOf(DialogCell(click, null, 1), null, DialogCell(click, Component.text("tip"), 64)),
                )

            plainContent(texts.top) shouldBe "TITLE[0]TOP"
            plainContent(texts.main) shouldBe ">[2]${spacers(88)}64${spacers(-100)}MAIN"
            val (lead, hit) = texts.main.children()
            lead.clickEvent() shouldBe null
            hit.clickEvent() shouldBe click
            hit.hoverEvent() shouldNotBe null
        }

        "a line break in a dialog's text is a space" {
            val host = FakeHost()
            val view =
                object : MarketView(host) {
                    override fun leave() = "a\nb"
                }
            view.open()

            plainContent(host.container.footers.single()) shouldContain "a b"
        }

        "only the item models a cell lists select something to draw" {
            val layout = WindowDefinition(DIALOG, "w").dialog.shouldNotBeNull()

            layout.sceneModel(1, "minecraft:diamond") shouldBe "minecraft:diamond"
            layout.sceneModel(1, "minecraft:dirt") shouldBe ""
            layout.sceneModel(0, "window:gui/hitbox") shouldBe ""
        }

        "a link opens its page from every cell on it, and the view is not told of the click" {
            val host = FakeHost()
            val view = LinkView(host)
            view.open()

            host.container.links.last() shouldBe mapOf(0 to "https://example.com/a", 1 to "https://example.com/a")
            host.container.clickContainer(0)
            host.container.clickContainer(1)
            host.container.clickContainer(2)
            view.events shouldBe listOf("buy")

            view.store = "HTTP://example.com"
            host.scheduler.runAll()
            host.container.links.last() shouldBe mapOf(0 to "HTTP://example.com", 1 to "HTTP://example.com")

            for (none in listOf(null, "", "example.com", "ftp://example.com", "https://", "https://example.com/a b")) {
                view.store = "https://example.com"
                host.scheduler.runAll()
                view.store = none
                host.scheduler.runAll()
                host.container.links.last() shouldBe mapOf(0 to null, 1 to null)
            }

            view.open = false
            host.scheduler.runAll()
            host.container.links.last() shouldBe emptyMap()
        }

        "a refused dialog leaves the view closed" {
            val host = FakeHost().apply { refuseOpen = true }
            val view = MarketView(host)

            runCatching { view.open() }.isFailure shouldBe true
            view.events.shouldBeEmpty()
        }
    })

private open class MarketView(
    host: FakeHost,
) : TestView(DIALOG, host) {
    val events = mutableListOf<String>()

    open fun leave(): String = "Leave"

    open fun heading(): String = "Market"

    override fun WindowScope<Any>.bind() {
        slot("note") { Component.text("Note") }
        slot("leave") { Component.text(leave()) }
        slot("heading") { Component.text(heading()) }
        button("buy") { events += "buy" }
        collection("stock", { "item $it" }) { events += "stock ${it.index}" }
    }

    override fun onClose() {
        events += "close"
    }
}

private class LinkView(
    host: FakeHost,
) : TestView(LINKS, host) {
    val events = mutableListOf<String>()
    var store by state<String?>("https://example.com/a")
    var open by state(true)

    override fun WindowScope<Any>.bind() {
        slot("note") { Component.text("Note") }
        slot("leave") { Component.text("Leave") }
        slot("heading") { Component.text("Market") }
        switch("open") { open.toString() }
        link("store") { store }
        button("buy") { events += "buy" }
        collectionItem("stock") { "item $it" }
    }
}

private fun spacers(vararg offsets: Int): String =
    offsets.joinToString("") { offset ->
        var left = offset
        buildString {
            for (advance in TestManifests.spacerMagnitudes.reversed().map { if (offset < 0) -it else it }) {
                while (if (offset < 0) left <= advance else left >= advance) {
                    appendCodePoint(spacerCodepoint(advance))
                    left -= advance
                }
            }
        }
    }

/** A region above the gap, and two cells of a collection below it. */
private val DIALOG: WindowManifest =
    run {
        fun slot(x: Int) = SlotEntry(x, 100, 20, Align.CENTER, "window:y0", "#ffffff", shadow = false)
        val stock =
            DialogCellEntry(
                x = 10,
                y = 40,
                width = 24,
                height = 24,
                lead = ">",
                hit = "[1]",
                models = listOf("minecraft:diamond"),
                count = DialogCountEntry(right = 60, font = "window:y0"),
            )
        val dialog =
            DialogEntry(
                top = DialogBodyEntry(398, "TOP"),
                main = DialogBodyEntry(395, "MAIN"),
                scene = "window:dialog/w",
                cells =
                    listOf(
                        DialogCellEntry(0, 0, 60, 16, "", "[0]", above = true),
                        stock,
                        stock.copy(x = 50, hit = "[2]", count = DialogCountEntry(right = 100, font = "window:y0")),
                    ),
                header =
                    DialogHeaderEntry(
                        origin = listOf(0, -20),
                        end = "END",
                        static = "HEAD",
                        layers = listOf(LayerEntry(LayerKind.SLOT, "heading")),
                    ),
                footer =
                    DialogFooterEntry(
                        width = 100,
                        origin = listOf(194, 182),
                        static = "FOOT",
                        layers = listOf(LayerEntry(LayerKind.SLOT, "leave")),
                    ),
            )
        val manifest =
            TestManifests.manifest(
                slots = mapOf("note" to slot(0), "leave" to slot(184), "heading" to slot(144)),
                regions =
                    mapOf("buy" to TestManifests.region(listOf(0), action = "buy", hitbox = HitboxEntry())),
                collections = mapOf("stock" to CollectionEntry(listOf(containerSlot(1), containerSlot(2)))),
                layers = listOf(LayerEntry(LayerKind.SLOT, "note")),
            )
        val window = manifest.windows.getValue("w")
        val surface = SurfaceEntry("dialog", "dialog", listOf(388, 170), listOf(-1, 4), dialog)
        manifest.copy(windows = mapOf("w" to window.copy(surface = surface)))
    }

/** [DIALOG] with a link on its first two cells while `open`, and a button on the last. */
private val LINKS: WindowManifest =
    run {
        val window = DIALOG.windows.getValue("w")
        val case = SwitchCaseEntry("true", regions = listOf("store"))
        DIALOG.copy(
            windows =
                mapOf(
                    "w" to
                        window.copy(
                            regions =
                                mapOf(
                                    "store" to
                                        TestManifests
                                            .region(listOf(0, 1), hitbox = HitboxEntry(), fillSlots = listOf(0))
                                            .copy(link = "store"),
                                    "buy" to TestManifests.region(listOf(2), action = "buy", fillSlots = emptyList()),
                                ),
                            collections =
                                window.collections.mapValues { (_, collection) -> collection.copy(action = false) },
                            switches = mapOf("open" to SwitchEntry(listOf(case, SwitchCaseEntry("false")))),
                            layers = window.layers + LayerEntry(LayerKind.SWITCH, "open"),
                        ),
                ),
        )
    }
