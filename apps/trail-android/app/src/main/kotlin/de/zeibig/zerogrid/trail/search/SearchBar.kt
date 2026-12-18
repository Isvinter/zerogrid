package de.zeibig.zerogrid.trail.search

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.Canvas
import de.zeibig.zerogrid.trail.design.LocalZG
import de.zeibig.zerogrid.trail.design.MIN_TOUCH
import de.zeibig.zerogrid.trail.design.ZG
import de.zeibig.zerogrid.trail.design.panelBackground
import de.zeibig.zerogrid.trail.design.tileBackground

/** The longest the list of hits grows, so that the map stays visible below it. */
private val LIST_MAX = 220.dp

/**
 * The search above the map: the field, the quick choices, the list of hits and the card of the
 * chosen one (`SearchBar` on the iPhone). The map stays visible below it.
 */
@OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)
@Composable
fun SearchBar(search: SearchController, modifier: Modifier = Modifier) {
    // Every state the panel shows is read here, whatever the branches below do: the derived flags of
    // the controller read the flows themselves, so a state that is not read here would not recompose the panel.
    val selected = search.selected.collectAsState().value
    val results = search.results.collectAsState().value
    val text = search.text.collectAsState().value
    val open = search.open.collectAsState().value
    val category = search.category.collectAsState().value
    val density = LocalDensity.current.density
    val focus = LocalFocusManager.current
    val keyboard = LocalSoftwareKeyboardController.current
    // Choosing a hit, by list or dot, puts the keyboard away so that the card and the map are free.
    LaunchedEffect(selected != null) {
        if (selected != null) {
            focus.clearFocus()
            keyboard?.hide()
        }
    }
    // A search closed by the back gesture or by the controller leaves the field too.
    LaunchedEffect(open) {
        if (!open) {
            focus.clearFocus()
            keyboard?.hide()
        }
    }
    Column(
        modifier
            .panelBackground(RoundedCornerShape(ZG.Radius.tile))
            .padding(8.dp)
            // A chosen hit is shown below the panel, not under it.
            .onGloballyPositioned { search.topInset = (it.positionInRoot().y + it.size.height) / density.toDouble() }
            // The tags are resource ids for the checks that look at the screen from outside.
            .semantics { testTagsAsResourceId = true }
            .testTag("search-panel"),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Field(search, text, showClose = open || text.isNotEmpty() || results != null)
        if (search.showsCategories) Categories(search, category)
        if (search.showsList) HitList(search, results?.hits.orEmpty())
        if (selected == null) {
            val zg = LocalZG.current
            for (note in search.notes) {
                Text(note, color = zg.muted, fontSize = 13.sp, modifier = Modifier.padding(horizontal = 4.dp).testTag("search-note"))
            }
        }
        selected?.let { ResultCard(it, onBack = search::back, modifier = Modifier.padding(horizontal = 4.dp)) }
    }
}

@Composable
private fun Field(search: SearchController, text: String, showClose: Boolean) {
    val zg = LocalZG.current
    val focus = LocalFocusManager.current
    val keyboard = LocalSoftwareKeyboardController.current
    Row(
        Modifier.fillMaxWidth().defaultMinSize(minHeight = MIN_TOUCH),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Canvas(Modifier.padding(start = 4.dp).size(20.dp)) {
            val stroke = Stroke(width = 2.dp.toPx())
            val radius = size.width * 0.35f
            drawCircle(zg.muted, radius, Offset(radius + 1.dp.toPx(), radius + 1.dp.toPx()), style = stroke)
            val from = Offset(radius * 1.7f + 1.dp.toPx(), radius * 1.7f + 1.dp.toPx())
            drawLine(zg.muted, from, Offset(size.width - 1.dp.toPx(), size.height - 1.dp.toPx()), strokeWidth = 2.dp.toPx())
        }
        Box(Modifier.weight(1f)) {
            if (text.isEmpty()) Text(SearchTexts.FIELD, color = zg.muted, fontSize = 16.sp, maxLines = 1)
            BasicTextField(
                value = text,
                onValueChange = search::setText,
                singleLine = true,
                textStyle = TextStyle(color = zg.text, fontSize = 16.sp),
                cursorBrush = SolidColor(zg.accent),
                keyboardOptions = KeyboardOptions(
                    capitalization = KeyboardCapitalization.None,
                    autoCorrectEnabled = false,
                    imeAction = ImeAction.Search,
                ),
                keyboardActions = KeyboardActions(onSearch = {
                    focus.clearFocus()
                    keyboard?.hide()
                }),
                modifier = Modifier
                    .fillMaxWidth()
                    .onFocusChanged { if (it.isFocused) search.setOpen(true) }
                    .testTag("search-field"),
            )
        }
        if (showClose) {
            Box(
                Modifier
                    .size(MIN_TOUCH)
                    .clickable(role = Role.Button) {
                        focus.clearFocus()
                        keyboard?.hide()
                        search.close()
                    }
                    .semantics { contentDescription = "Suche schließen" }
                    .testTag("search-close"),
                contentAlignment = Alignment.Center,
            ) {
                Box(Modifier.size(24.dp).background(zg.line, CircleShape), contentAlignment = Alignment.Center) {
                    Text("×", color = zg.surface, fontSize = 18.sp, fontWeight = FontWeight.Bold)
                }
            }
        }
    }
}

@Composable
private fun Categories(search: SearchController, chosenKey: String?) {
    val zg = LocalZG.current
    val focus = LocalFocusManager.current
    val keyboard = LocalSoftwareKeyboardController.current
    Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        for (key in SearchTexts.categories) {
            val chosen = chosenKey == key
            Box(
                Modifier
                    .defaultMinSize(minHeight = MIN_TOUCH)
                    .clickable(role = Role.Button) {
                        focus.clearFocus()
                        keyboard?.hide()
                        search.chooseCategory(key)
                    }
                    .semantics { selected = chosen }
                    .testTag("search-category-$key"),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    SearchTexts.category(key),
                    color = if (chosen) zg.onAccent else zg.text,
                    fontSize = 13.sp,
                    fontWeight = if (chosen) FontWeight.SemiBold else FontWeight.Normal,
                    modifier = Modifier
                        .tileBackground(CircleShape, fill = if (chosen) zg.accent else null)
                        .padding(horizontal = 12.dp, vertical = 8.dp),
                )
            }
        }
    }
}

@Composable
private fun HitList(search: SearchController, hits: List<de.zeibig.zerogrid.core.SearchHit>) {
    val zg = LocalZG.current
    Column(Modifier.heightIn(max = LIST_MAX).verticalScroll(rememberScrollState()).testTag("search-list")) {
        for ((index, hit) in hits.withIndex()) {
            if (hit.outside && (index == 0 || !hits[index - 1].outside)) {
                Text(
                    SearchTexts.OUTSIDE,
                    color = zg.muted,
                    fontSize = 13.sp,
                    fontWeight = FontWeight.SemiBold,
                    modifier = Modifier.padding(start = 4.dp, top = 10.dp, bottom = 2.dp).semantics { heading() }.testTag("search-outside"),
                )
            }
            Column(
                Modifier
                    .fillMaxWidth()
                    .defaultMinSize(minHeight = MIN_TOUCH)
                    .clickable(role = Role.Button) { search.select(hit) }
                    .padding(horizontal = 4.dp, vertical = 6.dp)
                    .testTag("search-hit-$index"),
                verticalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                Text(SearchTexts.title(hit), color = zg.text, fontSize = 16.sp)
                Text(SearchTexts.details(hit), color = zg.muted, fontSize = 13.sp)
            }
            Box(Modifier.fillMaxWidth().height(1.dp).background(zg.line.copy(alpha = 0.5f)))
        }
    }
}
