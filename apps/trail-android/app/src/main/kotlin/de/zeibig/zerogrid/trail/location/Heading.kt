package de.zeibig.zerogrid.trail.location

import android.content.Context
import android.hardware.GeomagneticField
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import kotlin.math.abs
import kotlin.math.atan2

/** When and how the cone at the position dot shows where the phone points. */
object HeadingCone {
    /** A compass less sure than this, in degrees, draws no cone. */
    const val MAX_ACCURACY = 30.0

    /** The heading to draw, in degrees from true north; null if the compass is not reliable. */
    fun degrees(trueHeading: Double, accuracyDeg: Double): Double? =
        if (accuracyDeg >= 0 && accuracyDeg <= MAX_ACCURACY) trueHeading else null

    // Not used for drawing: the cone layer is aligned with the map, so MapLibre rotates it with the map.
    /** How far the cone turns on the screen, clockwise in degrees, 0 until 360, on a map turned by [mapDirection]. */
    fun rotation(heading: Double, mapDirection: Double): Double {
        val turn = (heading - mapDirection) % 360
        val positive = if (turn < 0) turn + 360 else turn
        return if (positive >= 360) 0.0 else positive
    }

    /** The compass runs only while the map is on screen and shows the position dot. */
    fun wanted(mapVisible: Boolean, locating: Boolean) = mapVisible && locating

    /**
     * Magnetic heading, 0 until 360, from the rotation matrix of the sensor. Flat in the hand it is
     * where the top edge points; held up to look at the map it is where the back points, as the
     * top edge then points into the sky.
     */
    fun azimuth(matrix: FloatArray): Double {
        val flat = abs(matrix[8]) > UPRIGHT_LIMIT
        val radians = if (flat) atan2(matrix[1].toDouble(), matrix[4].toDouble()) else atan2(-matrix[2].toDouble(), -matrix[5].toDouble())
        return wrap(Math.toDegrees(radians))
    }

    /** True north from magnetic north, 0 until 360. */
    fun trueNorth(magnetic: Double, declination: Double): Double = wrap(magnetic + declination)

    /**
     * The compass's uncertainty in degrees. The sensor's own estimate ([estimatedRad], radians, -1 or
     * missing if it has none) wins; otherwise the coarse level of the event tells.
     */
    fun accuracyDegrees(estimatedRad: Float?, level: Int): Double {
        if (estimatedRad != null && estimatedRad >= 0) return Math.toDegrees(estimatedRad.toDouble())
        return when (level) {
            SensorManager.SENSOR_STATUS_ACCURACY_HIGH -> 15.0
            SensorManager.SENSOR_STATUS_ACCURACY_MEDIUM -> 30.0
            else -> -1.0
        }
    }

    private fun wrap(degrees: Double): Double {
        val turn = degrees % 360
        return if (turn < 0) turn + 360 else turn
    }

    /** About 45 degrees of tilt: the matrix's z axis (the screen's normal) points more up or down than that. */
    private const val UPRIGHT_LIMIT = 0.7
}

/**
 * Where the phone points: tells [onHeading] each new heading in degrees from true north, null
 * while it is not reliable.
 */
interface HeadingProvider {
    var onHeading: ((Double?) -> Unit)?
    fun start()
    fun stop()
}

/** The declination at a fix, worked out once per fix: the sensor reports many times a second, a fix once a second. */
class DeclinationCache {
    private var place: Location? = null
    private var declination: Float? = null

    fun at(location: Location?): Float? {
        if (location == null) return null
        if (location !== place) {
            place = location
            declination = SystemHeading.declinationAt(location.lat, location.lon, location.altitude ?: 0.0, location.timeMs)
        }
        return declination
    }
}

/**
 * The compass of the phone, from the rotation vector sensor. [declination] is the angle from
 * magnetic to true north at the place, null where unknown (then the heading stays magnetic).
 * Without the sensor nothing comes.
 */
class SystemHeading(context: Context, private val declination: () -> Float?) : HeadingProvider, SensorEventListener {
    override var onHeading: ((Double?) -> Unit)? = null
    private val manager = context.getSystemService(SensorManager::class.java)
    private val sensor = manager?.getDefaultSensor(Sensor.TYPE_ROTATION_VECTOR)
    private val matrix = FloatArray(9)
    private var reported: Double? = null
    /** [reported] holds what was last told, which may be null. */
    private var told = false
    private var running = false

    override fun start() {
        if (running || sensor == null) return
        running = true
        told = false
        manager.registerListener(this, sensor, SensorManager.SENSOR_DELAY_UI)
    }

    override fun stop() {
        if (!running) return
        running = false
        manager?.unregisterListener(this)
    }

    override fun onSensorChanged(event: SensorEvent) {
        SensorManager.getRotationMatrixFromVector(matrix, event.values)
        val magnetic = HeadingCone.azimuth(matrix)
        val heading = HeadingCone.degrees(
            HeadingCone.trueNorth(magnetic, (declination() ?: 0f).toDouble()),
            HeadingCone.accuracyDegrees(event.values.getOrNull(4), event.accuracy),
        )
        // The cone follows in steps of 3 degrees, as the iPhone's heading filter does.
        if (told && !changed(heading)) return
        told = true
        reported = heading
        onHeading?.invoke(heading)
    }

    private fun changed(heading: Double?): Boolean {
        val before = reported
        return if (heading == null || before == null) heading != before else angle(heading, before) >= MIN_STEP
    }

    override fun onAccuracyChanged(sensor: Sensor?, accuracy: Int) {}

    private fun angle(a: Double, b: Double): Double {
        val d = abs(a - b) % 360
        return if (d > 180) 360 - d else d
    }

    companion object {
        private const val MIN_STEP = 3.0

        /** The angle from magnetic to true north at a place, in degrees. */
        fun declinationAt(lat: Double, lon: Double, altitude: Double, timeMs: Long): Float =
            GeomagneticField(lat.toFloat(), lon.toFloat(), altitude.toFloat(), timeMs).declination
    }
}
