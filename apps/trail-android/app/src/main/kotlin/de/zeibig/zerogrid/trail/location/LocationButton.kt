package de.zeibig.zerogrid.trail.location

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.zeibig.zerogrid.trail.Format
import de.zeibig.zerogrid.trail.design.LocalZG
import de.zeibig.zerogrid.trail.design.panelBackground

/** "± 12 m", from a kilometre on "± 1,2 km". */
fun accuracyText(accuracy: Double): String =
    if (accuracy < 1000) "± ${Math.round(maxOf(accuracy, 1.0))} m" else "± ${Format.number(accuracy / 1000, 1)} km"

/**
 * Switches the own position on and centres the map on it, or switches it off. [accuracy], in
 * metres, stands beside the button; [on] means the position is shown and the GPS runs.
 */
@Composable
fun LocationButton(accuracy: Double?, on: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val zg = LocalZG.current
    Row(modifier, horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        if (accuracy != null) {
            val text = accuracyText(accuracy)
            Text(
                text,
                fontSize = 13.sp,
                // Figures of equal width, so the label does not jump while the accuracy changes.
                style = TextStyle(fontFeatureSettings = "tnum"),
                color = zg.text,
                modifier = Modifier
                    .panelBackground(RoundedCornerShape(50))
                    .padding(horizontal = 10.dp, vertical = 6.dp)
                    .semantics { contentDescription = "Genauigkeit der Position: $text" }
                    .testTag("location-accuracy"),
            )
        }
        val colour = if (on) zg.accent else zg.text
        Canvas(
            Modifier
                .size(48.dp)
                .panelBackground(CircleShape)
                .clickable(role = Role.Button, onClick = onClick)
                .semantics {
                    contentDescription = if (on) "Position ausschalten" else "Position zeigen"
                    stateDescription = if (on) "an" else "aus"
                }
                .testTag("center-location"),
        ) {
            // The arrow of the location symbol, drawn on a 24-unit grid in the middle of the button.
            val unit = 22.dp.toPx() / 24f
            val origin = Offset((size.width - 24 * unit) / 2, (size.height - 24 * unit) / 2)
            fun at(x: Float, y: Float) = Offset(origin.x + x * unit, origin.y + y * unit)
            val arrow = Path().apply {
                val tip = at(21f, 3f)
                moveTo(tip.x, tip.y)
                lineTo(at(3.5f, 10.5f).x, at(3.5f, 10.5f).y)
                lineTo(at(11f, 13f).x, at(11f, 13f).y)
                lineTo(at(13.5f, 20.5f).x, at(13.5f, 20.5f).y)
                close()
            }
            if (on) {
                drawPath(arrow, colour, style = Fill)
            }
            drawPath(arrow, colour, style = Stroke(width = 2.dp.toPx(), join = androidx.compose.ui.graphics.StrokeJoin.Round))
        }
    }
}
