package de.zeibig.zerogrid.trail

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.annotation.VisibleForTesting
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.lifecycleScope
import de.zeibig.zerogrid.trail.core.CoreHost
import de.zeibig.zerogrid.trail.map.Icons
import de.zeibig.zerogrid.trail.map.MapBase
import de.zeibig.zerogrid.trail.map.MapStyle
import de.zeibig.zerogrid.trail.map.TrailMapView
import de.zeibig.zerogrid.trail.map.installMapNetwork
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.maplibre.android.camera.CameraPosition
import org.maplibre.android.camera.CameraUpdateFactory
import org.maplibre.android.geometry.LatLng
import org.maplibre.android.geometry.LatLngBounds
import org.maplibre.android.maps.MapLibreMap
import org.maplibre.android.maps.MapView
import org.maplibre.android.maps.Style

class MainActivity : ComponentActivity() {
    private var host by mutableStateOf<CoreHost?>(null)
    private var options = AppStart.Options()
    private var bounds: List<Double>? = null

    /** For the device tests: the map, and whether the last frame drew everything. */
    @VisibleForTesting var map: MapLibreMap? = null
        private set
    @VisibleForTesting var mapView: MapView? = null
        private set
    @Volatile @VisibleForTesting var fullyRendered = false
        private set

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        options = AppStart.options(this, intent)
        lifecycleScope.launch {
            // Opening the core and installing a region read and write files.
            val started = withContext(Dispatchers.IO) {
                AppStart.run(applicationContext, options, Dispatchers.Main).also { bounds = it.core.overview().bounds }
            }
            // MapLibre insists on the main thread.
            installMapNetwork(applicationContext, started.core)
            host = started
        }
        setContent {
            val ready = host
            if (ready != null) {
                TrailMapView(Modifier.fillMaxSize()) { map, view -> onMap(ready, map, view) }
            }
        }
    }

    private fun onMap(host: CoreHost, map: MapLibreMap, view: MapView) {
        this.map = map
        mapView = view
        val density = resources.displayMetrics.density
        view.addOnDidFinishRenderingMapListener { fully -> fullyRendered = fully }
        view.addOnStyleImageMissingListener { name ->
            Icons.bitmap(name, density)?.let { map.style?.addImage(name, it) }
        }
        lifecycleScope.launch {
            val style = withContext(Dispatchers.IO) { MapStyle(assets, host.core).json(MapBase.SUMMER, dark = false) }
            map.setStyle(Style.Builder().fromJson(style))
            start(map)
        }
    }

    /** The camera at the start: as asked for by the test, else over the installed regions. */
    private fun start(map: MapLibreMap) {
        val center = options.startCenter
        val box = bounds
        when {
            center != null ->
                map.cameraPosition = CameraPosition.Builder().target(LatLng(center.first, center.second))
                    .zoom(options.startZoom ?: 12.0).build()
            box != null && box.size == 4 ->
                map.moveCamera(CameraUpdateFactory.newLatLngBounds(LatLngBounds.from(box[3], box[2], box[1], box[0]), 32))
        }
    }
}
