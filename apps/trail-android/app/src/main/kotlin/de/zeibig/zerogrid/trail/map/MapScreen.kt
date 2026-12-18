package de.zeibig.zerogrid.trail.map

import android.os.Bundle
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.zeibig.zerogrid.trail.design.LocalZG
import de.zeibig.zerogrid.trail.design.ZG
import de.zeibig.zerogrid.trail.design.panelBackground
import de.zeibig.zerogrid.trail.sheet.SheetLayout
import de.zeibig.zerogrid.trail.sheet.SheetModel
import de.zeibig.zerogrid.trail.sheet.TrailSheet
import androidx.compose.foundation.shape.RoundedCornerShape
import org.maplibre.android.maps.MapLibreMap
import org.maplibre.android.maps.MapView

/**
 * The main screen: the map under the system bars, the sheet over its lower part. [savedState]
 * is the camera of a screen that was destroyed; without it the camera starts by [startCamera].
 */
@Composable
fun MapScreen(
    sheet: SheetModel,
    map: MapController,
    attribution: List<String>,
    savedState: Bundle?,
    startCamera: (MapController) -> Unit,
    onMapView: (MapLibreMap?, MapView?) -> Unit,
    onTrial: () -> Unit,
) {
    val density = LocalDensity.current
    val statusBar = WindowInsets.statusBars.getTop(density)
    val navigationBar = WindowInsets.navigationBars.getBottom(density)
    val dark by map.dark.collectAsState()
    val message by map.message.collectAsState()
    // The logo and the attribution button stay above the collapsed sheet, as the licence asks.
    LaunchedEffect(statusBar, navigationBar, density) {
        with(density) {
            map.setOrnamentInsets(
                top = statusBar + 8.dp.roundToPx(),
                bottom = navigationBar + SheetLayout.COLLAPSED_HEIGHT.dp.roundToPx() + 8.dp.roundToPx(),
                side = 8.dp.roundToPx(),
            )
        }
    }
    Box(Modifier.fillMaxSize()) {
        TrailMapView(
            Modifier.fillMaxSize(),
            savedState,
            onGone = {
                map.detach()
                onMapView(null, null)
            },
        ) { mapLibre, view ->
            map.attach(mapLibre, view)
            if (savedState == null) startCamera(map)
            onMapView(mapLibre, view)
        }
        // Keeps the status bar icons readable over a light and a dark map.
        val scrim = if (dark) Color.Black else Color.White
        Box(
            Modifier
                .align(Alignment.TopCenter)
                .fillMaxWidth()
                .height(with(density) { statusBar.toDp() } + 12.dp)
                .background(Brush.verticalGradient(listOf(scrim.copy(alpha = 0.6f), scrim.copy(alpha = 0f)))),
        )
        message?.let { text ->
            Text(
                text,
                color = LocalZG.current.danger,
                fontSize = 14.sp,
                modifier = Modifier
                    .align(Alignment.TopCenter)
                    .statusBarsPadding()
                    .padding(12.dp)
                    .panelBackground(RoundedCornerShape(ZG.Radius.tile))
                    .clickable { map.message.value = null }
                    .padding(12.dp)
                    .testTag("map-message"),
            )
        }
        TrailSheet(sheet, map, attribution, onTrial)
    }
}
