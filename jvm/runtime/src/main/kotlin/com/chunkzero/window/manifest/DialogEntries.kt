package com.chunkzero.window.manifest

import kotlinx.serialization.Serializable

/**
 * The screen of a dialog, which is a `minecraft:notice`: two bodies of text, of which the second describes the item
 * drawing the page's items, the title above them, and the exit button. Every text here starts where its body's line
 * starts.
 *
 * The button's action also runs on Esc. Its `after_action` is `none`, so the host has to close the screen when it
 * receives the action.
 */
@Serializable
public data class DialogEntry(
    /** The body holding the title and the cells that are [DialogCellEntry.above]. */
    val top: DialogBodyEntry,
    /** The body holding the other cells. */
    val main: DialogBodyEntry,
    /**
     * The item model drawing the items of every cell, which picks each one's by the string at the cell's index in the
     * stack's `custom_model_data`. Null when no cell shows items.
     */
    val scene: String? = null,
    /**
     * The cells, in the order their [DialogCellEntry.hit] texts have to be written: the client gives a click to the
     * last one under the mouse. A cell's index is its container slot.
     */
    val cells: List<DialogCellEntry> = emptyList(),
    /** The dialog's title. */
    val header: DialogHeaderEntry,
    /** What the exit button draws; null for a button one pixel wide. */
    val footer: DialogFooterEntry? = null,
)

/** A body of text in a dialog. */
@Serializable
public data class DialogBodyEntry(
    /** The width of the body. */
    val width: Int,
    /** The text that ends it, after any number of net-zero texts. */
    val end: String,
)

/** A part of a dialog that holds a stack and takes clicks: an item, or a region. */
@Serializable
public data class DialogCellEntry(
    /** Left edge of its item, or of the region, in canvas pixels. */
    val x: Int,
    /** Top edge of its item, or of the region, in canvas pixels. */
    val y: Int,
    val width: Int,
    val height: Int,
    /** The spacers before [hit]. They must not carry its click: the client would find it under the whole way there. */
    val lead: String,
    /** The invisible text over the cell that carries its click and its tooltip, and returns the cursor to the start. */
    val hit: String,
    /** Whether it is in the top body. */
    val above: Boolean = false,
    /** The item models it can show; empty for a region, whose stack is never drawn. */
    val models: List<String> = emptyList(),
    /** How the count of its stack is drawn; null for a region and for a cell in the top body. */
    val count: DialogCountEntry? = null,
)

/** Where the count of a stack is drawn. */
@Serializable
public data class DialogCountEntry(
    /** Where the count ends, from the start of the line. */
    val right: Int,
    /** The font placing it. */
    val font: String,
)

/** What the title of a dialog draws. */
@Serializable
public data class DialogHeaderEntry(
    /** Where the title starts drawing `[x, y]`. Its slots and art are placed from here. */
    val origin: List<Int>,
    /** The text that ends it, after any number of net-zero texts. Its width decides where the client puts the title. */
    val end: String,
    /** The net-zero text of its static art. */
    val static: String = "",
    /** Its runtime layers in authored tree order. They are not among [WindowEntry.layers]. */
    val layers: List<LayerEntry> = emptyList(),
)

/** What the exit button of a dialog draws. */
@Serializable
public data class DialogFooterEntry(
    /** The width of the button. */
    val width: Int,
    /** Where its label starts drawing `[x, y]`. The footer's slots and art are placed from here. */
    val origin: List<Int>,
    /** The net-zero text of its static art. */
    val static: String = "",
    /** Its runtime layers in authored tree order. They are not among [WindowEntry.layers]. */
    val layers: List<LayerEntry> = emptyList(),
)
