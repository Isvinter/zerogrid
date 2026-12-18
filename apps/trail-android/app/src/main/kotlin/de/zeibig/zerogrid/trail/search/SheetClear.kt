package de.zeibig.zerogrid.trail.search

import de.zeibig.zerogrid.trail.sheet.SheetModel
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

/**
 * The hits and the chosen one must not end up behind a raised sheet: it goes down when the
 * search opens and when a hit is chosen (as `MapScreen` does on the iPhone).
 */
fun keepSheetClear(search: SearchController, sheet: SheetModel, scope: CoroutineScope) {
    scope.launch { search.open.collect { if (it) sheet.collapse() } }
    scope.launch { search.selected.collect { if (it != null) sheet.collapse() } }
}
