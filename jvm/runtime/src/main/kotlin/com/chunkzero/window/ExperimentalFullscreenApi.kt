package com.chunkzero.window

/**
 * Marks the full-screen window API, which relies on client behaviour Window cannot fully control, such as the vanilla
 * anvil the keyboard text prompt disguises. Its behaviour and signatures may change between releases.
 */
@RequiresOptIn(
    message = "This full-screen window API is experimental and may change between releases.",
    level = RequiresOptIn.Level.WARNING,
)
@Retention(AnnotationRetention.BINARY)
@Target(AnnotationTarget.FUNCTION, AnnotationTarget.CLASS)
public annotation class ExperimentalFullscreenApi
