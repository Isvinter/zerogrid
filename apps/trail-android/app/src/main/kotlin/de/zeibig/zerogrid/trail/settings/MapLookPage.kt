package de.zeibig.zerogrid.trail.settings

import androidx.compose.runtime.Composable
import de.zeibig.zerogrid.trail.map.MapController
import de.zeibig.zerogrid.trail.map.MapLookControls

/** "Darstellung": the same controls as the half step of the sheet. */
@Composable
fun MapLookPage(map: MapController) {
    MapLookControls(map)
}
