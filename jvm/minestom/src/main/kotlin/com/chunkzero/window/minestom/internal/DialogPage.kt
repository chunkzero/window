package com.chunkzero.window.minestom.internal

import com.chunkzero.window.host.DialogCell
import com.chunkzero.window.host.DialogLayout
import net.kyori.adventure.key.Key
import net.kyori.adventure.nbt.BinaryTag
import net.kyori.adventure.nbt.CompoundBinaryTag
import net.kyori.adventure.nbt.IntBinaryTag
import net.kyori.adventure.nbt.LongBinaryTag
import net.kyori.adventure.text.Component
import net.kyori.adventure.text.event.ClickEvent
import net.minestom.server.adventure.MinestomAdventure
import net.minestom.server.component.DataComponents
import net.minestom.server.dialog.Dialog
import net.minestom.server.dialog.DialogAction
import net.minestom.server.dialog.DialogActionButton
import net.minestom.server.dialog.DialogAfterAction
import net.minestom.server.dialog.DialogBody
import net.minestom.server.dialog.DialogMetadata
import net.minestom.server.item.ItemStack
import net.minestom.server.item.Material
import net.minestom.server.item.component.CustomModelData

/** What a dialog shows: two equal pages look the same to the client. */
internal data class DialogPage(
    val title: Component,
    val header: Component,
    val footer: Component?,
    /** The stack of every cell. */
    val stacks: List<ItemStack>,
    /** The URL each cell of a link opens, or `null` for nothing. */
    val links: Map<Int, String?>,
)

/**
 * The clicks of one dialog session, as custom click actions. Their payload names the [session], a random number, so
 * that a click from an earlier dialog, or one the client made up, reads as nothing.
 */
internal class DialogClicks(
    private val session: Long,
) {
    /** The payload of a click on [cell], or of the exit action for [EXIT]. */
    fun payload(cell: Int): CompoundBinaryTag =
        CompoundBinaryTag
            .builder()
            .putLong(SESSION, session)
            .putInt(CELL, cell)
            .build()

    /** The cell, or [EXIT], that [key] and [payload] name; `null` unless they are of this session. */
    fun cell(
        key: Key,
        payload: BinaryTag?,
    ): Int? {
        if (key != KEY || payload !is CompoundBinaryTag) return null
        if ((payload.get(SESSION) as? LongBinaryTag)?.value() != session) return null
        return (payload.get(CELL) as? IntBinaryTag)?.value()
    }

    companion object {
        val KEY: Key = Key.key("window", "dialog")
        const val EXIT = -1
        private const val SESSION = "session"
        private const val CELL = "cell"
    }
}

/** The dialog that shows [page], laid out by [layout], with its clicks named by [clicks]. */
internal fun dialog(
    layout: DialogLayout,
    page: DialogPage,
    clicks: DialogClicks,
): Dialog {
    val entry = layout.entry
    val models =
        page.stacks.mapIndexed { cell, stack -> if (stack.isAir) "" else layout.sceneModel(cell, itemModel(stack)) }
    val texts =
        layout.compose(
            page.title,
            page.stacks.mapIndexed { index, stack ->
                if (stack.isAir) return@mapIndexed null
                val click =
                    if (index in page.links) {
                        page.links[index]?.let { ClickEvent.openUrl(it) }
                    } else {
                        ClickEvent.custom(DialogClicks.KEY, MinestomAdventure.wrapNbt(clicks.payload(index)))
                    }
                val count = if (models[index].isEmpty()) 1 else stack.amount()
                DialogCell(click, tooltip(stack), count)
            },
        )
    val scene = DialogBody.PlainMessage(texts.main, entry.main.width)
    return Dialog.Notice(
        DialogMetadata(
            page.header,
            null,
            true,
            false,
            DialogAfterAction.NONE,
            listOf(
                DialogBody.PlainMessage(texts.top, entry.top.width),
                DialogBody.Item(sceneStack(layout, page.stacks, models), scene, false, false, 1, 1),
            ),
            emptyList(),
        ),
        DialogActionButton(
            page.footer ?: Component.empty(),
            null,
            entry.footer?.width ?: 1,
            DialogAction.Custom(DialogClicks.KEY, clicks.payload(DialogClicks.EXIT)),
        ),
    )
}

private fun tooltip(stack: ItemStack) =
    if (stack.get(DataComponents.TOOLTIP_DISPLAY)?.hideTooltip() == true) null else stack.asHoverEvent()

/**
 * The stack whose item model draws the items of every cell, and which carries the skin of the first player head among
 * them. It has one profile, so every head of a page shows the same skin.
 */
private fun sceneStack(
    layout: DialogLayout,
    stacks: List<ItemStack>,
    models: List<String>,
): ItemStack {
    val scene = layout.entry.scene ?: return ItemStack.of(Material.PAPER).with(DataComponents.ITEM_MODEL, NO_MODEL)
    val builder =
        ItemStack
            .builder(Material.PAPER)
            .set(DataComponents.ITEM_MODEL, scene)
            .set(DataComponents.CUSTOM_MODEL_DATA, CustomModelData(emptyList(), emptyList(), models, emptyList()))
    stacks.firstNotNullOfOrNull { it.get(DataComponents.PROFILE) }?.let { builder.set(DataComponents.PROFILE, it) }
    return builder.build()
}

private fun itemModel(stack: ItemStack): String =
    stack.get(DataComponents.ITEM_MODEL) ?: stack.material().key().asString()

/** A vanilla item model that draws nothing. */
private const val NO_MODEL = "minecraft:air"
