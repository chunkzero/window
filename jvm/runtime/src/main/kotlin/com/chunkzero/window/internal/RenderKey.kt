package com.chunkzero.window.internal

/** A reactive render target: the unit a state read depends on and a flush re-renders. */
internal sealed interface RenderKey {
    /** A dynamic text slot in the title or HUD. */
    data class Slot(
        val name: String,
    ) : RenderKey

    /** A runtime sprite slot in the title. */
    data class Sprite(
        val name: String,
    ) : RenderKey

    /** A dynamic item region. */
    data class Item(
        val name: String,
    ) : RenderKey

    /** One cell of a repeated item collection. */
    data class CollectionCell(
        val name: String,
        val index: Int,
    ) : RenderKey

    /** The selected-cell sprite of a repeated item collection. */
    data class CollectionSelection(
        val name: String,
    ) : RenderKey

    /** A switch binding, selecting its case. */
    data class Switch(
        val name: String,
    ) : RenderKey

    /** A tint binding, picking its palette entry. */
    data class Tint(
        val name: String,
    ) : RenderKey

    /** A region's live tooltip. */
    data class Tooltip(
        val name: String,
    ) : RenderKey

    /** The web page a region's clicks open. */
    data class Link(
        val name: String,
    ) : RenderKey

    /** A bar binding, returning how much of it is filled. */
    data class Bar(
        val name: String,
    ) : RenderKey
}
