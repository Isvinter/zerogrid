package de.zeibig.zerogrid.trail.settings

import android.Manifest
import android.content.pm.PackageManager
import android.util.Log
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LocalLifecycleOwner
import de.zeibig.zerogrid.trail.design.LocalZG
import de.zeibig.zerogrid.trail.design.ZG
import de.zeibig.zerogrid.trail.design.ZGButton
import de.zeibig.zerogrid.trail.design.panelBackground
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

private const val TITLE = "QR-Code scannen"
private const val HINT = "Halte die Kamera auf den QR-Code in Base."
private const val FOREIGN = "Das ist kein Code von ZeroGrid. Base zeigt ihn unter Einstellungen → Verbindungen → „Gerät verbinden“."
private const val INSTEAD = " Die Adresse lässt sich stattdessen über „Adresse eingeben“ eintippen."

private sealed interface Camera {
    data object Asking : Camera
    data object Ready : Camera
    class Unavailable(val reason: String) : Camera
}

/**
 * The camera, looking for a QR code, over the whole screen. [accept] reads what it sees (on the
 * thread of the analysis, so it may call the core); [onFound] gets the first address of ZeroGrid
 * on the main thread. Other codes are passed over and the scanner stays open. The camera is asked
 * for when this opens and let go when it closes or the app goes to the background.
 */
@Composable
fun ScanPage(accept: (String) -> FoundAddress?, onFound: (FoundAddress) -> Unit, onClose: () -> Unit) {
    val zg = LocalZG.current
    val context = LocalContext.current
    var camera by remember { mutableStateOf<Camera>(Camera.Asking) }
    var refused by remember { mutableStateOf<String?>(null) }
    val asked = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        camera = if (granted) Camera.Ready else Camera.Unavailable("Kein Zugriff auf die Kamera – in den Einstellungen unter ZeroGrid Trail erlauben.$INSTEAD")
    }
    LaunchedEffect(Unit) {
        when {
            !context.packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY) ->
                camera = Camera.Unavailable("Dieses Gerät kann keine QR-Codes scannen.$INSTEAD")
            ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED ->
                camera = Camera.Ready
            else -> asked.launch(Manifest.permission.CAMERA)
        }
    }
    Dialog(
        onDismissRequest = onClose,
        properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false),
    ) {
        Box(Modifier.fillMaxSize().background(zg.ground).testTag("scan-page")) {
            when (val state = camera) {
                Camera.Asking -> Unit
                Camera.Ready -> {
                    CameraPreview(
                        accept = accept,
                        onFound = onFound,
                        onRefused = { refused = FOREIGN },
                        onFailed = { camera = Camera.Unavailable("Die Kamera ist gerade nicht verfügbar.$INSTEAD") },
                    )
                    Text(
                        refused ?: HINT,
                        fontSize = 14.sp,
                        modifier = Modifier
                            .align(Alignment.BottomCenter)
                            .safeDrawingPadding()
                            .padding(ZG.Space.s4)
                            .panelBackground(RoundedCornerShape(12.dp))
                            .padding(ZG.Space.s3)
                            .testTag("scan-hint"),
                    )
                }
                is Camera.Unavailable -> Text(
                    state.reason,
                    fontSize = 14.sp,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.align(Alignment.Center).padding(ZG.Space.s4).testTag("scan-unavailable"),
                )
            }
            Row(
                Modifier.fillMaxWidth().safeDrawingPadding().padding(ZG.Space.s3).align(Alignment.TopCenter),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    TITLE,
                    fontSize = 17.sp,
                    fontWeight = FontWeight.SemiBold,
                    modifier = Modifier.panelBackground(RoundedCornerShape(12.dp)).padding(horizontal = ZG.Space.s3, vertical = ZG.Space.s2),
                )
                ZGButton(onClick = onClose, compact = true, modifier = Modifier.testTag("scan-cancel")) { Text("Abbrechen") }
            }
        }
    }
}


@Composable
private fun CameraPreview(
    accept: (String) -> FoundAddress?,
    onFound: (FoundAddress) -> Unit,
    onRefused: () -> Unit,
    onFailed: () -> Unit,
) {
    val context = LocalContext.current
    val lifecycle = LocalLifecycleOwner.current
    val executor = remember { Executors.newSingleThreadExecutor() }
    val main = remember { ContextCompat.getMainExecutor(context) }
    val done = remember { AtomicBoolean(false) }
    // Set when the page closes: a code found a moment before must not be applied after "Abbrechen".
    val gone = remember { AtomicBoolean(false) }
    val view = remember { PreviewView(context) }
    var provider by remember { mutableStateOf<ProcessCameraProvider?>(null) }
    DisposableEffect(lifecycle) {
        val future = ProcessCameraProvider.getInstance(context)
        var closed = false
        future.addListener({
            // The page may be gone before the camera is ready; it must not bind then.
            if (closed) return@addListener
            try {
                val camera = future.get()
                provider = camera
                val preview = Preview.Builder().build().also { it.surfaceProvider = view.surfaceProvider }
                val analysis = ImageAnalysis.Builder()
                    .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                    .build()
                analysis.setAnalyzer(executor) { image ->
                    try {
                        val plane = image.planes[0]
                        val stride = plane.rowStride
                        // The last row may be cut short; the reader wants whole rows.
                        val luma = ByteArray(stride * image.height)
                        plane.buffer.get(luma, 0, minOf(luma.size, plane.buffer.remaining()))
                        val text = readQr(luma, stride, image.width, image.height)
                        if (text != null && !done.get()) {
                            val found = accept(text)
                            if (found == null) {
                                main.execute { onRefused() }
                            } else if (done.compareAndSet(false, true)) {
                                main.execute { if (!gone.get()) onFound(found) }
                            }
                        }
                    } catch (e: Exception) {
                        // The core or the reader failed on this frame; the next one may do. Never end the app from here.
                        Log.w("ScanPage", "reading a frame failed", e)
                    } finally {
                        image.close()
                    }
                }
                camera.unbindAll()
                camera.bindToLifecycle(lifecycle, CameraSelector.DEFAULT_BACK_CAMERA, preview, analysis)
            } catch (_: Exception) {
                onFailed()
            }
        }, main)
        onDispose {
            closed = true
            gone.set(true)
            done.set(true)
            provider?.unbindAll()
            executor.shutdown()
        }
    }
    AndroidView({ view }, Modifier.fillMaxSize().testTag("scan-camera"))
}
