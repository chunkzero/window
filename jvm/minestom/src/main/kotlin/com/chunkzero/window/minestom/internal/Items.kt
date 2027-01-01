package com.chunkzero.window.minestom.internal

import com.chunkzero.window.Tooltip
import com.chunkzero.window.host.ItemTooltip
import com.chunkzero.window.host.WindowItem
import net.kyori.adventure.key.Key
import net.kyori.adventure.nbt.CompoundBinaryTag
import net.kyori.adventure.text.Component
import net.kyori.adventure.text.format.TextDecoration
import net.minestom.server.component.DataComponent
import net.minestom.server.component.DataComponents
import net.minestom.server.item.ItemStack
import net.minestom.server.item.Material
import net.minestom.server.item.component.AttributeList
import net.minestom.server.item.component.CustomData
import net.minestom.server.item.component.TooltipDisplay

private val HIDDEN_TOOLTIP = TooltipDisplay(true, emptySet())

/** Keeps the client from wrapping lines, which would break up hover text and lines authored at their full width. */
private val UNSPLIT_TOOLTIP = TooltipDisplay(false, emptySet()).withSplitLines(false)

/** Translates [item] to the paper item Window renders with its model. */
internal fun itemStack(item: WindowItem): ItemStack =
    when (item) {
        is WindowItem.Hitbox -> {
            val builder = paper(item.model.asString())
            val tooltip = item.tooltip
            if (tooltip == null) {
                builder.set(DataComponents.TOOLTIP_DISPLAY, HIDDEN_TOOLTIP)
            } else {
                builder
                    .set(DataComponents.CUSTOM_NAME, tooltip.title)
                    .set(DataComponents.LORE, tooltip.lines)
                    .set(DataComponents.TOOLTIP_DISPLAY, UNSPLIT_TOOLTIP)
            }
            item.tooltipStyle?.let { builder.set(DataComponents.TOOLTIP_STYLE, it.asString()) }
            builder.build()
        }

        is WindowItem.AnvilSeed -> {
            val builder =
                paper(item.model.asString())
                    .set(DataComponents.CUSTOM_NAME, Component.text(item.text))
                    .set(DataComponents.TOOLTIP_DISPLAY, HIDDEN_TOOLTIP)
                    .remove(DataComponents.ENCHANTMENTS)
            if (item.revision != 0) {
                val revision = CompoundBinaryTag.builder().putInt("window_input_revision", item.revision).build()
                builder.set(DataComponents.CUSTOM_DATA, CustomData(revision))
            }
            builder.build()
        }
    }

private fun paper(model: String): ItemStack.Builder =
    ItemStack
        .builder(Material.PAPER)
        .set(DataComponents.ITEM_MODEL, model)
        .set(DataComponents.MAX_STACK_SIZE, 1)

/** This stack with what [change] makes of its tooltip. */
internal fun ItemStack.withTooltip(change: (ItemTooltip) -> ItemTooltip): ItemStack {
    if (isAir) return this
    val display = get(DataComponents.TOOLTIP_DISPLAY) ?: TooltipDisplay.EMPTY
    // The client slants custom names.
    val name =
        get(DataComponents.CUSTOM_NAME)
            ?: Component
                .text()
                .decoration(TextDecoration.ITALIC, false)
                .append(get(DataComponents.ITEM_NAME) ?: Component.translatable(material().translationKey()))
                .build()
    val own = if (display.hideTooltip()) null else Tooltip(name, get(DataComponents.LORE).orEmpty())
    val hasMore = own != null && TOOLTIP_LINES.any { it !in display.hiddenComponents() && addsLines(it) }
    val next = change(ItemTooltip(own, get(DataComponents.TOOLTIP_STYLE)?.let(Key::key), hasMore))
    val text = next.text ?: return with(DataComponents.TOOLTIP_DISPLAY, display.withHideTooltip(true))
    return with { builder ->
        builder.set(DataComponents.CUSTOM_NAME, text.title).set(DataComponents.LORE, text.lines)
        val style = next.style
        if (style == null) {
            builder.remove(DataComponents.TOOLTIP_STYLE)
        } else {
            builder.set(DataComponents.TOOLTIP_STYLE, style.asString())
        }
        if (own == null ||
            (hasMore && !next.hasMore)
        ) {
            builder.set(DataComponents.TOOLTIP_DISPLAY, TooltipDisplay(false, TOOLTIP_LINES))
        }
    }
}

private fun ItemStack.addsLines(component: DataComponent<*>): Boolean =
    when (val value = get(component)) {
        null -> {
            false
        }

        is AttributeList -> {
            value.modifiers().any { it.display() !is AttributeList.Display.Hidden }
        }

        else -> {
            // Every item has empty enchantments, and signs and shelves have their own empty contents.
            value != PLAIN.get(component) &&
                !(component in EMPTY_BY_DEFAULT && value == ItemStack.of(material()).get(component))
        }
    }

private val PLAIN = ItemStack.of(Material.STONE)

private val EMPTY_BY_DEFAULT =
    setOf<DataComponent<*>>(
        DataComponents.CONTAINER,
        DataComponents.SIGN_TEXT_FRONT,
        DataComponents.SIGN_TEXT_BACK,
    )

/** The components besides the name and lore that the client shows in tooltips. */
private val TOOLTIP_LINES =
    EMPTY_BY_DEFAULT +
        setOf<DataComponent<*>>(
            DataComponents.TROPICAL_FISH_PATTERN,
            DataComponents.INSTRUMENT,
            DataComponents.MAP_ID,
            DataComponents.BEES,
            DataComponents.CONTAINER_LOOT,
            DataComponents.BANNER_PATTERNS,
            DataComponents.POT_DECORATIONS,
            DataComponents.WRITTEN_BOOK_CONTENT,
            DataComponents.CHARGED_PROJECTILES,
            DataComponents.FIREWORKS,
            DataComponents.FIREWORK_EXPLOSION,
            DataComponents.POTION_CONTENTS,
            DataComponents.JUKEBOX_PLAYABLE,
            DataComponents.TRIM,
            DataComponents.STORED_ENCHANTMENTS,
            DataComponents.ENCHANTMENTS,
            DataComponents.DYED_COLOR,
            DataComponents.SULFUR_CUBE_CONTENT,
            DataComponents.INTANGIBLE_PROJECTILE,
            DataComponents.UNBREAKABLE,
            DataComponents.OMINOUS_BOTTLE_AMPLIFIER,
            DataComponents.SUSPICIOUS_STEW_EFFECTS,
            DataComponents.BLOCK_STATE,
            DataComponents.CAN_BREAK,
            DataComponents.CAN_PLACE_ON,
            DataComponents.ATTRIBUTE_MODIFIERS,
            DataComponents.BUNDLE_CONTENTS,
        )
