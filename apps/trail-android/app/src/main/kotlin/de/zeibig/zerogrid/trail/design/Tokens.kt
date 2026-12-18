// generated from design/tokens.json by scripts/make-tokens.py – do not edit

package de.zeibig.zerogrid.trail.design

import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** The colours of one theme. */
@Immutable
class ZGColors(
    val ground: Color,
    val surface: Color,
    val tile: Color,
    val tileBorder: Color,
    val text: Color,
    val muted: Color,
    val line: Color,
    val accent: Color,
    val onAccent: Color,
    val selected: Color,
    val danger: Color,
)

/** The design tokens of ZeroGrid. Dark is the OLED theme: black surfaces. */
object ZG {
    val light = ZGColors(
        ground = Color(0xFFE3E8E4),
        surface = Color(0xFFFFFFFF),
        tile = Color(0xFFDDE4DF),
        tileBorder = Color(0xFF94A299),
        text = Color(0xFF1C2420),
        muted = Color(0xFF4F5B54),
        line = Color(0xFF94A299),
        accent = Color(0xFF1C7049),
        onAccent = Color(0xFFFFFFFF),
        selected = Color(0xFFDFF1E8),
        danger = Color(0xFFB3261E),
    )

    val dark = ZGColors(
        ground = Color(0xFF000000),
        surface = Color(0xFF000000),
        tile = Color(0xFF000000),
        tileBorder = Color(0xFF2C3A38),
        text = Color(0xFFFFFFFF),
        muted = Color(0xFFC8C8C8),
        line = Color(0xFF3A3A3A),
        accent = Color(0xFF7FD1A6),
        onAccent = Color(0xFF0B1113),
        selected = Color(0xFF0F2A22),
        danger = Color(0xFFFF7A70),
    )

    object Radius {
        val tile = 12.dp
        val group = 14.dp
        val sheet = 20.dp
    }

    object Space {
        val s1 = 4.dp
        val s2 = 8.dp
        val s3 = 12.dp
        val s4 = 16.dp
    }

    object FontSize {
        val label = 11.sp
        val body = 14.sp
        val title = 20.sp
    }
}
