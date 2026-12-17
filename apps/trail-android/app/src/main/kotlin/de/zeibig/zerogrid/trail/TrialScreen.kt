package de.zeibig.zerogrid.trail

import android.content.Context
import android.os.Build
import android.os.SystemClock
import android.system.Os
import android.system.OsConstants
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.zeibig.zerogrid.core.LatLon
import de.zeibig.zerogrid.core.LegInput
import de.zeibig.zerogrid.core.OptionValue
import de.zeibig.zerogrid.core.planAddWaypoint
import de.zeibig.zerogrid.core.planEmpty
import de.zeibig.zerogrid.trail.core.CoreHost
import de.zeibig.zerogrid.trail.core.ValhallaMobileEngine
import de.zeibig.zerogrid.trail.design.LocalZG
import de.zeibig.zerogrid.trail.design.SettingsRow
import de.zeibig.zerogrid.trail.design.ZG
import de.zeibig.zerogrid.trail.design.ZGButton
import de.zeibig.zerogrid.trail.design.ZGButtonKind
import java.io.File
import java.util.Locale
import java.util.zip.ZipFile
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

// Trial page: remove after the trial on the S23.
// The page "Geräteprüfung" for the first run on a real phone. Its wiring is the row in the page
// "Über ZeroGrid" (`TrialRow`), the start extra `trial` (`AppStart.opensTrial`, set in
// `MainActivity`) and `TrialOverlay` in `MainActivity`; deleting this file and those three lines removes it.

/** Whether the page is open; the row, the start extra and the page itself share it. */
object TrialHook {
    val open = MutableStateFlow(false)
}

/** What `scripts/install-phone.sh` pushes to the phone. */
const val TRIAL_PACKAGE = "/data/local/tmp/isarwinkel-achensee"

/** The lines of the trial page; each is empty until its check is done. */
class TrialState {
    var system by mutableStateOf("")
    var core by mutableStateOf("")
    var map by mutableStateOf("")
    var route by mutableStateOf("")
    var pages by mutableStateOf("")
    var version by mutableStateOf("")
    var busy by mutableStateOf(false)
}

class Trial(private val app: Context, private val state: TrialState) {
    private var host: CoreHost? = null
    /** The map's bounds changed because a region was installed here. */
    var installed = false
        private set

    init {
        state.system = "Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT}), ${Build.MANUFACTURER} ${Build.MODEL}"
        state.pages = "Seitengröße: ${systemPageKb()}/${libraryAlignmentKb()} KB"
        val info = app.packageManager.getPackageInfo(app.packageName, 0)
        state.version = "Version ${info.versionName} (${info.longVersionCode})"
    }

    /** Blocking. Installs the package from the phone's temp folder if no region is installed yet. */
    fun prepare(host: CoreHost, engine: ValhallaMobileEngine) {
        this.host = host
        try {
            if (host.core.overview().regions.isEmpty()) install(host)
            state.core = "Kern: ok (Valhalla ${engine.version()})"
        } catch (e: Throwable) {
            failed(e)
        }
    }

    /** The start failed before the page could measure; errors like UnsatisfiedLinkError are Throwables, not Exceptions. */
    fun failed(e: Throwable) {
        if (e is kotlinx.coroutines.CancellationException) throw e
        android.util.Log.e("TrailTrial", "start failed", e)
        state.core = "Kern: Fehler, ${e.message ?: e}"
    }

    private fun install(host: CoreHost) {
        val source = File(TRIAL_PACKAGE)
        if (!File(source, "manifest.json").canRead()) {
            // Samsung may keep apps out of /data/local/tmp more strictly than the emulator.
            state.map = "Karte: Das Paket ist für die App nicht lesbar: $TRIAL_PACKAGE"
            return
        }
        val copy = File(app.cacheDir, "import/${source.name}")
        try {
            copy.deleteRecursively()
            source.copyRecursively(copy, overwrite = true)
            host.core.installLocalRegion(copy.path)
            installed = true
        } catch (e: Throwable) {
            state.map = "Karte: Das Paket unter $TRIAL_PACKAGE ließ sich nicht installieren, ${e.message ?: e}"
        }
    }

    /** Blocking: routes the reference hike through the core and Valhalla. */
    fun measureRoute() {
        val host = host ?: return
        state.busy = true
        try {
            val leg = LegInput(
                profile = "hike",
                options = listOf(OptionValue("use_hills", 0.8), OptionValue("max_hiking_difficulty", 3.0)),
            )
            val request = listOf(47.6803 to 11.5741, 47.6625 to 11.5233, 47.645 to 11.556)
                .fold(planEmpty()) { plan, (lat, lon) -> planAddWaypoint(plan, LatLon(lat, lon), leg) }
            val started = SystemClock.elapsedRealtime()
            val plan = host.core.planRoute(request)
            val ms = SystemClock.elapsedRealtime() - started
            state.route = if (plan.total.failedLegs == 0u) {
                "Route: ${decimal(plan.total.distanceM / 1000, 2)} km in $ms ms"
            } else {
                "Route: Fehler, ${plan.legs.firstNotNullOfOrNull { it.errorMessage } ?: "unbekannt"}"
            }
        } catch (e: Throwable) {
            state.route = "Route: Fehler, ${e.message ?: e}"
        } finally {
            state.busy = false
        }
    }

    fun mapDrawn(seconds: Double) {
        state.map = "Karte: gezeichnet nach ${decimal(seconds, 1)} s"
    }

    private fun decimal(value: Double, digits: Int) = String.format(Locale.GERMAN, "%.${digits}f", value)

    private fun systemPageKb() = (Os.sysconf(OsConstants._SC_PAGESIZE) / 1024).toString()

    /**
     * The smallest segment alignment among the app's native libraries, read from the APK:
     * 16 KB is what Android 15+ phones with 16 KB pages need.
     */
    private fun libraryAlignmentKb(): String = try {
        ZipFile(app.applicationInfo.sourceDir).use { zip ->
            val abi = Build.SUPPORTED_ABIS.first { a -> zip.entries().asSequence().any { it.name.startsWith("lib/$a/") } }
            val smallest = zip.entries().asSequence()
                .filter { it.name.startsWith("lib/$abi/") && it.name.endsWith(".so") }
                .minOf { entry -> zip.getInputStream(entry).use { loadAlignment(it.readNBytes(4096)) } }
            (smallest / 1024).toString()
        }
    } catch (e: Exception) {
        "?"
    }

    /** The largest `p_align` among the PT_LOAD headers of a 64-bit little-endian ELF file. */
    private fun loadAlignment(head: ByteArray): Long {
        val buffer = java.nio.ByteBuffer.wrap(head).order(java.nio.ByteOrder.LITTLE_ENDIAN)
        val tableStart = buffer.getLong(0x20).toInt()
        val entrySize = buffer.getShort(0x36).toInt()
        val count = buffer.getShort(0x38).toInt()
        var alignment = 0L
        for (i in 0 until count) {
            val at = tableStart + i * entrySize
            if (buffer.getInt(at) == 1) alignment = maxOf(alignment, buffer.getLong(at + 0x30))
        }
        return alignment
    }
}

/** The row in "Über ZeroGrid" that opens the page. */
@Composable
fun TrialRow(onClick: () -> Unit) {
    SettingsRow("Geräteprüfung", "", onClick, Modifier.testTag("settings-trial"))
}

/** The page over the whole screen; shows when [TrialHook] says so. [onRegionsChanged] gets the new bounds after an install. */
@Composable
fun TrialOverlay(start: StartState, firstRendered: StateFlow<Double?>?, onRegionsChanged: (List<Double>?) -> Unit) {
    val open by TrialHook.open.collectAsState()
    if (!open) return
    val context = LocalContext.current
    val state = remember { TrialState() }
    val trial = remember { Trial(context.applicationContext, state) }
    val scope = rememberCoroutineScope()
    val drawn = firstRendered?.collectAsState()?.value
    LaunchedEffect(drawn) { drawn?.let { trial.mapDrawn(it) } }
    BackHandler { TrialHook.open.value = false }
    LaunchedEffect(start) {
        when (start) {
            is StartState.Ready -> withContext(Dispatchers.IO) {
                trial.prepare(start.host, start.engine)
                if (trial.installed) {
                    val bounds = start.host.core.overview().bounds
                    withContext(Dispatchers.Main) { onRegionsChanged(bounds) }
                }
                trial.measureRoute()
            }
            is StartState.Failed -> state.core = "Kern: Fehler, ${start.message}"
            StartState.Starting -> {}
        }
    }
    Column(
        Modifier
            .fillMaxSize()
            .background(LocalZG.current.ground)
            .statusBarsPadding()
            .navigationBarsPadding()
            .verticalScroll(rememberScrollState())
            .padding(16.dp)
            .testTag("trial-page"),
        verticalArrangement = Arrangement.spacedBy(ZG.Space.s2),
    ) {
        Text("Geräteprüfung", fontSize = 20.sp, fontWeight = FontWeight.SemiBold)
        listOf(state.system, state.core, state.map, state.route, state.pages, state.version).forEach { line ->
            Text(line.ifEmpty { "…" })
        }
        ZGButton(onClick = { scope.launch(Dispatchers.Default) { trial.measureRoute() } }, enabled = !state.busy && start is StartState.Ready) { Text("Nochmal messen") }
        ZGButton(onClick = { TrialHook.open.value = false }) { Text("Schließen") }
    }
}
