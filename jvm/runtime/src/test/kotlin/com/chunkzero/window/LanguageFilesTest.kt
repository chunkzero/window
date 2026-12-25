package com.chunkzero.window

import io.kotest.core.spec.style.StringSpec
import io.kotest.engine.spec.tempdir
import io.kotest.matchers.shouldBe
import net.kyori.adventure.text.Component
import net.kyori.adventure.text.TranslatableComponent
import net.kyori.adventure.text.format.NamedTextColor
import net.kyori.adventure.text.renderer.TranslatableComponentRenderer
import net.kyori.adventure.text.serializer.plain.PlainTextComponentSerializer
import java.nio.file.Path
import java.util.Locale
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import kotlin.io.path.createParentDirectories
import kotlin.io.path.outputStream
import kotlin.io.path.writeText

class LanguageFilesTest :
    StringSpec({
        fun folder(vararg files: Pair<String, String>): Path {
            val root = tempdir().toPath()
            for ((path, text) in files) root.resolve(path).createParentDirectories().writeText(text)
            return root
        }

        fun LanguageFiles.render(
            component: Component,
            locale: Locale = Locale.US,
        ): String {
            val rendered = TranslatableComponentRenderer.usingTranslationSource(this).render(component, locale)
            return PlainTextComponentSerializer.plainText().serialize(rendered)
        }

        "languages fall back to another country and then to en_us" {
            val files =
                LanguageFiles.read(
                    folder(
                        "assets/shop/lang/en_us.json" to """{ "shop.buy": "Buy", "shop.sell": "Sell" }""",
                        "assets/shop/lang/de_de.json" to """{ "shop.buy": "Kaufen" }""",
                    ),
                )
            val buy = Component.translatable("shop.buy")

            files.render(buy) shouldBe "Buy"
            files.render(buy, Locale.GERMANY) shouldBe "Kaufen"
            files.render(buy, Locale.of("de", "AT")) shouldBe "Kaufen"
            files.render(buy, Locale.FRANCE) shouldBe "Buy"
            files.render(Component.translatable("shop.sell"), Locale.GERMANY) shouldBe "Sell"
            val missing = files.translate(Component.translatable("shop.gone"), Locale.US)
            missing shouldBe null
        }

        "placeholders take the arguments in order or by position, and children follow" {
            val files =
                LanguageFiles.read(
                    folder(
                        "assets/shop/lang/en_us.json" to
                            """{ "in_order": "%s of %s (100%%)", "by_position": "%2${'$'}s, %1${'$'}s", "number": "%.2f",
                            "stray": "%s is 100% done", "padded": "%5s", "far": "%99999999999${'$'}s" }""",
                    ),
                )
            val arguments = listOf(Component.text("1"), Component.translatable("number", Component.text("9")))

            files.render(Component.translatable("in_order", arguments).append(Component.text("!"))) shouldBe
                "1 of 9 (100%)!"
            files.render(Component.translatable("by_position", arguments)) shouldBe "9, 1"
            // The client shows a text whose arguments are missing as it is written.
            files.render(Component.translatable("in_order")) shouldBe "%s of %s (100%%)"
            // So it does with placeholders it does not know.
            files.render(Component.translatable("stray", arguments)) shouldBe "%s is 100% done"
            files.render(Component.translatable("padded", arguments)) shouldBe "%5s"
            files.render(Component.translatable("far", arguments)) shouldBe "%99999999999${'$'}s"
        }

        "later packs override earlier ones, from zip files too, and the style is kept" {
            val zip = tempdir().toPath().resolve("pack.zip")
            ZipOutputStream(zip.outputStream()).use {
                it.putNextEntry(ZipEntry("assets/shop/lang/en_us.json"))
                it.write("""{ "shop.buy": "Purchase" }""".toByteArray())
                it.closeEntry()
            }
            val files = LanguageFiles.read(folder("assets/shop/lang/en_us.json" to """{ "shop.buy": "Buy" }"""), zip)
            val buy: TranslatableComponent = Component.translatable("shop.buy", NamedTextColor.RED)

            files.render(buy) shouldBe "Purchase"
            files.translate(buy, Locale.US)!!.color() shouldBe NamedTextColor.RED
        }
    })
