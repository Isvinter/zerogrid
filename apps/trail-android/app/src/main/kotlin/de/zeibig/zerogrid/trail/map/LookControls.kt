package de.zeibig.zerogrid.trail.map

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.zeibig.zerogrid.trail.design.LocalZG
import de.zeibig.zerogrid.trail.design.SegmentedBar
import de.zeibig.zerogrid.trail.design.ZG

/**
 * Sommer or Winter, Hell or Dunkel; below, "Hangneigung" with the winter map and "Relief" with
 * the dark one. At the half step of the sheet and on the page "Darstellung", which so show the same.
 */
@Composable
fun MapLookControls(map: MapController, modifier: Modifier = Modifier) {
    val base by map.base.collectAsState()
    val dark by map.dark.collectAsState()
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(ZG.Space.s2)) {
        SegmentedBar(
            listOf(MapBase.SUMMER to "Sommer", MapBase.WINTER to "Winter"),
            selection = base,
            onSelect = { if (it != base) map.show(it) },
            modifier = Modifier.fillMaxWidth(),
        )
        SegmentedBar(
            listOf(false to "Hell", true to "Dunkel"),
            selection = dark,
            onSelect = { map.setDark(it) },
            modifier = Modifier.fillMaxWidth(),
        )
        if (base == MapBase.WINTER) LookSlider("Hangneigung", map.slopeOpacity, "slope-opacity")
        if (dark) LookSlider("Relief", map.reliefStrength, "relief-strength")
    }
}

@Composable
private fun LookSlider(title: String, value: kotlinx.coroutines.flow.MutableStateFlow<Double>, tag: String) {
    val zg = LocalZG.current
    val current by value.collectAsState()
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text(title, fontSize = 15.sp, modifier = Modifier.width(112.dp))
        Slider(
            value = current.toFloat(),
            onValueChange = { value.value = it.toDouble() },
            valueRange = 0f..1f,
            colors = SliderDefaults.colors(
                thumbColor = zg.accent,
                activeTrackColor = zg.accent,
                inactiveTrackColor = zg.line,
            ),
            modifier = Modifier.weight(1f).testTag(tag).semantics { contentDescription = title },
        )
    }
}
