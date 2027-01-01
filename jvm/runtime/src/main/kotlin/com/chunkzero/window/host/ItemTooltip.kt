package com.chunkzero.window.host

import com.chunkzero.window.Tooltip
import net.kyori.adventure.key.Key

/** What the client shows while the player points at an item of a dialog. */
public data class ItemTooltip(
    /** The name and lore of the item, or `null` when it hides its tooltip. */
    val text: Tooltip?,
    /** The item's tooltip style; `null` is the client's own. */
    val style: Key?,
    /** Whether the client adds something to [text], such as enchantments. */
    val hasMore: Boolean,
)
