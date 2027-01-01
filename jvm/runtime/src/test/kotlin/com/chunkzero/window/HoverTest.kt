package com.chunkzero.window

import com.chunkzero.window.host.ItemTooltip
import com.chunkzero.window.host.WindowItem
import com.chunkzero.window.internal.HoverFonts
import com.chunkzero.window.internal.HoverLine
import com.chunkzero.window.internal.hasStaticTitle
import com.chunkzero.window.manifest.Align
import com.chunkzero.window.manifest.ArtEntry
import com.chunkzero.window.manifest.BarEntry
import com.chunkzero.window.manifest.DialogBodyEntry
import com.chunkzero.window.manifest.DialogCellEntry
import com.chunkzero.window.manifest.DialogEntry
import com.chunkzero.window.manifest.DialogHeaderEntry
import com.chunkzero.window.manifest.HitboxEntry
import com.chunkzero.window.manifest.HoverEntry
import com.chunkzero.window.manifest.ItemEntry
import com.chunkzero.window.manifest.LayerEntry
import com.chunkzero.window.manifest.LayerKind
import com.chunkzero.window.manifest.SurfaceEntry
import com.chunkzero.window.manifest.SwitchCaseEntry
import com.chunkzero.window.manifest.SwitchEntry
import com.chunkzero.window.manifest.TooltipEntry
import com.chunkzero.window.manifest.WindowManifest
import io.kotest.assertions.throwables.shouldThrow
import io.kotest.core.spec.style.StringSpec
import io.kotest.matchers.collections.shouldBeEmpty
import io.kotest.matchers.collections.shouldBeIn
import io.kotest.matchers.collections.shouldContainExactly
import io.kotest.matchers.shouldBe
import net.kyori.adventure.key.Key
import net.kyori.adventure.text.Component
import net.kyori.adventure.text.TextComponent
import net.kyori.adventure.text.format.NamedTextColor
import net.kyori.adventure.text.format.ShadowColor
import net.kyori.adventure.text.format.TextDecoration
import net.kyori.adventure.text.minimessage.MiniMessage
import net.kyori.adventure.translation.GlobalTranslator
import net.kyori.adventure.translation.TranslationStore
import java.text.MessageFormat
import java.util.Locale

private const val FRAME = "\uE900"
private const val FILL = "\uE901"
private const val OWNED = "\uE902"
private const val HOVER_FONT = "window:hover/default"

/** A glyph the text shader draws: its character, the top-left it moves it to, and its color of 6 bits per channel. */
private data class Drawn(
    val char: String,
    val x: Int,
    val y: Int,
    val color: Int = 0x3F3F3F,
    /** Whether the shader counts from the middle of a dialog's canvas. */
    val dialog: Boolean = false,
)

/** What a client with the pack's shader shows for a tooltip line. */
private class Line(
    component: Component,
) {
    val text = ArrayList<Drawn>()

    /** Art glyphs with their shadow colors. */
    val art = ArrayList<Pair<String, ShadowColor>>()

    /** The leftmost and rightmost edge the tooltip box copy draws, by layer. */
    var box: Pair<Int, Int>? = null
        private set

    /** Vanilla text drawn over the hover, each run at its cursor. */
    val plain = ArrayList<Pair<Int, String>>()
    var cursor = 0
        private set

    init {
        visit(component)
    }

    private fun visit(component: Component) {
        component as TextComponent
        val shadow = component.shadowColor()
        val font = component.font()?.asString()
        if (font == null) {
            if (component.content().isNotEmpty()) plain += cursor to component.content()
        } else {
            component.content().codePoints().forEach { glyph(Character.toString(it), it, font, shadow!!) }
        }
        component.children().forEach(::visit)
    }

    private fun glyph(
        char: String,
        codePoint: Int,
        font: String,
        shadow: ShadowColor,
    ) {
        val advance =
            when {
                font == "window:ui" -> {
                    // Test art is net-zero without spacers.
                    (cursor shr 22) shouldBe 2
                    art += char to shadow
                    0
                }

                codePoint in 0xF800..0xF817 -> {
                    1 shl (codePoint - 0xF800)
                }

                codePoint in 0xF820..0xF837 -> {
                    -(1 shl (codePoint - 0xF820))
                }

                codePoint in 0xF841..0xF860 -> {
                    4095 * (codePoint - 0xF840)
                }

                font == "window:hover/box" -> {
                    val column = (codePoint - 0xE000) % 9
                    val width = if (column < 2) 12 else 1 shl (column - 2)
                    box = minOf(box?.first ?: cursor, cursor) to maxOf(box?.second ?: cursor, cursor + width)
                    width + 1
                }

                else -> {
                    font shouldBe HOVER_FONT
                    text += decode(char, shadow)
                    if (codePoint >= 0xAC00) 8 else TestManifests.advances()[char] ?: 6
                }
            }
        cursor += advance
    }

    private fun decode(
        char: String,
        shadow: ShadowColor,
    ): Drawn {
        val place = cursor shr 12
        (place shr 10) shouldBeIn listOf(1, 3)
        (shadow.alpha() shr 7) shouldBe 1
        val y = (((shadow.alpha() and 7) shl 6) or (shadow.red() shr 2)) - 256
        val red = ((shadow.red() and 3) shl 4) or (shadow.green() shr 4)
        val green = ((shadow.green() and 15) shl 2) or (shadow.blue() shr 6)
        return Drawn(
            char,
            (place and 1023) - 512,
            y,
            (red shl 16) or (green shl 8) or (shadow.blue() and 63),
            dialog = place shr 10 == 3,
        )
    }
}

/** A window whose region "buy" over slot 0 has [layers] in its hover, and whose region "sell" over slot 1 has none. */
private fun manifest(
    tooltip: TooltipEntry? = null,
    layers: List<LayerEntry> = listOf(LayerEntry(LayerKind.SLOT, "stock")),
    shadow: Boolean = false,
): WindowManifest =
    TestManifests.manifest(
        container = "generic_9x1",
        // The window is 176x144, so (88, 72) is its middle.
        slots =
            mapOf(
                "stock" to TestManifests.slot(98, 40, Align.LEFT, font = HOVER_FONT, y = 62, shadow = shadow),
            ).filterKeys { name -> layers.any { it.name == name } },
        art =
            mapOf("fill" to ArtEntry(FILL, bar = BarEntry("progress", 0, 20, emptyList(), emptyMap()), tint = "tone"))
                .filterKeys { name -> layers.any { it.name == name } },
        tints =
            mapOf("tone" to mapOf("good" to "#00ff00", "bad" to "#ff0000"))
                .filterKeys { layers.any { it.name == "fill" } },
        switches =
            mapOf("owned" to SwitchEntry(listOf(SwitchCaseEntry("no"), SwitchCaseEntry("yes", OWNED))))
                .filterKeys { name -> layers.any { it.name == name } },
        regions =
            mapOf(
                "buy" to
                    TestManifests.region(
                        listOf(0),
                        hitbox = tooltip?.let { HitboxEntry(tooltip = it) },
                        hover = HoverEntry(FRAME, layers),
                    ),
                "sell" to TestManifests.region(listOf(1), hover = HoverEntry(FRAME)),
            ),
    )

private fun FakeHost.hitbox(slot: Int = 0) =
    container.items.getValue(SlotRef(SlotArea.CONTAINER, slot)) as WindowItem.Hitbox

private fun FakeHost.lines(slot: Int = 0): List<Line> =
    hitbox(slot).tooltip!!.let { listOf(it.title) + it.lines }.map(::Line)

private fun show(
    content: Component,
    tooltip: TooltipEntry? = null,
    shadow: Boolean = false,
    locale: Locale = Locale.US,
): FakeHost {
    val host = FakeHost()
    host.locale = locale
    object : TestView(manifest(tooltip, shadow = shadow), host) {
        override fun WindowScope<Any>.bind() = slot("stock") { content }
    }.open()
    return host
}

private fun mini(text: String): Component = MiniMessage.miniMessage().deserialize(text)

/** As [manifest], with an item in slot 1 on region "buy", either in a dialog or in a container. */
private fun withItem(dialog: Boolean): WindowManifest {
    val manifest = manifest(layers = listOf(LayerEntry(LayerKind.SLOT, "stock"), LayerEntry(LayerKind.SWITCH, "owned")))
    val window = manifest.windows.getValue("w")
    val cell = DialogCellEntry(0, 0, 18, 18, "", "x", above = false)
    val header = DialogHeaderEntry(listOf(0, -20), "")
    val entry =
        DialogEntry(DialogBodyEntry(400, ""), DialogBodyEntry(390, ""), cells = listOf(cell, cell), header = header)
    val buy = window.regions.getValue("buy")
    val slots = listOf(TestManifests.containerSlot(0), TestManifests.containerSlot(1))
    return manifest.copy(
        windows =
            mapOf(
                "w" to
                    window.copy(
                        surface =
                            if (dialog) {
                                SurfaceEntry("dialog", "dialog", listOf(388, 170), listOf(-1, 4), entry)
                            } else {
                                window.surface
                            },
                        regions = mapOf("buy" to buy.copy(slots = slots, fillSlots = slots.take(1))),
                        items = mapOf("gem" to ItemEntry(slots.drop(1))),
                    ),
            ),
    )
}

private class GemView(
    host: FakeHost,
    dialog: Boolean = true,
    gem: ItemTooltip? = GEM,
) : TestView(withItem(dialog), host) {
    var gem by state(gem)
    var stock by state("a")

    override fun WindowScope<Any>.bind() {
        slot("stock") { Component.text(stock) }
        switch("owned") { "no" }
        item("gem") { gem }
    }
}

/** As [withItem], where region "buy" has a live tooltip. */
private class OfferView(
    host: FakeHost,
    dialog: Boolean,
    offer: Tooltip?,
    hitbox: HitboxEntry = HitboxEntry(liveTooltip = "offer"),
    hover: Boolean = true,
) : TestView(
        withItem(dialog).let { manifest ->
            val window = manifest.windows.getValue("w")
            val buy = window.regions.getValue("buy").copy(hitbox = hitbox)
            val shown =
                if (hover) {
                    window.copy(regions = mapOf("buy" to buy))
                } else {
                    window.copy(regions = mapOf("buy" to buy.copy(hover = null)), layers = buy.hover!!.layers)
                }
            manifest.copy(windows = mapOf("w" to shown))
        },
        host,
    ) {
    var offer by state(offer)

    override fun WindowScope<Any>.bind() {
        slot("stock") { Component.text("a") }
        switch("owned") { "no" }
        item("gem") { GEM.copy(style = Key.key("test", "style"), hasMore = true) }
        tooltip("offer") { offer }
    }
}

private val OFFER = Tooltip(Component.text("Offer"), listOf(Component.text("Today only")))

private val GEM = ItemTooltip(Tooltip(Component.text("Gem"), listOf(Component.text("Shines"))), null, hasMore = false)

private fun FakeHost.gem() = container.items[SlotRef(SlotArea.CONTAINER, 1)] as ItemTooltip?

private fun ItemTooltip.lines(): List<Line> = text!!.let { listOf(it.title) + it.lines }.map(::Line)

class HoverTest :
    StringSpec({
        "text is placed glyph by glyph from the middle of the window and takes no space in the tooltip" {
            val line = show(mini("a i<red>é")).lines().single()

            // "é" is drawn from a cell that starts 3 px above the text.
            line.text shouldContainExactly
                listOf(Drawn("a", 10, -10), Drawn("i", 20, -10), Drawn("é", 22, -13, 0x3F1515))
            line.art shouldContainExactly listOf(FRAME to ShadowColor.shadowColor(255, 255, 255, 254))
            line.cursor shouldBe 0
        }

        "text in a dialog is marked as placed from the middle of its canvas" {
            val fonts = HoverFonts(manifest())
            val hover = HoverLine(fonts, Key.key("window:ui"), dialog = true)
            hover.art(FRAME, NamedTextColor.WHITE)
            for ((char, x) in listOf('a' to -194, 'i' to 193)) {
                val glyph = fonts.glyph(fonts.default, char.code)!!
                hover.char(fonts.default, char.code, glyph, 0xFFFFFF, x, -85)
            }

            val line = Line(hover.build())
            line.text shouldContainExactly
                listOf(Drawn("a", -194, -85, dialog = true), Drawn("i", 193, -85, dialog = true))
            line.cursor shouldBe 0
        }

        "a shadow is a darker copy below, and bold text is drawn twice" {
            val line = show(Component.text("ab").decorate(TextDecoration.BOLD), shadow = true).lines().single()

            line.text.map { Triple(it.char, it.x, it.y) } shouldContainExactly
                listOf(
                    Triple("a", 11, -9),
                    Triple("a", 12, -9),
                    Triple("b", 18, -9),
                    Triple("b", 19, -9),
                    Triple("a", 10, -10),
                    Triple("a", 11, -10),
                    Triple("b", 17, -10),
                    Triple("b", 18, -10),
                )
            line.text.map { it.color }.distinct() shouldContainExactly listOf(0x0F0F0F, 0x3F3F3F)
        }

        "a copy of the tooltip's box covers the hover under every line of the tooltip" {
            val lines = show(Component.text("a"), TooltipEntry("Buy", listOf("a".repeat(20), "é한"))).lines()

            lines.map { it.box } shouldContainExactly List(3) { -12 to 132 }
            lines.map { it.cursor } shouldContainExactly List(3) { 0 }
            lines.flatMap { it.plain } shouldContainExactly listOf(0 to "Buy", 0 to "a".repeat(20), 0 to "é한")
            lines.map { it.text.size } shouldContainExactly listOf(1, 0, 0)
        }

        "a region without a tooltip gets an item whose tooltip has no box" {
            val host = show(Component.text("a"))

            host.hitbox().tooltipStyle!!.asString() shouldBe "window:hover"
            host.lines(slot = 1).single().let {
                it.box shouldBe null
                it.art.map { (glyph) -> glyph } shouldContainExactly listOf(FRAME)
            }
        }

        "only a hover whose own content changes is sent again" {
            val host = FakeHost()
            val layers =
                listOf(
                    LayerEntry(LayerKind.SLOT, "stock"),
                    LayerEntry(LayerKind.ART, "fill"),
                    LayerEntry(LayerKind.SWITCH, "owned"),
                )
            val view =
                object : TestView(manifest(layers = layers), host) {
                    var stock by state(3)
                    var progress by state(0.5f)

                    override fun WindowScope<Any>.bind() {
                        slot("stock") { Component.text(if (stock > 9) "many" else "few") }
                        bar("progress") { progress }
                        tint("tone") { if (progress > 0.5f) "good" else "bad" }
                        switch("owned") { if (progress == 1f) "yes" else "no" }
                    }
                }
            view.open()
            val writes = host.container.writes
            val titles = host.container.titles.size
            host.lines().single().art shouldContainExactly
                listOf(
                    FRAME to ShadowColor.shadowColor(255, 255, 255, 254),
                    FILL to ShadowColor.shadowColor(255, 0, 0, 10),
                )
            writes.clear()

            view.stock = 4
            host.scheduler.runAll()
            writes.shouldBeEmpty()

            view.stock = 10
            host.scheduler.runAll()
            writes shouldContainExactly listOf(SlotRef(SlotArea.CONTAINER, 0))
            host
                .lines()
                .single()
                .text
                .joinToString("") { it.char } shouldBe "many"

            view.progress = 1f
            host.scheduler.runAll()
            host
                .lines()
                .single()
                .art
                .drop(1) shouldContainExactly
                listOf(
                    FILL to ShadowColor.shadowColor(0, 255, 0, 254),
                    OWNED to ShadowColor.shadowColor(255, 255, 255, 254),
                )
            host.container.titles.size shouldBe titles
        }

        "text is translated to the player's language, also after they change it" {
            val store = TranslationStore.messageFormat(Key.key("test", "hover"))
            store.register("hover.stock", Locale.US, MessageFormat("few"))
            store.register("hover.stock", Locale.GERMANY, MessageFormat("wenig"))
            GlobalTranslator.translator().addSource(store)
            try {
                val host = show(Component.translatable("hover.stock"), TooltipEntry("<lang:hover.stock>"))
                host
                    .lines()
                    .single()
                    .text
                    .joinToString("") { it.char } shouldBe "few"

                host.selectLanguage(Locale.GERMANY)
                val line = host.lines().single()
                line.text.joinToString("") { it.char } shouldBe "wenig"
                line.plain shouldContainExactly listOf(0 to "wenig")
                line.box shouldBe (-12 to 38)
            } finally {
                GlobalTranslator.translator().removeSource(store)
            }
        }

        "a tooltip only the client can translate stays as it is, over a hover with only its art" {
            val tooltip = show(Component.text("a"), TooltipEntry("<lang:item.minecraft.paper>")).hitbox().tooltip!!
            val hover = Line(tooltip.title.children().first())

            hover.text.shouldBeEmpty()
            hover.art.size shouldBe 1
            hover.box shouldBe null
            tooltip.title.children().size shouldBe 2
        }

        "text only the client can translate is left out of the hover" {
            show(Component.translatable("item.minecraft.paper"))
                .lines()
                .single()
                .text
                .shouldBeEmpty()
        }

        "color codes set by the content win over the slot's color" {
            val line = show(Component.text("a", NamedTextColor.BLACK)).lines().single()
            line.text.single().color shouldBe 0
        }

        "legacy color codes color the text after them" {
            val line = show(Component.text("a§cb§rc", NamedTextColor.BLACK)).lines().single()
            line.text.map { it.char to it.color } shouldContainExactly listOf("a" to 0, "b" to 0x3F1515, "c" to 0)
        }

        "a tooltip in a font the pack does not know gets no copy of its box" {
            val tooltip = show(Component.text("a"), TooltipEntry("<font:minecraft:uniform>Buy")).hitbox().tooltip!!
            Line(tooltip.title.children().first()).box shouldBe null
        }

        "a hover is sent although another provider throws" {
            val layers = listOf(LayerEntry(LayerKind.SLOT, "stock"), LayerEntry(LayerKind.SWITCH, "owned"))
            val host = FakeHost()
            val view =
                object : TestView(manifest(layers = layers), host) {
                    var stock by state("few")
                    var broken by state(false)

                    override fun WindowScope<Any>.bind() {
                        slot("stock") { Component.text(stock) }
                        switch("owned") { if (broken) error("broken") else "no" }
                    }
                }
            view.open()
            view.stock = "many"
            view.broken = true
            runCatching { host.scheduler.runAll() }
            host
                .lines()
                .single()
                .text
                .joinToString("") { it.char } shouldBe "many"
        }

        "an item on a dialog's region shows the region's hover before its own tooltip" {
            val host = FakeHost()
            val view = GemView(host)
            view.open()

            val (title, lore) = host.gem()!!.lines()
            title.art.map { (glyph) -> glyph } shouldContainExactly listOf(FRAME)
            title.text.map { it.char } shouldContainExactly listOf("a")
            title.plain shouldContainExactly listOf(0 to "Gem")
            lore.plain shouldContainExactly listOf(0 to "Shines")
            listOf(title.box, lore.box).distinct() shouldContainExactly listOf(-12 to 44)

            view.stock = "b"
            host.scheduler.runAll()
            host
                .gem()!!
                .lines()
                .first()
                .text
                .map { it.char } shouldContainExactly listOf("b")

            view.gem = null
            host.scheduler.runAll()
            view.stock = "a"
            host.scheduler.runAll()
            host.gem() shouldBe null
        }

        "an item whose whole tooltip the server cannot know gets no copy of its box" {
            val styled = Key.key("test", "style")
            val translated = Tooltip(Component.translatable("item.minecraft.paper"))
            for (gem in listOf(GEM.copy(hasMore = true), GEM.copy(style = styled), GEM.copy(text = translated))) {
                val host = FakeHost()
                GemView(host, gem = gem).open()

                val shown = host.gem()!!
                shown.style shouldBe gem.style
                val hover =
                    Line(
                        shown.text!!
                            .title
                            .children()
                            .first(),
                    )
                hover.box shouldBe null
                hover.text.size shouldBe 1
            }
        }

        "an item without a tooltip on a dialog's region shows only the hover" {
            val host = FakeHost()
            GemView(host, gem = GEM.copy(text = null)).open()

            host.gem()!!.style!!.asString() shouldBe "window:hover"
            val line = host.gem()!!.lines().single()
            line.art.size shouldBe 1
            line.box shouldBe null
        }

        "a live tooltip is sent again when it changes, with a hover that stays without it" {
            val host = FakeHost()
            val view = OfferView(host, dialog = false, OFFER)
            view.open()
            val (title, line) = host.lines()
            title.plain shouldContainExactly listOf(0 to "Offer")
            line.plain shouldContainExactly listOf(0 to "Today only")
            title.art.map { (glyph) -> glyph } shouldContainExactly listOf(FRAME)
            title.box shouldBe line.box
            title.box!!.first shouldBe -12

            host.container.writes.clear()
            view.offer = Tooltip(Component.text("Sold"))
            host.scheduler.runAll()
            host.lines().single().plain shouldContainExactly listOf(0 to "Sold")
            host.container.writes shouldContainExactly listOf(SlotRef(SlotArea.CONTAINER, 0))

            view.offer = null
            host.scheduler.runAll()
            val only = host.lines().single()
            only.art.size shouldBe 1
            only.box shouldBe null
            host.hitbox().tooltipStyle!!.asString() shouldBe "window:hover"
        }

        "an item on a dialog's region shows the region's live tooltip instead of its own" {
            val host = FakeHost()
            val view = OfferView(host, dialog = true, OFFER)
            view.open()
            host.gem() shouldBe ItemTooltip(host.hitbox().tooltip, null, hasMore = false)
            host.gem()!!.lines().map { it.plain.single().second } shouldContainExactly listOf("Offer", "Today only")

            view.offer = null
            host.scheduler.runAll()
            host.gem() shouldBe ItemTooltip(host.hitbox().tooltip, Key.key("window", "hover"), hasMore = false)
        }

        "without a hover, an item on a dialog's region with an empty live tooltip shows nothing" {
            val host = FakeHost()
            val view = OfferView(host, dialog = true, null, hover = false)
            view.open()
            host.hitbox().tooltip shouldBe null
            host.gem() shouldBe ItemTooltip(null, null, hasMore = false)

            view.offer = OFFER
            host.scheduler.runAll()
            host.gem()!!.lines().map { it.plain.single().second } shouldContainExactly listOf("Offer", "Today only")
        }

        "an item on a container's region keeps its tooltip also over a live one" {
            val host = FakeHost()
            OfferView(host, dialog = false, OFFER).open()
            host.gem()!!.text shouldBe GEM.text
        }

        "a region's tooltip font applies to fixed and live tooltips" {
            val live = HitboxEntry(liveTooltip = "offer", tooltipFont = "window:runes")
            val host = FakeHost()
            OfferView(host, dialog = false, OFFER, live, hover = false).open()
            val offer = host.hitbox().tooltip!!
            (offer.lines + offer.title).map { it.font()!!.asString() }.distinct() shouldContainExactly
                listOf("window:runes")

            val fixed =
                TestManifests.manifest(
                    regions =
                        mapOf(
                            "buy" to
                                TestManifests.region(
                                    listOf(0),
                                    hitbox = HitboxEntry(tooltip = TooltipEntry("Buy"), tooltipFont = "window:runes"),
                                ),
                        ),
                )
            val other = FakeHost()
            object : TestView(fixed, other) {
                override fun WindowScope<Any>.bind() = Unit
            }.open()
            other
                .hitbox()
                .tooltip!!
                .title
                .font()!!
                .asString() shouldBe "window:runes"
        }

        "a window does not open without its live tooltips" {
            val host = FakeHost()
            val hitbox = HitboxEntry(liveTooltip = "other")
            shouldThrow<IllegalArgumentException> { OfferView(host, dialog = false, OFFER, hitbox).open() }
        }

        "an item on a container's region keeps its tooltip" {
            val host = FakeHost()
            GemView(host, dialog = false).open()

            host.gem() shouldBe GEM
        }

        "hovers in a switch case leave the title static" {
            val layers = listOf(LayerEntry(LayerKind.SLOT, "stock"))
            val hovering = manifest(layers = layers).windows.values.single()
            val case = SwitchCaseEntry("yes", slots = listOf("stock"), regions = listOf("buy"))
            val window =
                hovering.copy(
                    layers = listOf(LayerEntry(LayerKind.SWITCH, "ready")),
                    switches = mapOf("ready" to SwitchEntry(listOf(SwitchCaseEntry("no"), case))),
                )

            window.hasStaticTitle shouldBe true
            window.copy(regions = emptyMap()).hasStaticTitle shouldBe false
        }
    })
