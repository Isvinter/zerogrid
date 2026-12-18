package de.zeibig.zerogrid.trail.map

import android.os.Bundle
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import org.maplibre.android.maps.MapLibreMap
import org.maplibre.android.maps.MapView

/**
 * The map, with the lifecycle of the screen handed on to MapLibre.
 * `onMap` is called once the map is ready, on the main thread. [savedState] is what
 * `MapView.onSaveInstanceState` wrote before, from which the camera comes back. [onGone] is called
 * before the map is destroyed, so that nothing keeps using it.
 */
@Composable
fun TrailMapView(
    modifier: Modifier = Modifier,
    savedState: Bundle? = null,
    onGone: () -> Unit = {},
    onMap: (MapLibreMap, MapView) -> Unit,
) {
    val context = LocalContext.current
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val mapView = remember { MapView(context).also { view -> view.getMapAsync { onMap(it, view) } } }
    DisposableEffect(lifecycle, mapView) {
        // What MapLibre has been told so far, so that it gets every step exactly once,
        // whichever of the screen and the activity ends first.
        var step = 0 // 0 new, 1 created, 2 started, 3 resumed, 4 destroyed
        fun goTo(target: Int) {
            while (step != target) {
                when {
                    target > step -> when (step) {
                        0 -> mapView.onCreate(savedState)
                        1 -> mapView.onStart()
                        2 -> mapView.onResume()
                    }
                    else -> when (step) {
                        3 -> mapView.onPause()
                        2 -> mapView.onStop()
                        1 -> mapView.onDestroy()
                    }
                }
                step += if (target > step) 1 else -1
            }
        }
        val observer = LifecycleEventObserver { _, event ->
            when (event) {
                Lifecycle.Event.ON_CREATE -> goTo(1)
                Lifecycle.Event.ON_START -> goTo(2)
                Lifecycle.Event.ON_RESUME -> goTo(3)
                Lifecycle.Event.ON_PAUSE -> goTo(2)
                Lifecycle.Event.ON_STOP -> goTo(1)
                Lifecycle.Event.ON_DESTROY -> { onGone(); goTo(0) }
                else -> {}
            }
        }
        lifecycle.addObserver(observer)
        onDispose {
            lifecycle.removeObserver(observer)
            onGone()
            goTo(0)
        }
    }
    // The view is made once for the screen; a screen that is created anew makes another.
    AndroidView(factory = { mapView }, modifier = modifier)
}
