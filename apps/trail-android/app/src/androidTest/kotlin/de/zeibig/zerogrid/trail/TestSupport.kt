package de.zeibig.zerogrid.trail

import android.content.Context
import android.content.Intent
import android.os.ParcelFileDescriptor
import android.os.SystemClock
import android.view.MotionEvent
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.io.OutputStream

/** Shared by the device tests of the map screen. */
object TestSupport {
    val instrumentation get() = InstrumentationRegistry.getInstrumentation()
    val app: TrailApp get() = instrumentation.targetContext.applicationContext as TrailApp

    fun shell(command: String) {
        instrumentation.uiAutomation.executeShellCommand(command).use {
            ParcelFileDescriptor.AutoCloseInputStream(it).use { stream -> stream.copyTo(OutputStream.nullOutputStream()) }
        }
    }

    /** Runs a shell command as the shell user and returns what it prints. */
    fun shellOutput(command: String): String =
        instrumentation.uiAutomation.executeShellCommand(command).use {
            ParcelFileDescriptor.AutoCloseInputStream(it).use { stream -> stream.readBytes().decodeToString() }
        }

    /** Taps the first of the buttons [viewIds] that the window with the focus (the system's permission dialog) has; waits for one. */
    fun clickInDialog(vararg viewIds: String, seconds: Int = 20) {
        waitFor("a dialog button of ${viewIds.toList()}", seconds) {
            val root = instrumentation.uiAutomation.rootInActiveWindow
            viewIds.any { id ->
                root?.findAccessibilityNodeInfosByViewId(id).orEmpty().firstOrNull()
                    ?.performAction(android.view.accessibility.AccessibilityNodeInfo.ACTION_CLICK) == true
            }
        }
    }

    /** Polls [condition] until it holds; fails with [what] after [seconds]. No fixed sleeps. */
    fun waitFor(what: String, seconds: Int, condition: () -> Boolean) {
        val end = SystemClock.elapsedRealtime() + seconds * 1000L
        while (!condition()) {
            if (SystemClock.elapsedRealtime() > end) throw AssertionError("Timed out waiting for $what")
            Thread.sleep(50)
        }
    }

    /** The fixture of the repository (a test asset), copied where the app may read it; the app moves what it installs. */
    fun fixture(name: String): File {
        val target = File(instrumentation.targetContext.cacheDir, "fixture/$name")
        target.deleteRecursively()
        target.mkdirs()
        val assets = instrumentation.context.assets
        for (file in assets.list(name)!!) {
            assets.open("$name/$file").use { input -> File(target, file).outputStream().use { input.copyTo(it) } }
        }
        return target
    }

    /** Opens the core anew in this process and resets the look: without data, with the region [fixture] (null: no region). */
    fun freshApp(fixture: String? = "mini") {
        app.restartForTest(AppStart.Options(resetData = true, importFixture = fixture?.let { fixture(it).path }))
        // The look is the app's, not the core's; a first start is light without relief.
        app.look.setDark(false)
        app.look.reliefStrength.value = 0.0
        app.look.saveRelief()
    }

    /** The intent that starts the activity over [lat], [lon] at [zoom]; null for the camera the app chooses itself. */
    fun launchIntent(lat: Double? = null, lon: Double? = null, zoom: Double? = null): Intent {
        val intent = Intent(app, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        if (lat != null && lon != null) intent.putExtra("startCenter", "$lat,$lon")
        if (zoom != null) intent.putExtra("startZoom", zoom.toString())
        return intent
    }

    /** A finger drawn over the screen from ([x0], [y0]) to ([x1], [y1]) in [steps] moves, as real input. */
    fun swipe(x0: Float, y0: Float, x1: Float, y1: Float, steps: Int = 12) {
        val start = SystemClock.uptimeMillis()
        fun send(action: Int, x: Float, y: Float) {
            val event = MotionEvent.obtain(start, SystemClock.uptimeMillis(), action, x, y, 0)
            event.source = android.view.InputDevice.SOURCE_TOUCHSCREEN
            instrumentation.sendPointerSync(event)
            event.recycle()
        }
        send(MotionEvent.ACTION_DOWN, x0, y0)
        for (i in 1..steps) {
            send(MotionEvent.ACTION_MOVE, x0 + (x1 - x0) * i / steps, y0 + (y1 - y0) * i / steps)
            Thread.sleep(16)
        }
        send(MotionEvent.ACTION_UP, x1, y1)
    }
}
