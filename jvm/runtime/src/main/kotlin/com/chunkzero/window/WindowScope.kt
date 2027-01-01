package com.chunkzero.window

import net.kyori.adventure.text.Component

/**
 * The binding surface available inside [WindowView.bind].
 *
 * A view declares how each dynamic slot renders and how each button responds. Every dynamic slot in
 * the compiled definition must be bound exactly once; static labels (definition slots carrying
 * `text`) render automatically and must not be bound. Every action a region names must either be
 * bound here or have a `default_action`; actions in the `window:` namespace, such as
 * `window:close`, are run by the runtime and cannot be bound.
 *
 * Bindings are fixed once `bind()` returns: calling any binder on a retained scope afterwards, such
 * as from `onOpen`, throws [IllegalStateException].
 *
 * @param I the host's native item type.
 */
public interface WindowScope<I : Any> {
    /**
     * Binds a dynamic slot to a [render] lambda producing its current [Component].
     *
     * The lambda is re-invoked whenever a reactive state it reads changes. Its width is measured
     * from the plain-text content of the returned component (styling is preserved).
     *
     * @throws IllegalArgumentException if [name] is not a dynamic slot of the window.
     */
    public fun slot(
        name: String,
        render: () -> Component,
    )

    /**
     * Binds a runtime sprite slot to a [render] lambda producing a sprite id from the compiled
     * Window sprite catalog, or `null` to draw nothing.
     *
     * @throws IllegalArgumentException if [name] is not a dynamic sprite slot of the window.
     */
    public fun sprite(
        name: String,
        render: () -> String?,
    )

    /**
     * Binds the action [name] to a [handler] invoked on each click within the slots of an active
     * region naming it, such as a button's.
     *
     * @throws IllegalArgumentException if [name] is not an action of the window.
     */
    public fun button(
        name: String,
        handler: (Click) -> Unit,
    )

    /**
     * Binds a dynamic inventory item region.
     *
     * The rendered item is placed into every slot owned by the item region.
     */
    public fun item(
        name: String,
        render: () -> I?,
    )

    /**
     * Binds a dynamic repeated inventory item collection.
     *
     * [render] is called once per authored collection cell. [handler] receives the cell index that
     * was clicked.
     */
    public fun collection(
        name: String,
        render: (Int) -> I?,
        handler: (IndexedClick) -> Unit,
    )

    /**
     * Binds a repeated inventory item collection to [source]: its items, its clicks when the
     * collection accepts them, and its selected cell when the collection has a selected sprite.
     *
     * @throws IllegalArgumentException if [name] is not a collection of the window.
     */
    public fun collection(
        name: String,
        source: WindowCollection<I>,
    )

    /** Binds a display-only repeated inventory item collection. */
    public fun collectionItem(
        name: String,
        render: (Int) -> I?,
    )

    /**
     * Binds the selected cell of a collection with a selected sprite. [render] returns the cell
     * index to mark, or `null` (or an index outside the collection) to mark none.
     *
     * @throws IllegalArgumentException if [name] is not a collection with a selected sprite.
     */
    public fun collectionSelection(
        name: String,
        render: () -> Int?,
    )

    /**
     * Binds a switch to a [render] lambda returning the value of the case to draw. Only the active
     * case's art, text, sprite slots, and nested switches are drawn, and only its regions are
     * claimed; the lambda is re-invoked whenever a reactive state it reads changes.
     *
     * @throws IllegalArgumentException if [name] is not a switch of the window, or when rendering
     *   returns a value that is not one of its cases.
     */
    public fun switch(
        name: String,
        render: () -> String,
    )

    /**
     * Binds a tint to a [render] lambda returning the name of the palette entry whose color its art and
     * text take; the lambda is re-invoked whenever a reactive state it reads changes.
     *
     * @throws IllegalArgumentException if [name] is not a tint of the window, or when rendering returns a
     *   name that is not one of its palette entries.
     */
    public fun tint(
        name: String,
        render: () -> String,
    )

    /**
     * Binds a bar to a [render] lambda returning how much of its fill to draw, from 0 to 1; the lambda is
     * re-invoked whenever a reactive state it reads changes. The fraction is clamped to that range and
     * rounded to whole pixel columns of the bar's width.
     *
     * @throws IllegalArgumentException if [name] is not a bar of the window.
     */
    public fun bar(
        name: String,
        render: () -> Float,
    )

    /**
     * Binds a live tooltip to a [render] lambda returning it, or `null` for none; the lambda is re-invoked whenever a
     * reactive state it reads changes. Text without a color is drawn like that of fixed tooltips. In a dialog, items
     * on the tooltip's region show it instead of their own.
     *
     * @throws IllegalArgumentException if [name] is not a live tooltip of the window.
     */
    public fun tooltip(
        name: String,
        render: () -> Tooltip?,
    )

    /**
     * Binds the web page that a click on a region of a dialog opens to a [render] lambda returning its http or https
     * URL, or `null` for none, when there is nothing to click. The lambda is re-invoked whenever a reactive state it
     * reads changes. The client asks the player before it opens the page, and the server is not told of the click.
     * Another value counts as `null` and is logged.
     *
     * @throws IllegalArgumentException if [name] is not a link of the window.
     */
    public fun link(
        name: String,
        render: () -> String?,
    )

    /**
     * Binds a native anvil rename field. The handler receives each value the player types. With
     * experimental anvil updates, the text the client sends back after a reopen is not passed on.
     */
    public fun anvilInput(
        name: String,
        handler: (String) -> Unit,
    )

    /** Places a fixed inventory [item] on a dynamic item region. */
    public fun item(
        name: String,
        item: I?,
    ) {
        item(name) { item }
    }

    /** Places a fixed sprite id in a runtime sprite slot. */
    public fun sprite(
        name: String,
        sprite: String?,
    ) {
        sprite(name) { sprite }
    }
}
