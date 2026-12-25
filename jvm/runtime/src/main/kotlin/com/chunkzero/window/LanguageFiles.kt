package com.chunkzero.window

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonObject
import net.kyori.adventure.key.Key
import net.kyori.adventure.text.Component
import net.kyori.adventure.text.TranslatableComponent
import net.kyori.adventure.translation.Translator
import net.kyori.adventure.util.TriState
import java.nio.file.FileSystems
import java.nio.file.Path
import java.text.MessageFormat
import java.util.Locale
import kotlin.io.path.exists
import kotlin.io.path.extension
import kotlin.io.path.isDirectory
import kotlin.io.path.listDirectoryEntries
import kotlin.io.path.nameWithoutExtension
import kotlin.io.path.readText

/**
 * Translations read from the language files of resource packs, for the text Window translates on the server: that of
 * hovers with elements, whose place depends on how wide the text is.
 *
 * Add them to Adventure's global translator once at startup:
 *
 * ```kotlin
 * GlobalTranslator.translator().addSource(LanguageFiles.read(Path.of("pack.zip")))
 * ```
 *
 * Window does not include Minecraft's own translations. To translate vanilla keys, read a folder or zip that has them
 * as `assets/minecraft/lang/<language>.json`; a client jar has `en_us`.
 *
 * As in the client, a key missing from the player's language is taken from `en_us`. A language without a file uses the
 * files of the same language in another country.
 */
public class LanguageFiles private constructor(
    private val languages: Map<Locale, Map<String, String>>,
) : Translator {
    private val byLanguage = languages.entries.associate { (locale, texts) -> locale.language to texts }

    override fun name(): Key = Key.key("window", "language_files")

    override fun hasAnyTranslations(): TriState = TriState.byBoolean(languages.isNotEmpty())

    override fun canTranslate(
        key: String,
        locale: Locale,
    ): Boolean = text(key, locale) != null

    /** Always `null`: language files use placeholders like `%s`, which [MessageFormat] does not know. */
    override fun translate(
        key: String,
        locale: Locale,
    ): MessageFormat? = null

    override fun translate(
        component: TranslatableComponent,
        locale: Locale,
    ): Component? {
        val text = text(component.key(), locale) ?: return null
        val arguments = component.arguments().map { it.asComponent() }
        val parts = parts(text, arguments) ?: listOf(Component.text(text))
        return Component
            .text()
            .style(component.style())
            .append(parts)
            .append(component.children())
            .build()
    }

    private fun text(
        key: String,
        locale: Locale,
    ): String? = (languages[locale] ?: byLanguage[locale.language])?.get(key) ?: languages[Locale.US]?.get(key)

    /** [text] with its placeholders replaced, or `null` when the client would show it as written. */
    private fun parts(
        text: String,
        arguments: List<Component>,
    ): List<Component>? {
        val parts = ArrayList<Component>()
        var end = 0
        var next = 0

        /** Adds the text up to [until], in which the client allows no `%`. */
        fun literal(until: Int): Boolean {
            if (until > end) parts += Component.text(text.substring(end, until))
            return '%' !in text.substring(end, until)
        }
        for (match in PLACEHOLDER.findAll(text)) {
            if (!literal(match.range.first)) return null
            end = match.range.last + 1
            val (position, format) = match.destructured
            parts +=
                when {
                    match.value == "%%" -> {
                        Component.text("%")
                    }

                    format == "s" -> {
                        val index = if (position.isEmpty()) next++ else (position.toIntOrNull() ?: return null) - 1
                        arguments.getOrNull(index) ?: return null
                    }

                    else -> {
                        return null
                    }
                }
        }
        return parts.takeIf { literal(text.length) }
    }

    public companion object {
        /** A placeholder's argument position, counted from 1, and its format. */
        private val PLACEHOLDER = Regex("""%(?:(\d+)\$)?([A-Za-z%]|$)""")

        /** A placeholder for a number, which the client reads as `%s`. */
        private val NUMBER = Regex("""%(\d+\$)?[\d.]*[df]""")

        /**
         * Reads every `assets/<namespace>/lang/<language>.json` of [packs], each a folder or a zip file. Later packs
         * override the keys of earlier ones.
         *
         * @throws java.io.IOException if a pack cannot be read.
         * @throws IllegalArgumentException if a language file is not a JSON object.
         */
        public fun read(vararg packs: Path): LanguageFiles {
            val languages = HashMap<Locale, HashMap<String, String>>()
            for (pack in packs) {
                if (pack.isDirectory()) {
                    readPack(pack, languages)
                } else {
                    FileSystems.newFileSystem(pack).use { readPack(it.getPath("/"), languages) }
                }
            }
            return LanguageFiles(languages)
        }

        private fun readPack(
            root: Path,
            languages: MutableMap<Locale, HashMap<String, String>>,
        ) {
            val assets = root.resolve("assets")
            if (!assets.exists()) return
            for (namespace in assets.listDirectoryEntries().sorted()) {
                val folder = namespace.resolve("lang")
                if (!folder.isDirectory()) continue
                for (file in folder.listDirectoryEntries().sorted()) {
                    if (file.extension != "json") continue
                    val locale = Translator.parseLocale(file.nameWithoutExtension) ?: continue
                    val texts = languages.getOrPut(locale, ::HashMap)
                    for ((key, value) in Json.parseToJsonElement(file.readText()).jsonObject) {
                        if (value is JsonPrimitive && value.isString) texts[key] = value.content.replace(NUMBER, "%$1s")
                    }
                }
            }
        }
    }
}
