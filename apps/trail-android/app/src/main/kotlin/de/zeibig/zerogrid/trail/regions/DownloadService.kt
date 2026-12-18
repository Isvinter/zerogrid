package de.zeibig.zerogrid.trail.regions

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.app.ForegroundServiceStartNotAllowedException
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.drawable.Icon
import android.os.IBinder
import android.os.PowerManager
import android.util.Log
import androidx.core.content.ContextCompat
import de.zeibig.zerogrid.trail.MainActivity
import de.zeibig.zerogrid.trail.StartState
import de.zeibig.zerogrid.trail.TrailApp
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.FlowPreview
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.sample
import kotlinx.coroutines.launch

/**
 * Keeps the process alive while a map package loads, as a foreground service of the type
 * dataSync, and shows the progress. It runs exactly as long as [RegionsController.downloads] is
 * not empty: whoever starts a download starts the service from the foreground, after the
 * download is registered. The download itself belongs to the controller, not to this service.
 */
class DownloadService : Service() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var watching = false
    private val wake by lazy {
        val lock = getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "ZeroGridTrail:download")
            .apply { setReferenceCounted(false) }
        DownloadWake(object : WakeHold {
            override fun acquire(timeoutMs: Long) = lock.acquire(timeoutMs)
            override fun release() { if (lock.isHeld) lock.release() }
        })
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val regions = (application as TrailApp).regions()
        // Also for a restart by the system with no intent: a service started as foreground must say so first.
        try {
            startForeground(NOTIFICATION, notification(regions), ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        } catch (e: ForegroundServiceStartNotAllowedException) {
            // Not allowed now: the download goes on in the process, only without the service.
            Log.w("DownloadService", "no foreground service allowed", e)
            stopSelf()
            return START_NOT_STICKY
        } catch (e: SecurityException) {
            Log.w("DownloadService", "no foreground service permitted", e)
            stopSelf()
            return START_NOT_STICKY
        }
        if (regions == null || regions.downloads.value.isEmpty()) {
            // Nothing is loading (the process was restarted, or the download ended meanwhile).
            stop()
            return START_NOT_STICKY
        }
        if (intent?.action == ACTION_CANCEL) regions.cancelAll()
        if (!watching) {
            watching = true
            watch(regions)
        }
        return START_NOT_STICKY
    }

    @OptIn(FlowPreview::class)
    private fun watch(regions: RegionsController) {
        scope.launch {
            regions.downloads.collect {
                wake.downloadsChanged(it)
                if (it.isEmpty()) stop()
            }
        }
        // At most one change a second.
        scope.launch {
            regions.downloads.sample(1000).collect { if (it.isNotEmpty()) notify(regions) }
        }
    }

    /** Android 15 limits dataSync to six hours a day and asks the service to stop. */
    override fun onTimeout(startId: Int, fgsType: Int) {
        val regions = (application as TrailApp).regions()
        regions?.cancelAll()
        regions?.error?.value = RegionTexts.STOPPED_BY_ANDROID
        wake.stop()
        stop()
    }

    private fun stop() {
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    override fun onDestroy() {
        scope.cancel()
        wake.stop()
        super.onDestroy()
    }

    private fun notify(regions: RegionsController) {
        getSystemService(NotificationManager::class.java).notify(NOTIFICATION, notification(regions))
    }

    private fun notification(regions: RegionsController?): Notification {
        getSystemService(NotificationManager::class.java).createNotificationChannel(
            // Low: no sound, a progress bar that changes does not need any.
            NotificationChannel(CHANNEL, "Karten laden", NotificationManager.IMPORTANCE_LOW),
        )
        val shown = regions?.downloads?.value?.takeIf { it.isNotEmpty() }
            ?.let { DownloadNotification.of(it, regions::name) }
            ?: DownloadNotification("Karte wird geladen", "", 0, indeterminate = true)
        val open = PendingIntent.getActivity(
            this, 0, Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val cancel = PendingIntent.getService(
            this, 1, Intent(this, DownloadService::class.java).setAction(ACTION_CANCEL),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        return Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.stat_sys_download)
            .setContentTitle(shown.title)
            .setContentText(shown.text)
            .setProgress(100, shown.percent, shown.indeterminate)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setContentIntent(open)
            .addAction(
                Notification.Action.Builder(
                    Icon.createWithResource(this, android.R.drawable.ic_menu_close_clear_cancel), "Abbrechen", cancel,
                ).build(),
            )
            .build()
    }

    companion object {
        private const val CHANNEL = "downloads"
        private const val NOTIFICATION = 1
        private const val ACTION_CANCEL = "de.zeibig.zerogrid.trail.CANCEL_DOWNLOADS"

        /** Starts the service; from the foreground, after the download was registered. A refusal does not stop the download. */
        fun start(context: Context) {
            try {
                ContextCompat.startForegroundService(context, Intent(context, DownloadService::class.java))
            } catch (e: RuntimeException) {
                Log.w("DownloadService", "could not start", e)
            }
        }
    }
}

/** The regions of a started process; null while it starts or if it failed. */
private fun TrailApp.regions(): RegionsController? = (state.value as? StartState.Ready)?.regions
