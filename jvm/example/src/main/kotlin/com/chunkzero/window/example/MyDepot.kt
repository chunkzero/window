package com.chunkzero.window.example

import com.chunkzero.window.Tooltip
import com.chunkzero.window.WindowCollection
import com.chunkzero.window.example.generated.DepotView
import net.kyori.adventure.text.Component
import net.kyori.adventure.text.format.NamedTextColor
import net.kyori.adventure.text.format.TextDecoration
import net.minestom.server.component.DataComponents
import net.minestom.server.entity.Player
import net.minestom.server.item.ItemStack
import net.minestom.server.item.Material
import net.minestom.server.timer.Task
import net.minestom.server.timer.TaskSchedule

/** What the depot sells; each good has an item model of its own in the example pack. */
private enum class Good(
    val title: String,
    val price: Int,
    val shelf: DepotView.Shelf,
    val note: String,
) {
    GOLD("Gold", 18, DepotView.Shelf.METALS, "Soft"),
    IRON("Iron", 9, DepotView.Shelf.METALS, "Sturdy"),
    COPPER("Copper", 7, DepotView.Shelf.METALS, "Conducts"),
    REDSTONE("Redstone", 11, DepotView.Shelf.GEMS, "Hums"),
    LAPIS("Lapis", 12, DepotView.Shelf.GEMS, "Deep blue"),
    QUARTZ("Quartz", 14, DepotView.Shelf.GEMS, "Clear"),
    AMETHYST("Amethyst", 21, DepotView.Shelf.GEMS, "Sings"),
    ECHO("Echo", 60, DepotView.Shelf.GEMS, "Whispers"),
    ;

    fun stack(amount: Int = 1): ItemStack =
        modelStack(
            name.lowercase(),
            title,
            Component.text("$price coins each", NamedTextColor.GOLD),
            Component.text(note, NamedTextColor.GRAY),
        ).withAmount(amount)
}

/**
 * The depot, a dialog: pick goods from the shelf, load them into the crate, and seal it. A train leaves every
 * [TRAIN_SECONDS] and takes a sealed crate with it.
 */
class MyDepot(
    player: Player,
    private val market: Market,
) : DepotView(player) {
    private var coins by state(0)
    private var count by state(1)
    private var contents by state(emptyMap<Good, Int>())
    private var seconds by state(TRAIN_SECONDS)
    private var feedback by state<String?>(null)
    private var clock: Task? = null

    private val shelfGoods =
        list(cells = GOODS_SIZE, key = Good::name) {
            Good.entries.filter { shelf == Shelf.ALL || it.shelf == shelf }
        }

    override val goods: WindowCollection<ItemStack> =
        shelfGoods.items(Good::stack) { good, _ ->
            shelfGoods.select(good)
            count = 1
            feedback = null
        }

    private val good: Good get() = shelfGoods.selected ?: Good.GOLD
    private val loaded: Int get() = contents.values.sum()

    override fun onOpen() {
        coins = market.balanceOf(player)
        clock =
            player
                .scheduler()
                .buildTask(::tick)
                .repeat(TaskSchedule.seconds(1))
                .schedule()
    }

    override fun onClose() {
        clock?.cancel()
    }

    private fun tick() {
        if (seconds > 1) {
            seconds--
            return
        }
        seconds = TRAIN_SECONDS
        if (sealed && loaded > 0) {
            feedback = "Shipped $loaded goods"
            contents = emptyMap()
            sealed = false
        } else {
            feedback = "The train left without you"
        }
    }

    override fun sample(): ItemStack = good.stack(count)

    override fun goodName(): Component = Component.text(good.title)

    override fun goodPrice(): Component = Component.text(good.price)

    override fun goodNote(): Component = Component.text(good.note)

    override fun loadCount(): Component = Component.text("Load $count")

    override fun canLoadLess(): Boolean = count > 1

    override fun canLoadMore(): Boolean = count < CRATE_CAPACITY - loaded

    override fun onLoadLess() {
        count--
    }

    override fun onLoadMore() {
        count++
    }

    override fun canLoad(): Boolean = obstacle() == null

    /** Why the goods can't be loaded. */
    private fun obstacle(): String? =
        when {
            sealed -> "The crate is sealed"
            loaded + count > CRATE_CAPACITY -> "The crate is too full"
            good !in contents && contents.size == CRATE_LINE_SIZE -> "The crate has no room for other goods"
            good.price * count > coins -> "It costs more than you have"
            else -> null
        }

    override fun loadTooltip(): Tooltip =
        Tooltip(
            Component.text("$count ${good.title}"),
            listOf(
                Component.text("${good.price * count} coins", NamedTextColor.GOLD),
                obstacle()?.let { Component.text(it, NamedTextColor.RED) } ?: Component.text("Goes into the crate"),
            ),
        )

    override fun loadLabel(): Component = Component.text("Load for ${good.price * count}")

    override fun onLoad() {
        val balance = market.purchase(player, good.price * count) ?: return
        coins = balance
        contents = contents + (good to (contents[good] ?: 0) + count)
        feedback = "Loaded $count ${good.title}"
        count = 1
    }

    override fun crate(): ItemStack = CRATE

    override fun crateTooltip(): Tooltip =
        Tooltip(
            Component.text("Your crate"),
            contents.map { (good, amount) -> Component.text("$amount ${good.title}") } +
                Component.text(if (sealed) "Leaves with the next train" else "Seal it to send it", NamedTextColor.GOLD),
        )

    override fun crateItem(index: Int): ItemStack? = line(index)?.let { (good, amount) -> good.stack(amount) }

    override fun crateLine(index: Int): Component =
        line(index)?.let { (good, _) -> Component.text(good.title) }
            ?: Component.text("Empty", NamedTextColor.GRAY)

    override fun crateFill(): Float = loaded.toFloat() / CRATE_CAPACITY

    override fun crateTotal(): Component = Component.text("$loaded of $CRATE_CAPACITY")

    override fun onSealedChanged(value: Boolean) {
        feedback = if (value) "Ready for the train" else null
    }

    override fun train(): Component = Component.text("0:%02d".format(seconds))

    override fun trainPage(): String = "https://minecraft.wiki/w/Minecart"

    override fun leave(): Component = Component.text(if (loaded > 0) "Leave the crate behind" else "Leave the depot")

    override fun status(): Component = Component.text(feedback ?: "${shelfGoods.size} goods")

    override fun balance(): Component = Component.text(coins)

    override fun page(): Component = Component.text("${shelfGoods.page} of ${shelfGoods.pageCount}")

    override fun canPrevious(): Boolean = shelfGoods.canPrevious()

    override fun canNext(): Boolean = shelfGoods.canNext()

    override fun onPrevious() = shelfGoods.previous()

    override fun onNext() = shelfGoods.next()

    override fun onShelfChanged(value: Shelf) {
        shelfGoods.reset()
        count = 1
        feedback = null
    }

    private fun line(index: Int): Pair<Good, Int>? = contents.entries.elementAtOrNull(index)?.toPair()
}

private const val TRAIN_SECONDS = 45
private const val CRATE_CAPACITY = 24

private val CRATE by lazy {
    modelStack("crate", "Your crate")
}

/** A named stack drawn with the example pack's item model `foundry:[model]`. */
private fun modelStack(
    model: String,
    name: String,
    vararg lore: Component,
): ItemStack =
    ItemStack
        .builder(Material.PAPER)
        .set(DataComponents.ITEM_MODEL, "foundry:$model")
        .set(DataComponents.CUSTOM_NAME, Component.text(name).decoration(TextDecoration.ITALIC, false))
        .set(DataComponents.LORE, lore.map { it.decoration(TextDecoration.ITALIC, false) })
        .build()
