package de.zeibig.zerogrid.trail.location

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/** What the position needs of the map. */
interface PositionMap {
    /** Draws the dot at [location] with a cone towards [heading] (degrees from true north); null removes them. */
    fun showPosition(location: Location?, heading: Double?)

    /** Centres on the place, at [minZoom] or closer. */
    fun centre(lat: Double, lon: Double, minZoom: Double)
}

/** Why the map could not be centred on the own position; [canOpenSettings] adds the button into the app's settings. */
data class LocationHint(val text: String, val canOpenSettings: Boolean = false)

/**
 * The location button and the dot behind it, for one screen. Only the button switches the own
 * position on and off, so the GPS costs no battery unless asked for. The GPS is the service's;
 * this asks it for the demand MAP.
 */
class PositionController(
    private val service: LocationService,
    private val map: PositionMap,
    private val compass: HeadingProvider,
    private val scope: CoroutineScope,
) {
    private val _locating = MutableStateFlow(false)

    /** The own position is shown and the GPS runs. */
    val locating: StateFlow<Boolean> = _locating.asStateFlow()

    private val _accuracy = MutableStateFlow<Double?>(null)

    /** How uncertain the own position is, in metres; null while it is unknown. */
    val accuracy: StateFlow<Double?> = _accuracy.asStateFlow()

    val hint = MutableStateFlow<LocationHint?>(null)

    /** Shows Android's dialog for the permission; set by the screen. */
    var askPermission: (() -> Unit)? = null

    /** Whether Android would show its dialog again after a refusal (`shouldShowRequestPermissionRationale`); set by the screen. */
    var canAskAgain: () -> Boolean = { false }

    /** The user asked for the position and it is not known yet: centre as soon as it is. */
    private var centreWhenLocated = false
    private var waiting: Job? = null
    private var expiry: Job? = null
    private var mapVisible = false
    private var compassRunning = false
    private var heading: Double? = null

    /** The heading the cone is drawn with; for the device tests. */
    val headingOnMap: Double? get() = heading

    init {
        compass.onHeading = { showHeading(it) }
        scope.launch { service.last.collect { onFix() } }
        scope.launch { service.running.collect { refresh() } }
    }

    /** The button: switches the own position on and centres on it, or switches it off. */
    fun toggle() {
        if (_locating.value) stopLocating() else startLocating()
    }

    private fun startLocating() {
        hint.value = null
        when (service.permission.value) {
            // Always ask: after a single refusal, a "Nur diesmal" that ran out or a revoke Android shows the dialog again,
            // and where it does not it answers at once, which [permissionAnswered] turns into the hint with the settings.
            LocationPermission.NOT_ASKED -> {
                centreWhenLocated = true
                askPermission?.invoke()
            }
            LocationPermission.APPROXIMATE -> hint.value = permissionHint(LocationPermission.APPROXIMATE, canAskAgain())
            LocationPermission.PRECISE -> begin()
        }
    }

    /** Shows the own position, centres on it at zoom 14 or closer; says so if none comes within 10 s. */
    private fun begin() {
        _locating.value = true
        if (mapVisible) service.require(LocationDemand.MAP)
        if (service.knowsPosition) {
            service.last.value?.let { _accuracy.value = it.accuracyM?.toDouble(); centre(it) }
        } else {
            waitForFix()
        }
    }

    /** Releases the GPS of the map; the dot goes unless a later stage still needs the GPS. */
    private fun stopLocating() {
        _locating.value = false
        centreWhenLocated = false
        waiting?.cancel()
        _accuracy.value = null
        service.release(LocationDemand.MAP)
        refresh()
    }

    /** Centres as soon as a position arrives. After the wait the map stays where the user moved it. */
    private fun waitForFix() {
        centreWhenLocated = true
        waiting?.cancel()
        waiting = scope.launch {
            delay(NO_FIX_AFTER_MS)
            if (centreWhenLocated) {
                centreWhenLocated = false
                hint.value = LocationHint(NO_FIX_HINT)
            }
        }
    }

    private fun centre(location: Location) {
        centreWhenLocated = false
        waiting?.cancel()
        hint.value = null
        map.centre(location.lat, location.lon, CENTRE_ZOOM)
    }

    /** The permission may have changed (the screen comes back from the settings): look at it anew. */
    fun permissionChanged() {
        service.permissionChanged()
        if (service.permission.value == LocationPermission.PRECISE) {
            // A hint about the permission is out of date now; the one about a missing fix is not.
            if (hint.value?.text.let { it == NO_PERMISSION_HINT || it == LocationService.APPROXIMATE_HINT }) hint.value = null
            if (centreWhenLocated && !_locating.value) begin()
        } else if (_locating.value) {
            // Taken away in the settings while shown.
            stopLocating()
        }
    }

    /** The dialog was answered (or Android answered at once): go on if allowed, else say why not. */
    fun permissionAnswered() {
        permissionChanged()
        if (centreWhenLocated && !_locating.value) {
            centreWhenLocated = false
            hint.value = permissionHint(service.permission.value, canAskAgain())
        }
    }

    /**
     * Whether the map is on screen. In stage 1 the GPS stops with the screen and comes back with
     * it, while the position is switched on.
     */
    fun setMapVisible(visible: Boolean) {
        if (visible == mapVisible) return
        mapVisible = visible
        // The permission may have changed in the settings meanwhile.
        if (visible) permissionChanged()
        if (_locating.value) {
            if (visible) service.require(LocationDemand.MAP) else service.release(LocationDemand.MAP)
        }
        updateCompass()
        refresh()
    }

    private fun onFix() {
        // A position that is already old is neither shown nor centred on.
        val last = service.last.value?.takeIf { service.knowsPosition }
        if (_locating.value) {
            _accuracy.value = last?.accuracyM?.toDouble()
            if (last != null && centreWhenLocated) centre(last)
        }
        refresh()
    }

    /** The dot shows while the GPS runs and the last position is not older than two minutes; a stale one is not drawn as current. */
    private fun refresh() {
        draw()
        updateCompass()
        expiry?.cancel()
        val last = service.last.value
        if (last != null && service.knowsPosition) {
            val left = service.millisUntilStale(last)
            expiry = scope.launch {
                delay(left.coerceAtLeast(0) + 1)
                refresh()
            }
        }
    }

    private fun draw() {
        val last = service.last.value
        val fresh = last != null && service.knowsPosition
        map.showPosition(if (fresh) last else null, if (fresh) heading else null)
    }

    private fun updateCompass() {
        val wanted = HeadingCone.wanted(mapVisible, service.running.value)
        if (wanted == compassRunning) return
        compassRunning = wanted
        if (wanted) {
            compass.start()
        } else {
            compass.stop()
            showHeading(null)
        }
    }

    private fun showHeading(value: Double?) {
        // A value that comes in after the stop draws nothing.
        heading = if (compassRunning) value else null
        draw()
    }

    /** For the screen's own settings button. */
    fun dismissHint() {
        hint.value = null
    }

    companion object {
        const val NO_PERMISSION_HINT = "Position nicht verfügbar – Standortzugriff in den Einstellungen erlauben."
        const val NO_FIX_HINT = "Position noch nicht verfügbar."
        const val NO_FIX_AFTER_MS = 10_000L
        const val CENTRE_ZOOM = 14.0
    }
}

/**
 * What to tell after the permission was asked for and is still not (fully) given; null if it is. [canAskAgain] is
 * Android's `shouldShowRequestPermissionRationale`: true after a first refusal, when the next tap shows the dialog
 * again, false once it is refused for good or the system answered without a dialog. Only then the settings help.
 */
fun permissionHint(permission: LocationPermission, canAskAgain: Boolean): LocationHint? = when (permission) {
    LocationPermission.PRECISE -> null
    LocationPermission.APPROXIMATE -> LocationHint(LocationService.APPROXIMATE_HINT, canOpenSettings = true)
    LocationPermission.NOT_ASKED -> LocationHint(PositionController.NO_PERMISSION_HINT, canOpenSettings = !canAskAgain)
}
