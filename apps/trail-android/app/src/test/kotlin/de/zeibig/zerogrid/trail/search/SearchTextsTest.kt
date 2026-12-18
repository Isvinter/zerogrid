package de.zeibig.zerogrid.trail.search

import de.zeibig.zerogrid.core.SearchHit
import org.junit.Assert.assertEquals
import org.junit.Test

internal fun hit(
    name: String,
    lat: Double = -13.51,
    distance: Double = 1_000.0,
    centre: Double? = null,
    category: String? = "lodging",
    routeM: Double? = null,
    routeS: Double? = null,
    noRoute: Boolean = false,
    outside: Boolean = false,
    askedNumber: String? = null,
) = SearchHit(
    kind = if (outside) "place" else "poi",
    category = if (outside) null else category,
    name = name,
    town = null,
    lat = lat,
    lon = -72.0,
    distanceM = distance,
    centreDistanceM = centre ?: distance,
    routeM = routeM,
    routeS = routeS,
    noRoute = noRoute,
    outside = outside,
    askedNumber = askedNumber,
)

class SearchTextsTest {
    @Test fun unnamedPoiShowsCategory() {
        assertEquals("Tankstelle", SearchTexts.title(hit("", category = "fuel")))
    }

    @Test fun namedHitShowsItsName() {
        assertEquals("Hostel", SearchTexts.title(hit("Hostel")))
    }

    @Test fun unnamedHitWithoutCategoryShowsItsKind() {
        val street = hit("", category = null).copy(kind = "street")
        assertEquals("Straße", SearchTexts.title(street))
    }

    @Test fun categoriesAndTheirGermanNames() {
        assertEquals(
            listOf("lodging", "food", "groceries", "pharmacy", "fuel", "camping", "parking", "sights"),
            SearchTexts.categories,
        )
        assertEquals(
            listOf("Unterkunft", "Essen", "Lebensmittel", "Apotheke", "Tankstelle", "Camping", "Parken", "Sehenswertes"),
            SearchTexts.categories.map(SearchTexts::category),
        )
        assertEquals("Laden", SearchTexts.category("retail"))
        assertEquals("sonstiges", SearchTexts.category("sonstiges"))
    }

    @Test fun kindsInGerman() {
        assertEquals(listOf("Ort", "Straße", "Adresse", "PLZ", "Ort von Interesse"),
            listOf("place", "street", "address", "postcode", "poi").map(SearchTexts::kind))
    }

    @Test fun detailsShowRouteAndAir() {
        assertEquals(
            "Unterkunft · 3,20 km · 0:52 h · Luftl. 1,10 km",
            SearchTexts.details(hit("A", distance = 1_100.0, routeM = 3_200.0, routeS = 3_120.0)),
        )
        assertEquals("Unterkunft · 800 m · Umweg oder kein Weg", SearchTexts.details(hit("A", distance = 800.0, noRoute = true)))
        assertEquals("Unterkunft · 800 m", SearchTexts.details(hit("A", distance = 800.0)))
        assertEquals(
            "Nr. 12 nicht gefunden · Ort von Interesse · 800 m",
            SearchTexts.details(hit("A", distance = 800.0, category = null, askedNumber = "12")),
        )
    }

    @Test fun townComesAfterTheKind() {
        assertEquals("Unterkunft · Lenggries · 800 m", SearchTexts.details(hit("A", distance = 800.0).copy(town = "Lenggries")))
    }
}
