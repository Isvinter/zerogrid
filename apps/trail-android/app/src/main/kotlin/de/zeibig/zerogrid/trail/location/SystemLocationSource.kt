package de.zeibig.zerogrid.trail.location

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.location.altitude.AltitudeConverter
import android.location.LocationListener
import android.location.LocationManager
import android.location.LocationRequest
import android.os.Build
import android.os.Handler
import android.os.Looper
import java.io.IOException
import java.util.concurrent.Executors

/**
 * The GPS of the phone through `LocationManager`; no Google services. Uses the fused provider
 * where the phone has one (Samsung's and the emulator's have), else the GPS chip.
 */
class SystemLocationSource(private val context: Context) : LocationSource {
    private val manager = context.getSystemService(LocationManager::class.java)
    private val prefs = context.getSharedPreferences("location", Context.MODE_PRIVATE)
    private val main = Handler(Looper.getMainLooper())

    /** Fixes come here, in order. */
    private val worker = Executors.newSingleThreadExecutor { Thread(it, "location").apply { isDaemon = true } }
    private var converter: AltitudeConverter? = null
    override var sink: LocationSink? = null
    private var listening = false

    /** The provider the positions come from. */
    val provider: String
        get() = if (manager.hasProvider(LocationManager.FUSED_PROVIDER)) LocationManager.FUSED_PROVIDER else LocationManager.GPS_PROVIDER

    override val permission: LocationPermission
        get() = when {
            granted(Manifest.permission.ACCESS_FINE_LOCATION) -> LocationPermission.PRECISE
            granted(Manifest.permission.ACCESS_COARSE_LOCATION) -> LocationPermission.APPROXIMATE
            // Android does not tell "never asked" from "refused"; the screen notes it when it asks.
            prefs.getBoolean(ASKED, false) -> LocationPermission.DENIED
            else -> LocationPermission.NOT_ASKED
        }

    /** The dialog is about to be shown. */
    fun markAsked() {
        prefs.edit().putBoolean(ASKED, true).apply()
    }

    private fun granted(permission: String) =
        context.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED

    /** Runs on [worker], where the system delivers: the height conversion may read files. */
    private val listener = LocationListener { location ->
        val msl = mslAltitude(location)
        val position = Location(
            lat = location.latitude,
            lon = location.longitude,
            altitude = if (location.hasAltitude()) location.altitude else null,
            timeMs = location.time,
            accuracyM = if (location.hasAccuracy()) location.accuracy else null,
            speedMps = if (location.hasSpeed()) location.speed else null,
            bearingDeg = if (location.hasBearing()) location.bearing else null,
        )
        main.post { if (listening) sink?.received(position, msl) }
    }

    /** Height above sea level: the phone's own, else computed from the ellipsoid height (Android 14 and up), else unknown. */
    private fun mslAltitude(location: android.location.Location): Double? {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.UPSIDE_DOWN_CAKE) return null
        if (location.hasMslAltitude()) return location.mslAltitudeMeters
        if (!location.hasAltitude()) return null
        return try {
            val converter = converter ?: AltitudeConverter().also { converter = it }
            converter.addMslAltitudeToLocation(context, location)
            if (location.hasMslAltitude()) location.mslAltitudeMeters else null
        } catch (_: IOException) {
            null
        } catch (_: IllegalArgumentException) {
            null
        }
    }

    override fun start(profile: LocationProfile) {
        if (listening) return
        val request = LocationRequest.Builder(profile.intervalMs).setQuality(LocationRequest.QUALITY_HIGH_ACCURACY).build()
        try {
            manager.requestLocationUpdates(provider, request, worker, listener)
            listening = true
        } catch (e: SecurityException) {
            sink?.failed(e)
        }
    }

    override fun stop() {
        listening = false
        manager.removeUpdates(listener)
    }

    private companion object {
        const val ASKED = "asked"
    }
}
