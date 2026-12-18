package de.zeibig.zerogrid.trail.search

import de.zeibig.zerogrid.core.SearchHit
import de.zeibig.zerogrid.trail.Format

/** German texts of the search, as `SearchTexts` on the iPhone. */
object SearchTexts {
    val categories = listOf("lodging", "food", "groceries", "pharmacy", "fuel", "camping", "parking", "sights")

    fun category(key: String): String = when (key) {
        "lodging" -> "Unterkunft"
        "food" -> "Essen"
        "groceries" -> "Lebensmittel"
        "pharmacy" -> "Apotheke"
        "fuel" -> "Tankstelle"
        "camping" -> "Camping"
        "parking" -> "Parken"
        "retail" -> "Laden"
        "sights" -> "Sehenswertes"
        else -> key
    }

    fun kind(key: String): String = when (key) {
        "place" -> "Ort"
        "street" -> "Straße"
        "address" -> "Adresse"
        "postcode" -> "PLZ"
        else -> "Ort von Interesse"
    }

    fun title(hit: SearchHit): String {
        if (hit.name.isNotEmpty()) return hit.name
        return hit.category?.let(::category) ?: kind(hit.kind)
    }

    const val NOTHING_INSIDE = "Nichts im Bereich. Zoome heraus."
    const val NO_ROUTE = "Umweg oder kein Weg"
    const val ASCENT_IGNORED = "Zeiten ohne Höhenmeter."
    const val OUTSIDE = "Außerhalb des Bereichs"
    const val FIELD = "Ort, Straße, PLZ oder Name"

    fun unsearchable(name: String) = "$name ist nicht durchsuchbar. Baue die Region neu."

    /**
     * Kind, town and distance, as far as there are any; with a way from the own position its
     * length and time, then the distance as the crow flies.
     */
    fun details(hit: SearchHit): String {
        val what = hit.category?.let(::category) ?: kind(hit.kind)
        val routeM = hit.routeM
        val distances = when {
            routeM != null -> listOf(Format.distance(routeM), hit.routeS?.let(Format::hours), "Luftl. ${Format.distance(hit.distanceM)}")
            hit.noRoute -> listOf(Format.distance(hit.distanceM), NO_ROUTE)
            else -> listOf(Format.distance(hit.distanceM))
        }
        val missing = hit.askedNumber?.let { "Nr. $it nicht gefunden" }
        return (listOf(missing, what, hit.town) + distances)
            .filterNotNull()
            .filter { it.isNotEmpty() }
            .joinToString(" · ")
    }
}
