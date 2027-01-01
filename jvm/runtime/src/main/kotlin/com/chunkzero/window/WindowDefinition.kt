package com.chunkzero.window

import com.chunkzero.window.host.ContainerKind
import com.chunkzero.window.host.DialogLayout
import com.chunkzero.window.internal.Containers
import com.chunkzero.window.internal.HoverRenderer
import com.chunkzero.window.internal.TitleComposer
import com.chunkzero.window.internal.footerLayers
import com.chunkzero.window.internal.headerLayers
import com.chunkzero.window.internal.requireLayers
import com.chunkzero.window.manifest.LayerEntry
import com.chunkzero.window.manifest.SurfaceEntry
import com.chunkzero.window.manifest.WindowEntry
import com.chunkzero.window.manifest.WindowManifest
import net.kyori.adventure.key.Key
import net.kyori.adventure.text.Component

/**
 * The window [name] of [manifest], combined with the manifest-level spacer and advance tables.
 *
 * Exposes the window [name], its [surface] metadata, and the precomputed [staticTitle] component
 * (the baked chrome with the main font applied, before any dynamic slot segments).
 *
 * @throws IllegalArgumentException if [manifest] has no window [name] (listing the known names), or
 *   its container kind is not supported, or its layers do not list each slot, sprite slot, switch, and
 *   selectable collection exactly once.
 */
public class WindowDefinition(
    internal val manifest: WindowManifest,
    /** The window name. */
    public val name: String,
) {
    internal val entry: WindowEntry =
        manifest.windows[name]
            ?: throw IllegalArgumentException(
                "Unknown window '$name'; known windows: ${manifest.windows.keys.sorted()}",
            )

    init {
        entry.requireLayers(name)
    }

    internal val composer: TitleComposer = TitleComposer(manifest, entry)

    /** The screen of a dialog; `null` for a container. */
    internal val dialog: DialogLayout? = entry.surface.dialog?.let { DialogLayout(name, it, composer) }

    /** The kind of container to open; `null` for a dialog. */
    internal val kind: ContainerKind? = if (dialog == null) Containers.kind(entry.surface.container) else null

    /** Composes the header of a dialog; `null` for a container. */
    internal val headerComposer: TitleComposer? =
        entry.surface.dialog
            ?.header
            ?.let { TitleComposer(manifest, entry, it.static, it.origin[0]) }

    /** Composes the footer of a dialog; `null` without one. */
    internal val footerComposer: TitleComposer? =
        entry.surface.dialog
            ?.footer
            ?.let { TitleComposer(manifest, entry, it.static, it.origin[0]) }

    private val headerLayers = entry.headerLayers.toSet()
    private val footerLayers = entry.footerLayers.toSet()

    /** What renders [layer], which is in the header, the footer, or the title. */
    internal fun composer(layer: LayerEntry): TitleComposer =
        when (layer) {
            in headerLayers -> headerComposer
            in footerLayers -> footerComposer
            else -> null
        } ?: composer

    internal val hovers: HoverRenderer by lazy { HoverRenderer(this) }

    /** The item model of this window's invisible hitbox items. */
    internal val hitboxModel: Key = Key.key("${manifest.namespace}:gui/hitbox")

    /** Surface (container) metadata for this window. */
    public val surface: SurfaceEntry
        get() = entry.surface

    /** The static-chrome title component, with the main font applied and no slot segments. */
    public val staticTitle: Component
        get() = composer.staticComponent
}
