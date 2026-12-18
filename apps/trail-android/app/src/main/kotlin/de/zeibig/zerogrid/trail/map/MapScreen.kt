package de.zeibig.zerogrid.trail.map

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.provider.Settings
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.activity.compose.BackHandler
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import de.zeibig.zerogrid.trail.design.ZGButton
import de.zeibig.zerogrid.trail.location.LocationButton
import de.zeibig.zerogrid.trail.location.PositionController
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
import de.zeibig.zerogrid.trail.regions.RegionsController
import de.zeibig.zerogrid.trail.search.SearchBar
import de.zeibig.zerogrid.trail.search.SearchController
import de.zeibig.zerogrid.trail.sheet.SheetLayout
import de.zeibig.zerogrid.trail.sheet.SheetModel
import de.zeibig.zerogrid.trail.sheet.SheetStep
import de.zeibig.zerogrid.trail.sheet.SheetTab
import de.zeibig.zerogrid.trail.sheet.TrailSheet
import androidx.compose.foundation.shape.RoundedCornerShape
import org.maplibre.android.maps.MapLibreMap
import org.maplibre.android.maps.MapView

/** The height of the closed search panel in dp: the field and the panel's padding. */
private const val SEARCH_FIELD_HEIGHT = 64

/**
 * The main screen: the map under the system bars, the sheet over its lower part. [savedState]
 * is the camera of a screen that was destroyed; without it the camera starts by [startCamera].
 */
@Composable
fun MapScreen(
    sheet: SheetModel,
    map: MapController,
    position: PositionController,
    search: SearchController,
    askPermission: () -> Unit,
    canAskAgain: () -> Boolean,
    attribution: List<String>,
    regions: RegionsController,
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
    val step by sheet.step.collectAsState()
    val installed by regions.installed.collectAsState()
    val locating by position.locating.collectAsState()
    val accuracy by position.accuracy.collectAsState()
    val hint by position.hint.collectAsState()
    val context = LocalContext.current
    val searchOpen by search.open.collectAsState()
    val searchResults by search.results.collectAsState()
    val searchSelected by search.selected.collectAsState()
    val focus = LocalFocusManager.current
    val keyboard = LocalSoftwareKeyboardController.current
    // The back gesture of the search and the sheet is one: SheetModel.back asks the search first.
    BackHandler(enabled = searchOpen || searchResults != null || searchSelected != null || step != SheetStep.COLLAPSED) { sheet.back() }
    // A tap on the map puts the keyboard away.
    DisposableEffect(map, focus, keyboard) {
        map.onMapTap = {
            focus.clearFocus()
            keyboard?.hide()
        }
        onDispose { map.onMapTap = null }
    }
    // The dot, the compass and the GPS of the map belong to the time the screen is on.
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    DisposableEffect(lifecycle, position) {
        position.askPermission = askPermission
        position.canAskAgain = canAskAgain
        val observer = LifecycleEventObserver { _, event ->
            when (event) {
                Lifecycle.Event.ON_START -> position.setMapVisible(true)
                // A recreation (rotation of the system's look, language) stops the activity too; the GPS and the dot go on through it.
                Lifecycle.Event.ON_STOP -> if ((context as? android.app.Activity)?.isChangingConfigurations != true) position.setMapVisible(false)
                else -> {}
            }
        }
        lifecycle.addObserver(observer)
        onDispose {
            lifecycle.removeObserver(observer)
            position.askPermission = null
            position.canAskAgain = { false }
            // No release here: the ViewModel's end does it, so that a recreation keeps the GPS.
        }
    }
    // The logo and the attribution button stay above the collapsed sheet, as the licence asks.
    LaunchedEffect(statusBar, navigationBar, density) {
        with(density) {
            map.setOrnamentInsets(
                // The compass stands below the search field, which fills the top.
                top = statusBar + 12.dp.roundToPx() + SEARCH_FIELD_HEIGHT.dp.roundToPx() + 8.dp.roundToPx(),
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
        Column(
            // The keyboard does not cover the list and the card; the sheet below stays where it is.
            Modifier.align(Alignment.TopCenter).statusBarsPadding().imePadding().padding(12.dp).widthIn(max = 480.dp).fillMaxWidth(),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            SearchBar(search)
            message?.let { text ->
                Text(
                    text,
                    color = LocalZG.current.danger,
                    fontSize = 14.sp,
                    modifier = Modifier
                        .panelBackground(RoundedCornerShape(ZG.Radius.tile))
                        .clickable { map.message.value = null }
                        .padding(12.dp)
                        .testTag("map-message"),
                )
            }
            hint?.let { shown ->
                Column(
                    Modifier
                        .panelBackground(RoundedCornerShape(ZG.Radius.tile))
                        .clickable { position.dismissHint() }
                        .padding(12.dp)
                        .testTag("location-hint"),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(shown.text, fontSize = 14.sp)
                    if (shown.canOpenSettings) {
                        ZGButton(
                            onClick = {
                                context.startActivity(
                                    Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null))
                                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                                )
                            },
                            compact = true,
                            modifier = Modifier.testTag("location-settings"),
                        ) { Text("Einstellungen öffnen") }
                    }
                }
            }
        }
        // Without a region the map is empty; this leads to where one is loaded. The sheet covers it when drawn up.
        if (installed.isEmpty() && step == SheetStep.COLLAPSED) {
            ZGButton(
                onClick = { sheet.open(SheetTab.MAPS) },
                kind = de.zeibig.zerogrid.trail.design.ZGButtonKind.PRIMARY,
                modifier = Modifier.align(Alignment.Center).testTag("map-load-maps"),
            ) { Text("Karten laden") }
        }
        // Rises with the sheet up to the half step. Drawn under the sheet: at the full step the sheet covers it.
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val navigationBarDp = with(density) { navigationBar.toDp() }
            val inset by animateDpAsState(
                SheetLayout.bottomInset(step, maxHeight.value.toInt(), 0).dp + navigationBarDp,
                tween(200, easing = FastOutSlowInEasing),
                label = "location button",
            )
            LocationButton(
                accuracy = accuracy,
                on = locating,
                onClick = position::toggle,
                modifier = Modifier.align(Alignment.BottomEnd).padding(end = 12.dp, bottom = inset),
            )
        }
        TrailSheet(sheet, map, attribution, regions, onTrial)
    }
}
