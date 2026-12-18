package de.zeibig.zerogrid.trail.sheet

import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import de.zeibig.zerogrid.trail.design.LocalZG
import de.zeibig.zerogrid.trail.design.SegmentedBar
import de.zeibig.zerogrid.trail.design.ZG
import de.zeibig.zerogrid.trail.design.ZGButton
import de.zeibig.zerogrid.trail.design.panelBackground
import de.zeibig.zerogrid.trail.map.MapController
import de.zeibig.zerogrid.trail.map.MapLookControls
import de.zeibig.zerogrid.trail.settings.MapSources
import de.zeibig.zerogrid.trail.settings.SettingsTab
import kotlin.math.abs
import kotlinx.coroutines.launch

/** The word the tests and a screen reader read for a step. */
fun SheetStep.describe(): String = when (this) {
    SheetStep.COLLAPSED -> "eingeklappt"
    SheetStep.HALF -> "halb"
    SheetStep.FULL -> "ganz"
}

/**
 * The area over the bottom of the map that can be pulled up, in three steps: the buttons;
 * the look of the map; and the tabs. It leaves the map operable around it.
 */
@Composable
fun TrailSheet(
    sheet: SheetModel,
    map: MapController,
    attribution: List<String>,
    sources: MapSources,
    onTrial: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val step by sheet.step.collectAsState()
    val density = LocalDensity.current
    val navigationBar = with(density) { WindowInsets.navigationBars.getBottom(density).toDp() }
    val statusBar = with(density) { WindowInsets.statusBars.getTop(density).toDp() }
    BackHandler(enabled = step != SheetStep.COLLAPSED) { sheet.back() }
    BoxWithConstraints(modifier.fillMaxSize()) {
        // A height detent does not count the bar at the bottom, so every step stands that much higher.
        val heights = mapOf(
            SheetStep.COLLAPSED to SheetLayout.COLLAPSED_HEIGHT.dp + navigationBar,
            SheetStep.HALF to SheetLayout.halfHeight(maxHeight.value.toInt()).dp + navigationBar,
            SheetStep.FULL to maxHeight - statusBar,
        )
        val pixels = heights.mapValues { with(density) { it.value.toPx() } }
        val height = remember { Animatable(pixels.getValue(step)) }
        val scope = rememberCoroutineScope()
        // From outside: the buttons and the back gesture.
        LaunchedEffect(step, pixels) { height.animateTo(pixels.getValue(step)) }

        fun nearest(pixel: Float) = pixels.minByOrNull { abs(it.value - pixel) }!!.key

        Column(
            Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .height(with(density) { height.value.toDp() })
                .panelBackground(RoundedCornerShape(topStart = ZG.Radius.sheet, topEnd = ZG.Radius.sheet))
                // The whole sheet is the drag target, so that no touch on it reaches the map behind;
                // what scrolls or slides inside takes its own drags first.
                .draggable(
                    rememberDraggableState { delta ->
                        scope.launch {
                            height.snapTo((height.value - delta).coerceIn(pixels.getValue(SheetStep.COLLAPSED), pixels.getValue(SheetStep.FULL)))
                        }
                    },
                    Orientation.Vertical,
                    onDragStopped = { velocity ->
                        // A fling goes on a little way before it counts.
                        val target = nearest(height.value - velocity * 0.15f)
                        sheet.setStep(target)
                        scope.launch { height.animateTo(pixels.getValue(target)) }
                    },
                )
                .testTag("sheet")
                .semantics { stateDescription = step.describe() },
        ) {
            Handle(
                onTap = {
                    sheet.setStep(
                        when (step) {
                            SheetStep.COLLAPSED -> SheetStep.HALF
                            SheetStep.HALF -> SheetStep.FULL
                            SheetStep.FULL -> SheetStep.COLLAPSED
                        },
                    )
                },
                step = step,
            )
            Box(
                Modifier
                    .weight(1f)
                    .fillMaxWidth()
                    .padding(horizontal = 12.dp)
                    .padding(bottom = navigationBar),
            ) {
                when (step) {
                    SheetStep.COLLAPSED -> CollapsedButtons(sheet)
                    SheetStep.HALF -> Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) { MapLookControls(map) }
                    SheetStep.FULL -> Tabs(sheet, map, attribution, sources, onTrial)
                }
            }
        }
    }
}

/** The grip at the top: tap it to go up a step (the sheet drags from anywhere). */
@Composable
private fun Handle(onTap: () -> Unit, step: SheetStep) {
    Box(
        Modifier
            .fillMaxWidth()
            .height(32.dp)
            .clickable(role = Role.Button, onClick = onTap)
            .semantics { contentDescription = "Blatt, ${step.describe()}" }
            .testTag("sheet-handle"),
        contentAlignment = Alignment.Center,
    ) {
        Box(Modifier.width(40.dp).height(4.dp).background(LocalZG.current.line, CircleShape))
    }
}

@Composable
private fun CollapsedButtons(sheet: SheetModel) {
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(ZG.Space.s2)) {
        for (tab in SheetTab.entries) {
            ZGButton(
                onClick = { sheet.open(tab) },
                modifier = Modifier.weight(1f).testTag("open-${tab.name.lowercase()}"),
            ) { Text(tab.title) }
        }
    }
}

@Composable
private fun Tabs(sheet: SheetModel, map: MapController, attribution: List<String>, sources: MapSources, onTrial: () -> Unit) {
    val tab by sheet.tab.collectAsState()
    Column(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(ZG.Space.s2)) {
        SegmentedBar(
            SheetTab.entries.map { it to it.title },
            selection = tab,
            onSelect = { sheet.open(it) },
            modifier = Modifier.fillMaxWidth().testTag("sheet-tabs"),
        )
        when (tab) {
            // Stage 1: empty; the list of the regions comes with the stage that installs them.
            SheetTab.MAPS -> Box(Modifier.fillMaxSize().testTag("maps-tab"))
            SheetTab.SETTINGS -> SettingsTab(sheet, map, attribution, sources, onTrial)
        }
    }
}
