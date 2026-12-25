package com.chunkzero.window

import com.chunkzero.window.host.FullscreenHost
import com.chunkzero.window.host.FullscreenListener
import com.chunkzero.window.host.OpenFullscreen
import com.chunkzero.window.internal.CanvasPoint
import com.chunkzero.window.internal.FullscreenMapping
import com.chunkzero.window.internal.HudLayers
import com.chunkzero.window.internal.Reactivity
import com.chunkzero.window.internal.RenderKey
import com.chunkzero.window.internal.RenderScheduler
import com.chunkzero.window.internal.RuntimeAction
import com.chunkzero.window.manifest.ControlEntry
import net.kyori.adventure.text.Component

/** A live full-screen window opened by [FullscreenView.open]. */
@ExperimentalFullscreenApi
public sealed class FullscreenSession {
    /** The view driving this session. */
    public abstract val view: FullscreenView

    /** Closes this window: invokes [FullscreenView.onClose] and restores the player. */
    public abstract fun close()
}

/**
 * A full-screen window shown through [host]: maps the player's rotation to the canvas cursor, hit-tests clicks, draws
 * the hovered control's outline and tooltip, and re-sends the runs when reactive state or the hovered control changes.
 * While a text prompt is open, canvas input is ignored and the tooltip is left out.
 *
 * A player turned more than a degree past a canvas edge is turned back to it, at most once per round trip: rotations
 * the client sent before applying a correction still carry the overshoot.
 */
@OptIn(ExperimentalFullscreenApi::class)
internal class FullscreenWindowSession(
    private val definition: FullscreenDefinition,
    override val view: FullscreenView,
    private val host: FullscreenHost,
    private val nanoTime: () -> Long = System::nanoTime,
) : FullscreenSession() {
    private val entry = definition.entry
    private val mapping = FullscreenMapping(definition.canvas)
    private val reactivity = Reactivity(RenderScheduler(host::scheduleNextTick)) { dirty -> flush(dirty) }
    private val layers = HudLayers("fullscreen", definition.name, definition.layers, definition.composer, reactivity)
    private val bindings = Bindings()

    private lateinit var screen: OpenFullscreen
    private lateinit var layout: Component
    private var sent: Component? = null
    private var hovered: String? = null
    private var yaw = 0f
    private var pitch = 0f
    private var pullBackAfter = Long.MIN_VALUE
    private var closed = false
    private var refusing = false

    private val listener =
        object : FullscreenListener {
            override fun onLook(
                yaw: Float,
                pitch: Float,
            ) = look(yaw, pitch)

            override fun onClick() = click()

            override fun onRightClick() {
                if (!listening) return
                val point = cursor()
                bindings.rightClick?.invoke(FullscreenClick(point.x, point.y))
            }

            override fun onScroll(steps: Int) {
                if (listening) bindings.scroll?.invoke(steps)
            }

            override fun onClose() {
                if (closed) return
                closed = true
                view.invokeOnClose()
            }
        }

    /** Whether canvas input counts: the window is open and no prompt covers it. */
    private val listening get() = !closed && !screen.promptOpen

    private val prompting get() = ::screen.isInitialized && screen.promptOpen

    /** Whether the window is showing; false as soon as the host has ended it, before [FullscreenListener.onClose]. */
    val isOpen get() = !closed && ::screen.isInitialized && screen.isOpen

    fun open() {
        try {
            view.attach(this, reactivity)
            view.invokeBind(bindings)
            bindings.sealed = true
            bindings.validate()
            layout = layers.seed().component
            val content = content()
            screen = host.open(definition, content, listener)
            sent = content
        } catch (failure: Throwable) {
            closed = true
            throw failure
        }
        view.invokeOnOpen()
    }

    override fun close() {
        if (closed) return
        closed = true
        try {
            screen.close()
        } finally {
            view.invokeOnClose()
        }
    }

    fun promptText(
        initial: String,
        onEdit: (String) -> Unit,
        onDone: (String?) -> Unit,
    ) {
        if (closed || !screen.isOpen) return refuse(onDone)
        val edit = { text: String ->
            onEdit(text)
            if (!closed) reactivity.flushNow()
        }
        screen.promptText(initial, edit, ended(onDone))
        show()
    }

    fun promptTextDialog(
        title: Component,
        initial: String,
        onDone: (String?) -> Unit,
    ) {
        if (closed || !screen.isOpen) return refuse(onDone)
        screen.promptTextDialog(title, initial, ended(onDone))
        show()
    }

    /**
     * Reports `null` to a prompt the closed window cannot show, and drops one requested from that callback, so a view
     * that asks again on `null` does not recurse forever.
     */
    private fun refuse(onDone: (String?) -> Unit) {
        if (refusing) return
        refusing = true
        try {
            onDone(null)
        } finally {
            refusing = false
        }
    }

    /**
     * [onDone], then what it changed, the hovered control, and the tooltip the prompt hid, at once rather than on the
     * next tick.
     */
    private fun ended(onDone: (String?) -> Unit): (String?) -> Unit =
        { text ->
            try {
                onDone(text)
            } finally {
                if (!closed) {
                    reactivity.flushNow()
                    hovered = hover(cursor())
                    show()
                }
            }
        }

    fun refreshAll() {
        reactivity.markAllDirty(layers.renderKeys())
    }

    private fun flush(dirty: Set<RenderKey>) {
        if (closed) return
        if (layers.update(dirty)) layout = layers.compose().component
        hovered = hover(cursor())
        show()
    }

    private fun look(
        yaw: Float,
        pitch: Float,
    ) {
        if (closed) return
        this.yaw = yaw
        this.pitch = pitch
        if (prompting) return
        mapping.pullBack(yaw, pitch)?.let { turn ->
            val now = nanoTime()
            if (now < pullBackAfter) return@let
            screen.turn(turn.yaw, turn.pitch)
            this.yaw += turn.yaw
            this.pitch += turn.pitch
            pullBackAfter = now + (screen.latencyMillis + PULL_BACK_COOLDOWN_MILLIS) * 1_000_000L
        }
        val next = hover(cursor())
        if (next == hovered) return
        hovered = next
        show()
    }

    private fun click() {
        if (!listening) return
        val point = cursor()
        val current = layers.switches.current()
        val control =
            hit(point) { key, control -> control.action != null && layers.switches.regionActive(key, current) }
                ?.value
                ?: return
        val handler = bindings.buttons[control.action]
        if (handler != null) {
            handler(FullscreenClick(point.x, point.y))
        } else {
            when (control.defaultAction?.let(RuntimeAction::of)) {
                RuntimeAction.CLOSE -> close()
                null -> Unit
            }
        }
    }

    private fun cursor(): CanvasPoint = mapping.cursor(yaw, pitch)

    /** The key of the control hovered at [point], among those drawn. */
    private fun hover(point: CanvasPoint): String? = hit(point) { key, _ -> layers.switches.regionActive(key) }?.key

    /**
     * The smallest [active] control under [point], or within the hit margin of it when none is under it. The smallest
     * wins because a control drawn over another, such as a button in a repeater cell, is the smaller of the two.
     */
    private inline fun hit(
        point: CanvasPoint,
        active: (String, ControlEntry) -> Boolean,
    ): Map.Entry<String, ControlEntry>? {
        val near =
            entry.controls.entries.filter { (key, control) ->
                mapping.hits(control, point, definition.canvas.hitMargin) && active(key, control)
            }
        return near
            .filter { mapping.hits(it.value, point) }
            .ifEmpty { near }
            .minByOrNull { it.value.width * it.value.height }
    }

    /** The backdrop, the window's layers, the hovered control's tooltip unless prompting, its outline, and the cursor. */
    private fun content(): Component =
        Component
            .text()
            .append(
                listOfNotNull(
                    definition.backdrop,
                    layout,
                    hovered?.takeUnless { prompting }?.let(definition.tooltips::get),
                    hovered?.let(definition.outlines::get),
                    definition.cursor,
                ),
            ).build()

    private fun show() {
        val content = content()
        if (content == sent) return
        screen.show(content)
        sent = content
    }

    /** The [FullscreenScope] passed to `bind`, and the check that every control requiring a binding received one. */
    private inner class Bindings : FullscreenScope {
        var sealed = false
        val buttons = HashMap<String, (FullscreenClick) -> Unit>()
        var rightClick: ((FullscreenClick) -> Unit)? = null
        var scroll: ((Int) -> Unit)? = null

        /** The action ids controls name that a handler can bind; runtime actions are run by the runtime. */
        private val actions: Set<String> =
            entry.controls.values
                .mapNotNull { it.action }
                .filterTo(HashSet()) { RuntimeAction.of(it) == null }

        override fun slot(
            name: String,
            render: () -> Component,
        ) {
            requireBindable(name)
            layers.slots.bind(name) { render().replaceText { config -> config.matchLiteral("\n").replacement(" ") } }
        }

        override fun switch(
            name: String,
            render: () -> String,
        ) {
            requireBindable(name)
            layers.switches.bind(name, render)
        }

        override fun tint(
            name: String,
            render: () -> String,
        ) {
            requireBindable(name)
            layers.tints.bind(name, render)
        }

        override fun bar(
            name: String,
            render: () -> Float,
        ) {
            requireBindable(name)
            layers.bars.bind(name, render)
        }

        override fun button(
            name: String,
            handler: (FullscreenClick) -> Unit,
        ) {
            requireBindable(name)
            require(name in actions) {
                "Unknown button '$name' in fullscreen '${definition.name}'; known buttons: ${actions.sorted()}"
            }
            require(buttons.put(name, handler) == null) { "Button '$name' bound more than once" }
        }

        override fun rightClick(handler: (FullscreenClick) -> Unit) {
            requireBindable("rightClick")
            require(rightClick == null) { "rightClick bound more than once" }
            rightClick = handler
        }

        override fun scroll(handler: (steps: Int) -> Unit) {
            requireBindable("scroll")
            require(scroll == null) { "scroll bound more than once" }
            scroll = handler
        }

        fun validate() {
            layers.validate()
            val controls = entry.controls.values
            val unknown = controls.mapNotNull { it.defaultAction }.filterTo(HashSet()) { RuntimeAction.of(it) == null }
            check(
                unknown.isEmpty(),
            ) { "Unknown runtime actions in fullscreen '${definition.name}': ${unknown.sorted()}" }
            val unbound =
                controls.filter { it.defaultAction == null }.mapNotNullTo(HashSet()) { it.action } - buttons.keys
            check(unbound.isEmpty()) {
                "Buttons in fullscreen '${definition.name}' have neither a handler nor a default: ${unbound.sorted()}"
            }
        }

        private fun requireBindable(name: String) {
            check(!sealed) { "Bindings are fixed once bind() returns; declare '$name' in bind()" }
        }
    }

    private companion object {
        /** Added to the player's latency to space edge pull-backs one round trip apart. */
        const val PULL_BACK_COOLDOWN_MILLIS = 100
    }
}
