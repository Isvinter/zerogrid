package de.zeibig.zerogrid.trail.core

import android.util.Log
import de.zeibig.zerogrid.core.CoreApp
import de.zeibig.zerogrid.core.CoreListener
import de.zeibig.zerogrid.core.GuidanceInfo
import de.zeibig.zerogrid.core.LiveInfo
import de.zeibig.zerogrid.core.RecordingInfo
import de.zeibig.zerogrid.core.SyncInfo
import java.io.File
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.launch

/** The bytes of a running download of a region. */
data class RegionProgress(val region: String, val done: ULong, val total: ULong)

/**
 * Background failures of the core end up in the log; the progress of a
 * download goes to whoever collects it. Events reach the main dispatcher
 * always later than the call that caused them: the core may hold a lock while
 * it calls, and nothing may call back into it from there.
 */
private class Listener(private val scope: CoroutineScope) : CoreListener {
    val progress = MutableSharedFlow<RegionProgress>(
        extraBufferCapacity = 64,
        onBufferOverflow = BufferOverflow.DROP_OLDEST,
    )

    override fun onError(message: String) {
        Log.e("core", message)
    }

    /** Called on the thread that runs `installRegion`. */
    override fun onRegionProgress(region: String, done: ULong, total: ULong) {
        scope.launch { progress.emit(RegionProgress(region, done, total)) }
    }

    // The rest is empty until the stage that shows it.

    // Stage 2: recording.
    override fun onRecording(status: RecordingInfo) {}

    // Stage 2: guidance.
    override fun onGuidance(status: GuidanceInfo?) {}

    // Later stage: synchronisation, tours, routes, packing, messages, live position.
    override fun onSync(status: SyncInfo) {}
    override fun onToursChanged(tracks: List<String>) {}
    override fun onRoutesChanged(routes: List<String>) {}
    override fun onPackChanged() {}
    override fun onMessagesChanged() {}
    override fun onLive(status: LiveInfo?, ended: String) {}
    override fun onLivePositions() {}
    override fun onBodyChanged() {}
}

/**
 * The Rust core and the directories it works in. One instance per app start;
 * as thread-safe as `CoreApp` itself. `main` is where events are delivered.
 */
class CoreHost(dataDir: File, main: CoroutineDispatcher) {
    private val listener = Listener(CoroutineScope(SupervisorJob() + main))

    /** Where the core keeps the installed regions, one folder each. */
    val regionsDir: File = File(dataDir, "regions").also { it.mkdirs() }

    val core: CoreApp = CoreApp.open(dataDir.path, listener)

    /** The bytes of a running download, on the main dispatcher; at most every 150 ms per region. */
    val regionProgress: SharedFlow<RegionProgress> = listener.progress.asSharedFlow()

    /** The routing data of a region, as the core names it to the engine. */
    fun routingTiles(region: String): String = File(File(regionsDir, region), "routing.tar").path
}
