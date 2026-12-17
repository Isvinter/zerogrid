package de.zeibig.zerogrid.trail.design

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * The shared building blocks of Trail, drawn with the tokens of [ZG] only; the same as the
 * ones of the iPhone app. Every tap area is at least [MIN_TOUCH] high.
 */

/** The thin edge of tiles, chips and panels. */
internal val THIN: Dp = 1.dp

/** The smallest height of anything that is tapped (Android's guideline). */
val MIN_TOUCH: Dp = 48.dp

/** [requested] raised to [MIN_TOUCH]. */
fun touchHeight(requested: Dp): Dp = if (requested < MIN_TOUCH) MIN_TOUCH else requested

/** What a screen reader says of an open row; nothing for a closed one, as on the iPhone. */
fun expandedState(expanded: Boolean): String? = if (expanded) "aufgeklappt" else null

private val SEGMENT_SHAPE = RoundedCornerShape(8.dp)
private val BAR_SHAPE = RoundedCornerShape(10.dp)
private val ROW_SHAPE = RoundedCornerShape(10.dp)

/** The fill and the thin edge of a tile; with [fill] that colour is the fill and the edge goes. */
@Composable
internal fun Modifier.tileBackground(shape: Shape, fill: Color? = null): Modifier {
    val zg = LocalZG.current
    return this
        .clip(shape)
        .background(fill ?: zg.tile, shape)
        .then(if (fill == null) Modifier.border(THIN, zg.tileBorder, shape) else Modifier)
}

enum class ZGButtonKind { PRIMARY, PLAIN, DANGER }

/**
 * The look of every button of Trail: filled in the accent for the main action, a tile with a
 * thin edge for the others, the text in red for what deletes. [compact] is for rows of actions.
 */
@Composable
fun ZGButton(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    kind: ZGButtonKind = ZGButtonKind.PLAIN,
    compact: Boolean = false,
    enabled: Boolean = true,
    content: @Composable RowScope.() -> Unit,
) {
    val zg = LocalZG.current
    val shape = RoundedCornerShape(ZG.Radius.tile)
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val textColor = when (kind) {
        ZGButtonKind.PRIMARY -> zg.onAccent
        ZGButtonKind.PLAIN -> zg.text
        ZGButtonKind.DANGER -> zg.danger
    }
    Row(
        modifier
            .alpha(if (!enabled) 0.4f else if (pressed) 0.8f else 1f)
            .tileBackground(shape, fill = if (kind == ZGButtonKind.PRIMARY) zg.accent else null)
            .then(if (kind == ZGButtonKind.PRIMARY) Modifier else Modifier.border(BorderStroke(THIN, zg.line), shape))
            .clickable(interactionSource = source, indication = null, enabled = enabled, role = Role.Button, onClick = onClick)
            .defaultMinSize(minHeight = touchHeight(0.dp), minWidth = MIN_TOUCH)
            .padding(horizontal = if (compact) ZG.Space.s3 else ZG.Space.s4),
        horizontalArrangement = Arrangement.Center,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        CompositionLocalProvider(
            LocalContentColor provides textColor,
            LocalTextStyle provides LocalTextStyle.current.copy(
                fontSize = if (compact) 13.sp else 15.sp,
                fontWeight = FontWeight.SemiBold,
                color = textColor,
            ),
        ) { content() }
    }
}

/** A row of segments of which one is chosen. */
@Composable
fun <T> SegmentedBar(
    items: List<Pair<T, String>>,
    selection: T,
    onSelect: (T) -> Unit,
    modifier: Modifier = Modifier,
) {
    val zg = LocalZG.current
    Row(
        modifier.tileBackground(BAR_SHAPE).padding(2.dp),
        horizontalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        for ((value, label) in items) {
            val chosen = value == selection
            Box(
                Modifier
                    .weight(1f)
                    .defaultMinSize(minHeight = touchHeight(32.dp))
                    .clip(SEGMENT_SHAPE)
                    .background(if (chosen) zg.selected else Color.Transparent, SEGMENT_SHAPE)
                    .clickable(role = Role.Tab) { onSelect(value) }
                    .semantics { selected = chosen },
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    label,
                    color = if (chosen) zg.accent else zg.muted,
                    fontSize = 13.sp,
                    fontWeight = if (chosen) FontWeight.SemiBold else FontWeight.Normal,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

/**
 * A row of a list that opens in place: the whole head is one button; opened, the row is tinted
 * and the [actions] stand under it in one line, with [below] under them. Use compact
 * [ZGButton]s as actions.
 */
@Composable
fun ExpandableRow(
    expanded: Boolean,
    onToggle: () -> Unit,
    modifier: Modifier = Modifier,
    actions: @Composable RowScope.() -> Unit = {},
    below: @Composable () -> Unit = {},
    label: @Composable () -> Unit,
) {
    val zg = LocalZG.current
    Column(
        modifier
            .clip(ROW_SHAPE)
            .background(if (expanded) zg.selected else Color.Transparent, ROW_SHAPE)
            .padding(if (expanded) ZG.Space.s2 else 0.dp),
        verticalArrangement = Arrangement.spacedBy(ZG.Space.s2),
    ) {
        Box(
            Modifier
                .fillMaxWidth()
                .defaultMinSize(minHeight = MIN_TOUCH)
                .clickable(role = Role.Button, onClick = onToggle)
                .semantics { expandedState(expanded)?.let { stateDescription = it } },
            contentAlignment = Alignment.CenterStart,
        ) { label() }
        if (expanded) {
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), content = actions)
            below()
        }
    }
}

/** A small capsule that marks a state of a row, such as "ausgeblendet". */
@Composable
fun MarkLabel(text: String, modifier: Modifier = Modifier) {
    val zg = LocalZG.current
    Text(
        text,
        color = zg.muted,
        fontSize = ZG.FontSize.label,
        maxLines = 1,
        modifier = modifier
            .tileBackground(CircleShape)
            .border(THIN, zg.line, CircleShape)
            .padding(horizontal = ZG.Space.s2, vertical = 2.dp),
    )
}

/**
 * A row of the settings: a symbol, a title and what stands there now, then a "›" as the list
 * of the iPhone draws it. [value] is empty for nothing; [valueLines] limits it, null for no limit.
 */
@Composable
fun SettingsRow(
    title: String,
    value: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    valueLines: Int? = null,
    icon: @Composable () -> Unit = {},
) {
    val zg = LocalZG.current
    Row(
        modifier
            .fillMaxWidth()
            .clickable(role = Role.Button, onClick = onClick)
            .defaultMinSize(minHeight = MIN_TOUCH)
            .padding(vertical = ZG.Space.s1),
        horizontalArrangement = Arrangement.spacedBy(ZG.Space.s3),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.width(28.dp), contentAlignment = Alignment.Center) {
            CompositionLocalProvider(LocalContentColor provides zg.accent) { icon() }
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, color = zg.text, fontSize = 16.sp)
            if (value.isNotEmpty()) {
                Text(
                    value,
                    color = zg.muted,
                    fontSize = 13.sp,
                    maxLines = valueLines ?: Int.MAX_VALUE,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        Text("›", color = zg.muted, fontSize = 20.sp)
    }
}
