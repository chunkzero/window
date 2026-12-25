package com.chunkzero.window.internal

import net.kyori.adventure.text.format.NamedTextColor

private const val SECTION_SIGN = '§'
private const val REPLACEMENT_CHARACTER = 0xFFFD

/** The colors of the codes `0`-`9` and `a`-`f`. */
private val LEGACY_COLORS =
    listOf(
        NamedTextColor.BLACK,
        NamedTextColor.DARK_BLUE,
        NamedTextColor.DARK_GREEN,
        NamedTextColor.DARK_AQUA,
        NamedTextColor.DARK_RED,
        NamedTextColor.DARK_PURPLE,
        NamedTextColor.GOLD,
        NamedTextColor.GRAY,
        NamedTextColor.DARK_GRAY,
        NamedTextColor.BLUE,
        NamedTextColor.GREEN,
        NamedTextColor.AQUA,
        NamedTextColor.RED,
        NamedTextColor.LIGHT_PURPLE,
        NamedTextColor.YELLOW,
        NamedTextColor.WHITE,
    )

/**
 * Visits the code points the client renders for one literal text run, with each one's bold state, the index in
 * [text] just past it, and the color a code gave it, if any.
 *
 * Mirrors the client's `StringDecomposer.iterateFormatted`: `§` and the following char are never
 * rendered, and a trailing lone `§` is dropped. Codes are case-insensitive: `l` turns bold on, color
 * codes (`0`-`9`, `a`-`f`) turn it off, `r` restores [baseBold] and the run's own color, and other codes keep it. Unpaired
 * surrogates render as U+FFFD.
 */
internal fun forEachRenderedCodePoint(
    text: String,
    baseBold: Boolean,
    action: (codePoint: Int, bold: Boolean, end: Int, color: NamedTextColor?) -> Unit,
) {
    var bold = baseBold
    var color: NamedTextColor? = null
    var i = 0
    while (i < text.length) {
        val char = text[i]
        when {
            char == SECTION_SIGN -> {
                if (i + 1 >= text.length) return
                bold = legacyBold(text[i + 1], bold, baseBold)
                color = legacyColor(text[i + 1], color)
                i += 2
            }

            char.isHighSurrogate() && i + 1 < text.length && text[i + 1].isLowSurrogate() -> {
                action(Character.toCodePoint(char, text[i + 1]), bold, i + 2, color)
                i += 2
            }

            else -> {
                action(if (char.isSurrogate()) REPLACEMENT_CHARACTER else char.code, bold, i + 1, color)
                i++
            }
        }
    }
}

private fun legacyColor(
    code: Char,
    color: NamedTextColor?,
): NamedTextColor? =
    when (val lower = code.lowercaseChar()) {
        in '0'..'9' -> LEGACY_COLORS[lower - '0']
        in 'a'..'f' -> LEGACY_COLORS[lower - 'a' + 10]
        'r' -> null
        else -> color
    }

private fun legacyBold(
    code: Char,
    bold: Boolean,
    baseBold: Boolean,
): Boolean =
    when (code.lowercaseChar()) {
        in '0'..'9', in 'a'..'f' -> false
        'l' -> true
        'r' -> baseBold
        else -> bold
    }
