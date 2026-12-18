package de.zeibig.zerogrid.trail

import android.Manifest
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.annotation.VisibleForTesting
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.viewModelScope
import de.zeibig.zerogrid.trail.regions.DownloadService
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import de.zeibig.zerogrid.trail.design.LocalZG
import de.zeibig.zerogrid.trail.design.ZGTheme
import de.zeibig.zerogrid.trail.location.DeclinationCache
import de.zeibig.zerogrid.trail.location.PositionController
import de.zeibig.zerogrid.trail.location.SystemHeading
import de.zeibig.zerogrid.trail.map.MapController
import de.zeibig.zerogrid.trail.map.MapScreen
import de.zeibig.zerogrid.trail.map.MapStyle
import de.zeibig.zerogrid.trail.search.SearchBackend
import de.zeibig.zerogrid.trail.search.SearchController
import de.zeibig.zerogrid.trail.search.keepSheetClear
import de.zeibig.zerogrid.trail.sheet.SheetModel
import org.maplibre.android.maps.MapLibreMap
import org.maplibre.android.maps.MapView

/** What a screen keeps through its own recreation: the sheet and the map's controller. */
class ScreenModel(app: TrailApp, ready: StartState.Ready) : ViewModel() {
    val sheet = SheetModel()
    val map = MapController(
        styles = { base, dark -> MapStyle(app.assets, ready.host.core).json(base, dark) },
        look = app.look,
        bounds = ready.regions.bounds.value,
        scope = viewModelScope,
        density = app.resources.displayMetrics.density,
        logCamera = app.applicationInfo.flags and android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE != 0,
    )
    private val declination = DeclinationCache()
    val position = PositionController(
        service = ready.location,
        map = map,
        // The fix tells where north lies for the compass.
        compass = SystemHeading(app) { declination.at(ready.location.last.value) },
        scope = viewModelScope,
    )

    /** The search with its own thread for the core; its dots and camera moves go through the map's overlay. */
    val search = SearchController(SearchBackend.of(ready.host.core), map.search, viewModelScope)

    init {
        // A move of the map that is not the search's own ends the area searched; a dot is a hit.
        map.search.onOtherMove = { search.mapMoved() }
        map.onDotTap = search::tappedDot
        keepSheetClear(search, sheet, viewModelScope)
        // The back gesture asks the search first, then the sheet.
        sheet.beforeBack = search::backGesture
        // What the regions screen installs, deletes or hides reaches the map here.
        viewModelScope.launch { ready.regions.reloads.collect { map.reloadRegions(it) } }
    }

    override fun onCleared() {
        // The screen is gone for good: no demand and no compass stay behind.
        position.setMapVisible(false)
        search.release()
    }
}

class MainActivity : ComponentActivity() {
    private val app get() = application as TrailApp

    private val model by viewModels<ScreenModel> {
        object : ViewModelProvider.Factory {
            @Suppress("UNCHECKED_CAST")
            override fun <T : ViewModel> create(modelClass: Class<T>): T =
                ScreenModel(app, app.state.value as StartState.Ready) as T
        }
    }

    /** For the device tests: the map of this screen, once it is there. */
    @VisibleForTesting var map: MapLibreMap? = null
        private set
    @VisibleForTesting var mapView: MapView? = null
        private set

    /** Android's dialog for the location permission; its answer is read from the system, not from the result. */
    private val locationPermission = registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        (app.state.value as? StartState.Ready)?.let { model.position.permissionAnswered() }
    }

    /** For the device tests; only when the start is done. */
    @VisibleForTesting val sheet get() = model.sheet
    @VisibleForTesting val controller get() = model.map
    @VisibleForTesting val position get() = model.position
    @VisibleForTesting val search get() = model.search

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        // The bar at the bottom is no darker than the map; the buttons of the 3-button bar stay readable.
        window.isNavigationBarContrastEnforced = false
        // A task restored after the process died brings its first intent back; its start options
        // (reset, import) must not run again over the data of the meantime.
        app.start(if (savedInstanceState == null) AppStart.options(this, intent) else AppStart.Options())
        // The checks that kill the process mid-download start the download like a tap on "Laden".
        if (savedInstanceState == null) AppStart.loadRegion(this, intent)?.let { id ->
            lifecycleScope.launch {
                val ready = app.state.first { it is StartState.Ready } as StartState.Ready
                ready.regions.install(id)
                DownloadService.start(this@MainActivity)
            }
        }
        // Trial page: remove after the trial on the S23
        if (savedInstanceState == null && AppStart.opensTrial(intent)) TrialHook.open.value = true
        val camera = AppStart.camera(this, intent)
        val saved = savedInstanceState?.getBundle(MAP_STATE)
        setContent {
            val dark by app.look.dark.collectAsState()
            ZGTheme(dark) {
                SystemBars(dark)
                val start by app.state.collectAsState()
                when (val state = start) {
                    is StartState.Ready -> MapScreen(
                        sheet = model.sheet,
                        map = model.map,
                        position = model.position,
                        search = model.search,
                        canAskAgain = { shouldShowRequestPermissionRationale(Manifest.permission.ACCESS_FINE_LOCATION) },
                        askPermission = {
                            locationPermission.launch(arrayOf(Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION))
                        },
                        attribution = state.regions.attribution.collectAsState().value,
                        regions = state.regions,
                        savedState = saved,
                        startCamera = { it.startCamera(camera.centre, camera.zoom) },
                        onMapView = { map, view -> this.map = map; mapView = view },
                        onTrial = { TrialHook.open.value = true },
                    )
                    is StartState.Failed -> StartFailed(state.message)
                    StartState.Starting -> Box(Modifier.fillMaxSize().background(LocalZG.current.ground))
                }
                // Trial page: remove after the trial on the S23
                val ready = start is StartState.Ready
                TrialOverlay(start, if (ready) model.map.firstRenderedAfter else null) { bounds ->
                    if (ready) model.map.reloadRegions(bounds)
                }
            }
        }
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        mapView?.let { view -> outState.putBundle(MAP_STATE, Bundle().also(view::onSaveInstanceState)) }
    }

    override fun onLowMemory() {
        super.onLowMemory()
        mapView?.onLowMemory()
    }

    companion object {
        private const val MAP_STATE = "map"
    }
}

/** The system bars' icons follow the theme: dark icons on the light map, light ones on the dark. */
@Composable
private fun SystemBars(dark: Boolean) {
    val view = LocalView.current
    SideEffect {
        val window = (view.context as android.app.Activity).window
        WindowCompat.getInsetsController(window, view).apply {
            isAppearanceLightStatusBars = !dark
            isAppearanceLightNavigationBars = !dark
        }
    }
}

/** The start failed: the reason, in German, instead of a crash. */
@Composable
private fun StartFailed(message: String) {
    Box(Modifier.fillMaxSize().background(LocalZG.current.ground).statusBarsPadding(), contentAlignment = Alignment.Center) {
        Text(message, fontSize = 16.sp, modifier = Modifier.padding(24.dp).testTag("start-failed"))
    }
}
