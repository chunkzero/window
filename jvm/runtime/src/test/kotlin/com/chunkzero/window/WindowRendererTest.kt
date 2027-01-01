package com.chunkzero.window

import com.chunkzero.window.host.WindowItem
import com.chunkzero.window.internal.ComposedRender
import com.chunkzero.window.internal.Reactivity
import com.chunkzero.window.internal.RenderKey
import com.chunkzero.window.internal.SlotWrites
import com.chunkzero.window.internal.Switches
import com.chunkzero.window.internal.WindowBindings
import com.chunkzero.window.internal.WindowFrame
import com.chunkzero.window.internal.WindowRenderer
import com.chunkzero.window.internal.titleBars
import com.chunkzero.window.internal.titleSlots
import com.chunkzero.window.internal.titleTints
import com.chunkzero.window.manifest.Align
import com.chunkzero.window.manifest.ArtEntry
import com.chunkzero.window.manifest.BarEntry
import com.chunkzero.window.manifest.HitboxEntry
import com.chunkzero.window.manifest.ItemEntry
import com.chunkzero.window.manifest.LayerEntry
import com.chunkzero.window.manifest.LayerKind
import com.chunkzero.window.manifest.SwitchCaseEntry
import com.chunkzero.window.manifest.SwitchEntry
import com.chunkzero.window.manifest.TooltipEntry
import com.chunkzero.window.manifest.WindowManifest
import io.kotest.assertions.throwables.shouldThrow
import io.kotest.core.spec.style.StringSpec
import io.kotest.matchers.nulls.shouldBeNull
import io.kotest.matchers.nulls.shouldNotBeNull
import io.kotest.matchers.shouldBe
import io.kotest.matchers.shouldNotBe
import io.kotest.matchers.string.shouldContain
import io.kotest.matchers.string.shouldNotContain
import io.kotest.matchers.types.shouldBeSameInstanceAs
import net.kyori.adventure.text.Component
import net.kyori.adventure.text.serializer.plain.PlainTextComponentSerializer
import java.util.Locale

/** A renderer over [manifest]'s window `w` whose items are [WindowItem]s; dirty keys re-render on [scheduler] ticks. */
private class RendererFixture(
    manifest: WindowManifest,
) {
    val scheduler = ManualScheduler()
    val frames = mutableListOf<WindowFrame<Any>>()
    val reactivity: Reactivity = Reactivity(scheduler) { frames += renderer.render(it) }
    private val definition = WindowDefinition(manifest, "w")
    private val tints = definition.titleTints(reactivity)
    private val bindings =
        WindowBindings<Any>(
            definition,
            definition.titleSlots(reactivity, tints),
            Switches("window", "w", definition.entry.switches, reactivity),
            tints,
            definition.titleBars(reactivity),
        )
    val renderer = WindowRenderer(definition, bindings, reactivity, { Locale.US }, { it }, { item, _ -> item })

    fun open(bind: WindowScope<Any>.() -> Unit): ComposedRender {
        bindings.bind()
        bindings.validate()
        return renderer.seedTitle()
    }
}

private fun plain(render: ComposedRender): String = PlainTextComponentSerializer.plainText().serialize(render.component)

private fun SlotWrites<Any>.model(slot: Int): String =
    (items.getValue(SlotRef(SlotArea.CONTAINER, slot)) as WindowItem.Hitbox).model.asString()

class WindowRendererTest :
    StringSpec({
        "title draws only the active switch case's art and slots" {
            val manifest =
                TestManifests.manifest(
                    slots =
                        mapOf(
                            "price" to TestManifests.slot(8, 40, Align.LEFT),
                            "sell_label" to TestManifests.slot(8, 40, Align.LEFT, text = "Sell"),
                        ),
                    switches =
                        mapOf(
                            "mode" to
                                SwitchEntry(
                                    listOf(
                                        SwitchCaseEntry("buy", static = "BUYART", slots = listOf("price")),
                                        SwitchCaseEntry("sell", static = "SELLART", slots = listOf("sell_label")),
                                    ),
                                ),
                        ),
                )
            val fixture = RendererFixture(manifest)
            var mode by fixture.reactivity.state("buy")

            val opened =
                plain(
                    fixture.open {
                        slot("price") { Component.text("Ten") }
                        switch("mode") { mode }
                    },
                )
            opened shouldContain "BUYART"
            opened shouldContain "Ten"
            opened shouldNotContain "SELLART"
            opened shouldNotContain "Sell"

            mode = "sell"
            fixture.scheduler.runAll()
            val swapped = plain(fixture.frames.single().title)
            swapped shouldContain "SELLART"
            swapped shouldContain "Sell"
            swapped shouldNotContain "BUYART"
            swapped shouldNotContain "Ten"
        }

        "a tint colors its art and text, and re-colors them when it picks another palette entry" {
            val manifest =
                TestManifests.manifest(
                    slots = mapOf("label" to TestManifests.slot(8, 40, Align.LEFT, text = "Hi").copy(tint = "tone")),
                    art = mapOf("art/0" to ArtEntry("TINTED", tint = "tone"), "art/1" to ArtEntry("PLAIN")),
                    tints = mapOf("tone" to mapOf("ok" to "#3ddc84", "warn" to "#ffb020")),
                )
            val fixture = RendererFixture(manifest)
            var tone by fixture.reactivity.state("ok")

            val opened = fixture.open { tint("tone") { tone } }.component
            colorOf(opened, "TINTED") shouldBe "#3ddc84"
            colorOf(opened, "Hi") shouldBe "#3ddc84"
            colorOf(opened, "PLAIN") shouldBe "#ffffff"

            tone = "warn"
            fixture.scheduler.runAll()
            val changed =
                fixture.frames
                    .single()
                    .title.component
            colorOf(changed, "TINTED") shouldBe "#ffb020"
            colorOf(changed, "Hi") shouldBe "#ffb020"
            colorOf(changed, "PLAIN") shouldBe "#ffffff"
        }

        "a bar draws the columns of its fraction, and redraws when they change" {
            val fill = BarEntry("hp", 0, 4, listOf("ab", "c", "d"), mapOf("a" to 2, "b" to 2, "c" to 3, "d" to 5))
            val fixture = RendererFixture(TestManifests.manifest(art = mapOf("art/0" to ArtEntry("d", bar = fill))))
            var hp by fixture.reactivity.state(0.5f)

            plain(fixture.open { bar("hp") { hp } }) shouldContain "c"

            hp = 0.51f
            fixture.scheduler.runAll()
            fixture.frames.single().title shouldBeSameInstanceAs fixture.renderer.title()

            hp = 0.75f
            fixture.scheduler.runAll()
            val drawn = plain(fixture.frames.last().title)
            drawn shouldContain "c"
            drawn shouldContain "b"
            drawn shouldNotContain "d"
        }

        "a nested switch draws only under its active outer case" {
            val label = { text: String -> TestManifests.slot(8, 40, Align.LEFT, text = text) }

            fun stock(path: String) =
                SwitchEntry(
                    listOf(
                        SwitchCaseEntry("low", slots = listOf("count.$path")),
                        SwitchCaseEntry("high", static = "HIGH${path.uppercase()}"),
                    ),
                )
            val manifest =
                TestManifests.manifest(
                    slots = mapOf("count.buy" to label("LOWBUY"), "count.sell" to label("LOWSELL")),
                    switches =
                        mapOf(
                            "mode" to
                                SwitchEntry(
                                    listOf(
                                        SwitchCaseEntry("buy", static = "BUYART", switches = listOf("stock.buy")),
                                        SwitchCaseEntry("sell", switches = listOf("stock.sell")),
                                    ),
                                ),
                            "stock.buy" to stock("buy"),
                            "stock.sell" to stock("sell"),
                        ),
                    layers =
                        listOf(
                            LayerEntry(LayerKind.SWITCH, "mode"),
                            LayerEntry(LayerKind.SWITCH, "stock.buy"),
                            LayerEntry(LayerKind.SLOT, "count.buy"),
                            LayerEntry(LayerKind.SWITCH, "stock.sell"),
                            LayerEntry(LayerKind.SLOT, "count.sell"),
                        ),
                )
            val fixture = RendererFixture(manifest)
            var mode by fixture.reactivity.state("buy")
            var stock by fixture.reactivity.state("low")
            val shown = { title: ComposedRender ->
                val text = plain(title)
                listOf("BUYART", "LOWBUY", "HIGHBUY", "LOWSELL", "HIGHSELL").filter { it in text }
            }

            shown(
                fixture.open {
                    switch("mode") { mode }
                    switch("stock.buy") { stock }
                    switch("stock.sell") { stock }
                },
            ) shouldBe listOf("BUYART", "LOWBUY")
            stock = "high"
            fixture.scheduler.runAll()
            shown(fixture.frames.last().title) shouldBe listOf("BUYART", "HIGHBUY")
            mode = "sell"
            fixture.scheduler.runAll()
            shown(fixture.frames.last().title) shouldBe listOf("HIGHSELL")
        }

        "layers draw in tree order, and case sprites keep their layer position" {
            val manifest =
                TestManifests.manifest(
                    container = "generic_9x1",
                    static = "",
                    slots =
                        mapOf(
                            "label" to TestManifests.slot(x = 8, width = 40, align = Align.CENTER, text = "Mode"),
                        ),
                    spriteSlots =
                        mapOf(
                            "icon" to TestManifests.spriteSlot(x = 10, y = 6, width = 8, height = 8, sprite = "icon"),
                            "mode.on" to TestManifests.spriteSlot(x = 0, y = 6, width = 40, sprite = "selected"),
                            "mode.off" to TestManifests.spriteSlot(x = 0, y = 6, width = 40, sprite = "normal"),
                        ),
                    switches =
                        mapOf(
                            "mode" to
                                SwitchEntry(
                                    listOf(
                                        SwitchCaseEntry("on", spriteSlots = listOf("mode.on")),
                                        SwitchCaseEntry("off", spriteSlots = listOf("mode.off")),
                                    ),
                                ),
                        ),
                    sprites =
                        mapOf(
                            "normal" to TestManifests.sprite(width = 40, glyph = "N"),
                            "selected" to TestManifests.sprite(width = 40, glyph = "S"),
                            "icon" to TestManifests.sprite(width = 8, height = 8, glyph = "I"),
                        ),
                    layers =
                        listOf(
                            LayerEntry(LayerKind.SLOT, "label"),
                            LayerEntry(LayerKind.SWITCH, "mode"),
                            LayerEntry(LayerKind.SPRITE_SLOT, "mode.on"),
                            LayerEntry(LayerKind.SPRITE_SLOT, "mode.off"),
                            LayerEntry(LayerKind.SPRITE_SLOT, "icon"),
                        ),
                )
            val fixture = RendererFixture(manifest)
            var mode by fixture.reactivity.state("off")
            val glyphs = { title: ComposedRender -> plain(title).filter { it in "MNSI" } }

            glyphs(fixture.open { switch("mode") { mode } }) shouldBe "MNI"
            mode = "on"
            fixture.scheduler.runAll()
            glyphs(fixture.frames.single().title) shouldBe "MSI"
        }

        "slot writes rendered before a provider throws stay drainable" {
            val hitbox = { model: String -> HitboxEntry(model) }
            val manifest =
                TestManifests.manifest(
                    container = "generic_9x1",
                    regions =
                        mapOf(
                            "on" to TestManifests.region(listOf(0), hitbox = hitbox("demo:gui/on")),
                            "off" to TestManifests.region(listOf(0), hitbox = hitbox("demo:gui/off")),
                        ),
                    switches =
                        mapOf(
                            "mode" to
                                SwitchEntry(
                                    listOf(
                                        SwitchCaseEntry("on", regions = listOf("on")),
                                        SwitchCaseEntry("off", regions = listOf("off")),
                                    ),
                                ),
                        ),
                    items = mapOf("extra" to ItemEntry(listOf(TestManifests.containerSlot(1)))),
                )
            val fixture = RendererFixture(manifest)
            var state by fixture.reactivity.state("off")
            fixture.open {
                switch("mode") { state }
                item("extra") { error("boom") }
            }

            state = "on"
            shouldThrow<IllegalStateException> {
                fixture.renderer.render(setOf(RenderKey.Switch("mode"), RenderKey.Item("extra")))
            }
            fixture.renderer.drainWrites().model(0) shouldBe "demo:gui/on"
        }

        "inventory-only renders reuse the composed title until a title segment changes" {
            val manifest =
                TestManifests.manifest(
                    container = "generic_9x1",
                    slots = mapOf("label" to TestManifests.slot(8, 40, Align.LEFT)),
                    items = mapOf("extra" to ItemEntry(listOf(TestManifests.containerSlot(1)))),
                )
            val fixture = RendererFixture(manifest)
            var label by fixture.reactivity.state("A")
            val opened =
                fixture.open {
                    slot("label") { Component.text(label) }
                    item("extra") { null }
                }

            fixture.renderer.render(setOf(RenderKey.Item("extra"))).title shouldBeSameInstanceAs opened

            label = "B"
            val relabeled = fixture.renderer.render(setOf(RenderKey.Slot("label"))).title
            relabeled shouldNotBe opened
            plain(relabeled) shouldContain "B"
            fixture.renderer.render(setOf(RenderKey.Item("extra"))).title shouldBeSameInstanceAs relabeled
        }
    })
