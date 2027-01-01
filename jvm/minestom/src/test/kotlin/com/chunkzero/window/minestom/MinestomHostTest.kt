package com.chunkzero.window.minestom

import com.chunkzero.window.Click
import com.chunkzero.window.SlotArea
import com.chunkzero.window.SlotRef
import com.chunkzero.window.Tooltip
import com.chunkzero.window.host.ContainerKind
import com.chunkzero.window.host.ContainerListener
import com.chunkzero.window.host.ItemTooltip
import com.chunkzero.window.host.WindowItem
import io.kotest.core.spec.style.StringSpec
import io.kotest.matchers.shouldBe
import io.kotest.matchers.shouldNotBe
import net.kyori.adventure.key.Key
import net.kyori.adventure.nbt.CompoundBinaryTag
import net.kyori.adventure.text.Component
import net.kyori.adventure.text.format.TextDecoration
import net.minestom.server.component.DataComponents
import net.minestom.server.event.EventDispatcher
import net.minestom.server.event.inventory.InventoryPreClickEvent
import net.minestom.server.item.ItemStack
import net.minestom.server.item.Material
import net.minestom.server.item.component.CustomData
import net.minestom.server.item.component.EnchantmentList
import net.minestom.server.item.component.TooltipDisplay
import net.minestom.server.item.enchant.Enchantment
import net.minestom.server.inventory.click.Click as MinestomClick

class MinestomHostTest :
    StringSpec({
        "hosts are equal when they share a player" {
            val player = MinestomFixture().player

            MinestomHost(player) shouldBe MinestomHost(player)
            MinestomHost(player).hashCode() shouldBe MinestomHost(player).hashCode()
            MinestomHost(MinestomFixture().player) shouldNotBe MinestomHost(player)
        }

        "pre-clicks on the player region of the opened inventory are normalised by container size" {
            val fixture = MinestomFixture()
            val clicks = mutableListOf<Click>()
            val container = fixture.host.open(ContainerKind.CHEST_3_ROW, Component.text("w"), Clicks(clicks))

            EventDispatcher.call(
                InventoryPreClickEvent(
                    fixture.player.openInventory,
                    fixture.player,
                    MinestomClick.RightShift(container.size + 18),
                ),
            )

            clicks shouldBe listOf(Click(SlotRef(SlotArea.PLAYER, 18), shift = true, right = true))
        }

        "anvil seeds hide their tooltip, hold no enchantments, and carry their revision" {
            val host = MinestomFixture().host
            val seed = host.item(WindowItem.AnvilSeed(Key.key("window", "gui/hitbox"), "maps", revision = 4))

            seed.has(DataComponents.ENCHANTMENTS) shouldBe false
            seed.get(DataComponents.CUSTOM_NAME) shouldBe Component.text("maps")
            seed.get(DataComponents.ITEM_MODEL) shouldBe "window:gui/hitbox"
            seed.get(DataComponents.TOOLTIP_DISPLAY) shouldBe TooltipDisplay(true, emptySet())
            seed.get(DataComponents.CUSTOM_DATA) shouldBe
                CustomData(CompoundBinaryTag.builder().putInt("window_input_revision", 4).build())
            host
                .item(
                    WindowItem.AnvilSeed(Key.key("window", "gui/hitbox"), "maps"),
                ).has(DataComponents.CUSTOM_DATA) shouldBe
                false
        }

        "hitboxes use their tooltip verbatim, or hide it" {
            val host = MinestomFixture().host
            val model = Key.key("window", "gui/hitbox")
            val tooltip = Tooltip(Component.text("Home"), listOf(Component.text("Go home")))

            val shown = host.item(WindowItem.Hitbox(model, tooltip))
            val hidden = host.item(WindowItem.Hitbox(model, null))
            val styled = host.item(WindowItem.Hitbox(model, tooltip, Key.key("window", "hover")))

            shown.get(DataComponents.CUSTOM_NAME) shouldBe tooltip.title
            shown.get(DataComponents.LORE) shouldBe tooltip.lines
            shown.get(DataComponents.TOOLTIP_DISPLAY) shouldBe TooltipDisplay(false, false, emptySet())
            shown.get(DataComponents.MAX_STACK_SIZE) shouldBe 1
            shown.has(DataComponents.TOOLTIP_STYLE) shouldBe false
            styled.get(DataComponents.TOOLTIP_STYLE) shouldBe "window:hover"
            hidden.get(DataComponents.TOOLTIP_DISPLAY) shouldBe TooltipDisplay(true, emptySet())
            hidden.get(DataComponents.MAX_STACK_SIZE) shouldBe 1
        }

        "an item's tooltip is its name and lore, and tells whether the client adds to them" {
            val host = MinestomFixture().host

            fun tooltip(item: ItemStack): ItemTooltip {
                lateinit var seen: ItemTooltip
                host.changeTooltip(item) { it.also { seen = it } }
                return seen
            }
            val lore = listOf(Component.text("Shines"))
            val named = ItemStack.of(Material.PAPER).withCustomName(Component.text("Gem")).withLore(lore)
            tooltip(named) shouldBe ItemTooltip(Tooltip(Component.text("Gem"), lore), null, hasMore = false)
            val stone = tooltip(ItemStack.of(Material.STONE)).text!!.title
            stone.decoration(TextDecoration.ITALIC) shouldBe TextDecoration.State.FALSE
            stone.children() shouldBe listOf(Component.translatable("block.minecraft.stone"))

            for (material in listOf(Material.PLAYER_HEAD, Material.OAK_SIGN, Material.OAK_SHELF)) {
                tooltip(ItemStack.of(material)).hasMore shouldBe false
            }
            val sword = ItemStack.of(Material.DIAMOND_SWORD)
            tooltip(sword).hasMore shouldBe true
            tooltip(sword.withoutExtraTooltip()).hasMore shouldBe false
            tooltip(ItemStack.of(Material.POTION)).hasMore shouldBe true
            val enchanted = named.with(DataComponents.ENCHANTMENTS, EnchantmentList(Enchantment.SHARPNESS, 1))
            tooltip(enchanted).hasMore shouldBe true
        }

        "a changed tooltip replaces the name and lore, and all of a hidden one" {
            val host = MinestomFixture().host
            val changed = Tooltip(Component.text("New"), listOf(Component.text("line")))
            val style = Key.key("window", "hover")
            val sword = ItemStack.of(Material.DIAMOND_SWORD, 1)

            val shown = host.changeTooltip(sword) { it.copy(text = changed) }
            shown.get(DataComponents.CUSTOM_NAME) shouldBe changed.title
            shown.get(DataComponents.LORE) shouldBe changed.lines
            shown.without(DataComponents.CUSTOM_NAME).without(DataComponents.LORE) shouldBe
                sword.without(DataComponents.CUSTOM_NAME).without(DataComponents.LORE)

            val hiding = sword.with(DataComponents.TOOLTIP_DISPLAY, TooltipDisplay(true, emptySet()))
            val revealed =
                host.changeTooltip(hiding) {
                    it.text shouldBe null
                    it.copy(text = changed, style = style)
                }
            val display = revealed.get(DataComponents.TOOLTIP_DISPLAY)!!
            display.hideTooltip() shouldBe false
            (DataComponents.ATTRIBUTE_MODIFIERS in display.hiddenComponents()) shouldBe true
            revealed.get(DataComponents.TOOLTIP_STYLE) shouldBe "window:hover"

            val styled = sword.with(DataComponents.TOOLTIP_STYLE, "test:style")
            val alone = host.changeTooltip(styled) { ItemTooltip(changed, null, hasMore = false) }
            alone.has(DataComponents.TOOLTIP_STYLE) shouldBe false
            val only = alone.get(DataComponents.TOOLTIP_DISPLAY)!!
            (DataComponents.ATTRIBUTE_MODIFIERS in only.hiddenComponents()) shouldBe true

            host.changeTooltip(ItemStack.AIR) { error("an empty item has no tooltip") } shouldBe ItemStack.AIR
        }
    })

private class Clicks(
    private val clicks: MutableList<Click>,
) : ContainerListener {
    override fun onClick(
        slot: SlotRef,
        shift: Boolean,
        right: Boolean,
    ) {
        clicks += Click(slot, shift, right)
    }

    override fun onClose() = Unit

    override fun onAnvilInput(text: String) = Unit

    override fun onPong(id: Int) = Unit

    override fun onSettingsChange() = Unit
}
