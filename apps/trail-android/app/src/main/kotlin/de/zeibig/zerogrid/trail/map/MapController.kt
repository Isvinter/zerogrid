package de.zeibig.zerogrid.trail.map

import android.graphics.PointF
import android.graphics.RectF
import android.os.SystemClock
import androidx.compose.ui.graphics.toArgb
import de.zeibig.zerogrid.trail.core.describe
import de.zeibig.zerogrid.trail.design.ZG
import de.zeibig.zerogrid.trail.location.Location
import de.zeibig.zerogrid.trail.location.PositionDot
import de.zeibig.zerogrid.trail.location.PositionMap
import de.zeibig.zerogrid.trail.search.SearchOverlay
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.maplibre.android.camera.CameraPosition
import org.maplibre.android.camera.CameraUpdateFactory
import org.maplibre.android.geometry.LatLng
import org.maplibre.android.maps.MapLibreMap
import org.maplibre.android.maps.MapView
import org.maplibre.android.maps.Style
import org.maplibre.android.style.layers.HillshadeLayer
import org.maplibre.android.style.layers.Property
import org.maplibre.android.style.layers.PropertyFactory
import org.maplibre.android.style.layers.RasterLayer

/** The layers of a MapLibre style, as the look sees them. */
private class StyleLayers(private val style: Style) : LookLayers {
    override fun has(id: String) = style.getLayer(id) != null

    override fun setVisible(id: String, visible: Boolean) {
        style.getLayer(id)?.setProperties(PropertyFactory.visibility(if (visible) Property.VISIBLE else Property.NONE))
    }

    override fun setRasterOpacity(id: String, opacity: Double) {
        (style.getLayer(id) as? RasterLayer)?.setProperties(PropertyFactory.rasterOpacity(opacity.toFloat()))
    }

    override fun setHillshadeExaggeration(id: String, exaggeration: Double) {
        (style.getLayer(id) as? HillshadeLayer)?.setProperties(PropertyFactory.hillshadeExaggeration(exaggeration.toFloat()))
    }
}

/**
 * The map and what the screen needs to know about it. Lives as long as the screen, longer than
 * the map view: [attach] gives it each map the view makes anew, [detach] takes it away.
 * [styles] reads the bundled style and has the core fill it; it blocks, so it runs off the main thread.
 */
class MapController(
    private val styles: (MapBase, Boolean) -> String,
    val look: MapLook,
    bounds: List<Double>?,
    private val scope: CoroutineScope,
    private val density: Float,
    /** Write where the camera stands to the log whenever it rests; the device checks read it. Debug builds only. */
    private val logCamera: Boolean = false,
) : PositionMap {
    private val _base = MutableStateFlow(MapBase.SUMMER)
    val base: StateFlow<MapBase> = _base.asStateFlow()
    val dark: StateFlow<Boolean> = look.dark

    /** How strongly the slope shading of the winter map shows, 0…1. */
    val slopeOpacity: MutableStateFlow<Double> = look.slopeOpacity

    /** How strongly the dark map shades the terrain, 0…1; at 0 it is not drawn at all. */
    val reliefStrength: MutableStateFlow<Double> = look.reliefStrength

    /** A failure worth telling the user, in German. */
    val message = MutableStateFlow<String?>(null)

    /** True once the current style is drawn completely. */
    private val _rendered = MutableStateFlow(false)
    val rendered: StateFlow<Boolean> = _rendered.asStateFlow()

    /** Seconds from the first map of this screen until a style was drawn completely. */
    private val _firstRenderedAfter = MutableStateFlow<Double?>(null)
    val firstRenderedAfter: StateFlow<Double?> = _firstRenderedAfter.asStateFlow()

    /** The user moved the map by hand. */
    var onUserMove: (() -> Unit)? = null

    /** The map was tapped, and no search dot was under the finger. */
    var onMapTap: (() -> Unit)? = null

    /** A search dot was tapped; its index. */
    var onDotTap: ((Int) -> Unit)? = null

    /** West, south, east, north of the active regions; null if there is none. */
    var bounds: List<Double>? = bounds
        private set

    /** The own position; it puts itself into every style that is loaded. */
    val dot = PositionDot(density) { (if (look.dark.value) ZG.dark else ZG.light).accent.toArgb() }

    /** The search hits; they put themselves into every style that is loaded. */
    val search = SearchOverlay(density) { MapCamera.start(bounds).let { (lat, lon) -> de.zeibig.zerogrid.core.LatLon(lat, lon) } }

    private var map: MapLibreMap? = null
    private var view: MapView? = null
    private var style: Style? = null
    private var attachedAt = 0L
    private var loadTicket = 0
    private var ornamentTop = 0
    private var ornamentBottom = 0
    private var ornamentSide = 0
    private var attributionLeft: Int? = null

    /** How many styles were loaded into a map so far; for the device tests. */
    @Volatile var styleLoads = 0
        private set

    /** Styles that could not be loaded; for the device tests. */
    @Volatile var loadFailures = 0
        private set

    init {
        // The sliders move the map live, without loading the style again.
        scope.launch {
            look.slopeOpacity.collect { style?.let { look.applySlope(StyleLayers(it)) } }
        }
        scope.launch {
            look.reliefStrength.collect {
                look.saveRelief()
                style?.let { look.applyRelief(StyleLayers(it)) }
            }
        }
    }

    /** Takes the map the view made: sets its limits and listeners and loads the style. */
    fun attach(map: MapLibreMap, view: MapView) {
        this.map = map
        this.view = view
        style = null
        attributionLeft = null
        attachedAt = SystemClock.elapsedRealtime()
        map.setMaxZoomPreference(MapCamera.MAX_ZOOM)
        search.attach(map, view)
        map.addOnCameraMoveStartedListener { reason ->
            val byGesture = reason == MapLibreMap.OnCameraMoveStartedListener.REASON_API_GESTURE
            if (byGesture) onUserMove?.invoke()
            search.cameraMoveStarted(byGesture)
        }
        map.addOnMapClickListener { place ->
            val dot = search.dotAt(map.projection.toScreenLocation(place).let { PointF(it.x, it.y) })
            if (dot != null) {
                onDotTap?.invoke(dot)
                true
            } else {
                onMapTap?.invoke()
                false
            }
        }
        // The styles ask for the pictograms by name; the first request draws and adds them.
        view.addOnStyleImageMissingListener { name ->
            Icons.bitmap(name, density)?.let { map.style?.addImage(name, it) }
        }
        view.addOnDidFinishRenderingMapListener { fully ->
            if (fully && style != null && !_rendered.value) {
                _rendered.value = true
                if (_firstRenderedAfter.value == null) {
                    _firstRenderedAfter.value = (SystemClock.elapsedRealtime() - attachedAt) / 1000.0
                }
            }
        }
        if (logCamera) {
            map.addOnCameraIdleListener {
                val camera = map.cameraPosition
                android.util.Log.i("TrailCamera", "idle ${camera.target?.latitude} ${camera.target?.longitude} ${camera.zoom}")
            }
        }
        view.addOnDidFailLoadingMapListener { reason -> fail(reason) }
        applyOrnaments()
        loadStyle()
    }

    /** The map view is gone; what it showed is not touched any more. */
    fun detach() {
        map = null
        view = null
        style = null
        dot.detach()
        search.detach()
        loadTicket++
    }

    /**
     * The camera at the start of a screen that has no saved one: as a test asks, else over the
     * installed regions or the Alps, at zoom 11.
     */
    fun startCamera(centre: Pair<Double, Double>?, zoom: Double?) {
        val (lat, lon) = centre ?: MapCamera.start(bounds)
        map?.cameraPosition = CameraPosition.Builder()
            .target(LatLng(lat, lon))
            .zoom((zoom ?: MapCamera.START_ZOOM).coerceAtMost(MapCamera.MAX_ZOOM))
            .build()
    }

    fun moveTo(target: LatLng, zoom: Double, animated: Boolean) {
        val map = map ?: return
        val update = CameraUpdateFactory.newLatLngZoom(target, zoom.coerceAtMost(MapCamera.MAX_ZOOM))
        if (animated) map.animateCamera(update) else map.moveCamera(update)
    }

    override fun showPosition(location: Location?, heading: Double?) = dot.show(location, heading)

    override fun centre(lat: Double, lon: Double, minZoom: Double) {
        val zoom = map?.cameraPosition?.zoom ?: return
        moveTo(LatLng(lat, lon), maxOf(zoom, minZoom), animated = true)
    }

    /**
     * Where the logo, the attribution and the compass stand: clear of the system bars and of the
     * collapsed sheet. In pixels.
     */
    fun setOrnamentInsets(top: Int, bottom: Int, side: Int) {
        ornamentTop = top
        ornamentBottom = bottom
        ornamentSide = side
        search.fitBottomDp = bottom / density.toDouble() + 50
        applyOrnaments()
    }

    private fun applyOrnaments() {
        val ui = map?.uiSettings ?: return
        ui.setLogoMargins(ornamentSide, 0, 0, ornamentBottom)
        // The button stands right of the logo, where the library puts it by default, moved as far as the logo is.
        ui.setAttributionMargins((attributionLeft ?: ui.attributionMarginLeft.also { attributionLeft = it }) + ornamentSide, 0, 0, ornamentBottom)
        ui.setCompassMargins(0, ornamentTop, ornamentSide, 0)
    }

    /**
     * The regions changed (installed, replaced, deleted, switched on or off): the core fills the
     * style anew, and the map draws all tiles again. The first active region brings the map to
     * it, unless it shows it already.
     */
    fun reloadRegions(bounds: List<Double>?) {
        val hadNone = this.bounds == null
        this.bounds = bounds
        map?.cameraPosition?.target?.let { shown ->
            MapCamera.jumpAfterRegionsChange(hadNone, bounds, shown.latitude, shown.longitude)?.let { (lat, lon) ->
                map?.moveCamera(CameraUpdateFactory.newLatLng(LatLng(lat, lon)))
            }
        }
        show(_base.value)
    }

    fun show(base: MapBase) {
        _base.value = base
        loadStyle()
    }

    /** Switches between light and dark. The camera stays. */
    fun setDark(dark: Boolean) {
        if (dark == look.dark.value) return
        look.setDark(dark)
        loadStyle()
    }

    private fun loadStyle() {
        val map = map ?: return
        _rendered.value = false
        style = null
        val ticket = ++loadTicket
        val base = _base.value
        val dark = look.dark.value
        scope.launch {
            try {
                val json = withContext(Dispatchers.IO) { styles(base, dark) }
                // A newer request or another map took over while the style was made.
                if (ticket != loadTicket || map !== this@MapController.map) return@launch
                // setStyle clears the old style at once; the dot must not touch it until the new one is in.
                dot.detach()
                search.detachStyle()
                map.setStyle(Style.Builder().fromJson(json)) { loaded ->
                    if (ticket != loadTicket) return@setStyle
                    style = loaded
                    dot.attach(loaded)
                    search.attachStyle(loaded)
                    styleLoads++
                    look.apply(StyleLayers(loaded))
                }
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Throwable) {
                fail(describe(e))
            }
        }
    }

    private fun fail(reason: String) {
        loadFailures++
        message.value = "Die Karte konnte nicht geladen werden: $reason"
    }

    // For the device tests: what the map really draws.

    /** The opacity the map draws the slope shading with; null without the layer. */
    fun slopeOpacityOnMap(): Double? =
        (style?.getLayer(MapLook.SLOPE_LAYER) as? RasterLayer)?.rasterOpacity?.value?.toDouble()

    /** Whether the map draws the relief at the moment. */
    fun reliefVisibleOnMap(): Boolean =
        style?.getLayer(MapLook.RELIEF_LAYER)?.visibility?.value == Property.VISIBLE

    /** Where the map draws the own position right now: the dot is in the style and the map renders it there; null if not. */
    fun dotDrawnAt(): LatLng? {
        val map = map ?: return null
        val shown = dot.takeIf { it.onMap }?.place ?: return null
        val point = map.projection.toScreenLocation(LatLng(shown.lat, shown.lon))
        val drawn = map.queryRenderedFeatures(point, PositionDot.DOT)
        return if (drawn.isNotEmpty()) LatLng(shown.lat, shown.lon) else null
    }

    /** How many contour lines the map shows at the moment; zero as well where the regions bring none. */
    fun contoursOnMap(): Int {
        val view = view ?: return 0
        val map = map ?: return 0
        val layers = listOf("contour-minor", "contour-major").filter { style?.getLayer(it) != null }
        if (layers.isEmpty()) return 0
        return map.queryRenderedFeatures(RectF(0f, 0f, view.width.toFloat(), view.height.toFloat()), *layers.toTypedArray()).size
    }
}
