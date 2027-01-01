package com.chunkzero.window.host

import com.chunkzero.window.internal.TitleComposer
import com.chunkzero.window.internal.appendAll
import com.chunkzero.window.manifest.DialogCellEntry
import com.chunkzero.window.manifest.DialogEntry
import net.kyori.adventure.text.Component
import net.kyori.adventure.text.event.ClickEvent
import net.kyori.adventure.text.event.HoverEventSource
import org.slf4j.LoggerFactory
import java.net.URI
import java.util.concurrent.ConcurrentHashMap

/** What a [WindowHost] builds the page of a dialog from: its [entry], and the texts of its two bodies. */
public class DialogLayout internal constructor(
    private val name: String,
    /** The compiled screen. The index of a cell is its container slot. */
    public val entry: DialogEntry,
    private val composer: TitleComposer,
) {
    private val unknownModels: MutableSet<Pair<Int, String>> = ConcurrentHashMap.newKeySet()
    private val badLinks: MutableSet<String> = ConcurrentHashMap.newKeySet()

    /**
     * The texts of both bodies. [cells] holds what each cell of [entry] shows; `null` is a cell without a stack, which
     * takes no clicks.
     */
    public fun compose(
        title: Component,
        cells: List<DialogCell?>,
    ): DialogTexts {
        fun hits(above: Boolean): List<Component> =
            entry.cells.indices.filter { entry.cells[it].above == above }.flatMap { index ->
                val cell = cells[index] ?: return@flatMap emptyList()
                val (lead, hit) = entry.cells[index].run { Component.text(lead) to Component.text(hit) }
                listOf(lead, hit.clickEvent(cell.click).hoverEvent(cell.hover))
            }

        val counts =
            entry.cells.zip(cells).mapNotNull { (entry, cell) ->
                val count = entry.count ?: return@mapNotNull null
                if (cell == null || cell.count <= 1) null else composer.renderCount(count, cell.count)
            }
        return DialogTexts(
            top = Component.empty().appendAll(listOf(title, composer.spaced(hits(above = true), entry.top.end))),
            main = composer.spaced(hits(above = false) + counts, entry.main.end),
        )
    }

    /**
     * What selects [model], the item model of the stack in [cell], in [DialogEntry.scene]: the model itself, or an
     * empty string, which draws nothing, when it is not one of the cell's [DialogCellEntry.models]. The latter is
     * logged once per cell and model.
     */
    public fun sceneModel(
        cell: Int,
        model: String,
    ): String {
        val models = entry.cells[cell].models
        if (models.isEmpty()) return ""
        if (model in models) return model
        if (unknownModels.add(cell to model)) {
            LOGGER.warn("Cell {} of dialog '{}' cannot show item model '{}'; it lists {}", cell, name, model, models)
        }
        return ""
    }

    /**
     * [url] of link [name], or `null` when it is not a web page to clients, which drop the whole dialog over one they
     * can't read. That is logged once per link.
     */
    internal fun webPage(
        name: String,
        url: String,
    ): String? {
        val scheme = runCatching { URI(url).scheme }.getOrNull()
        if (scheme.equals("http", ignoreCase = true) || scheme.equals("https", ignoreCase = true)) return url
        if (badLinks.add(name)) LOGGER.warn("Link '{}' of dialog '{}' is not an http or https URL", name, this.name)
        return null
    }

    private companion object {
        val LOGGER = LoggerFactory.getLogger(DialogLayout::class.java)
    }
}

/** What a cell with a stack shows and does. */
public class DialogCell(
    /** Runs when the cell is clicked; `null` when there is nothing to click. */
    public val click: ClickEvent<*>?,
    /** Shows the stack's tooltip; `null` when it has none. */
    public val hover: HoverEventSource<*>?,
    /** The size of the stack, drawn when above 1. */
    public val count: Int,
)

/** The texts of a dialog's two bodies. */
public class DialogTexts(
    public val top: Component,
    public val main: Component,
)
