package de.zeibig.zerogrid.trail.design

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Shape

/** The colours of the theme in force; read them with `LocalZG.current`. */
val LocalZG = staticCompositionLocalOf { ZG.light }

/**
 * The look of Trail. [dark] is the user's choice in Trail, not the system's, as on the iPhone;
 * the caller decides. Material 3 only gets the same colours, so that its parts fit in.
 */
@Composable
fun ZGTheme(dark: Boolean, content: @Composable () -> Unit) {
    val zg = if (dark) ZG.dark else ZG.light
    val scheme = if (dark) darkColorScheme() else lightColorScheme()
    val material = scheme.copy(
        primary = zg.accent,
        onPrimary = zg.onAccent,
        background = zg.ground,
        onBackground = zg.text,
        surface = zg.surface,
        onSurface = zg.text,
        surfaceVariant = zg.tile,
        onSurfaceVariant = zg.muted,
        secondaryContainer = zg.selected,
        outline = zg.line,
        outlineVariant = zg.line,
        error = zg.danger,
    )
    CompositionLocalProvider(LocalZG provides zg) {
        MaterialTheme(colorScheme = material) {
            // Plain Text takes its colour from here; without it the dark theme would draw black on black.
            CompositionLocalProvider(LocalContentColor provides zg.text, content = content)
        }
    }
}

/**
 * The background of a panel over the map, with a thin edge. Dark is solid black: on OLED black
 * costs no power. Light is the surface, a little see-through (Android has no cheap blur).
 */
@Composable
fun Modifier.panelBackground(shape: Shape): Modifier {
    val zg = LocalZG.current
    val fill = if (zg === ZG.dark) zg.surface else zg.surface.copy(alpha = PANEL_LIGHT_ALPHA)
    return this
        .clip(shape)
        .background(fill, shape)
        .border(THIN, zg.line, shape)
}

private const val PANEL_LIGHT_ALPHA = 0.92f
